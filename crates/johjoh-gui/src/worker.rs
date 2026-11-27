//! Off-UI-thread jobs (docs/10 "Background processing").
//!
//! Each job runs on its own OS thread and talks to the UI over a bounded
//! channel. Progress is lossy (`try_send`; the UI only shows the latest event
//! anyway), the final result is not. The UI drains the channel on a short
//! timer and coalesces everything it found into one re-render.

use std::sync::mpsc::{sync_channel, Receiver, TryRecvError};
use std::time::Duration;

use gpui::Context;
use johjoh_core::{Cancel, Event, Events};

pub enum Msg<T> {
    Progress(Event),
    Done(T),
    /// The worker thread ended without a result (it panicked).
    Lost,
}

/// Start `work` on a worker thread and feed its messages to `apply` on the
/// UI thread. Returns the job's cancel token.
pub fn run<V, T>(
    cx: &mut Context<V>,
    name: &str,
    work: impl FnOnce(&mut dyn Events, &Cancel) -> T + Send + 'static,
    apply: impl Fn(&mut V, Msg<T>, &mut Context<V>) + 'static,
) -> Cancel
where
    V: 'static,
    T: Send + 'static,
{
    let (tx, rx) = sync_channel::<Msg<T>>(32);
    let cancel = Cancel::default();
    let token = cancel.clone();
    let spawned = std::thread::Builder::new()
        .name(format!("johjoh-{name}"))
        .spawn(move || {
            let progress = tx.clone();
            let mut events = move |e: Event| {
                let _ = progress.try_send(Msg::Progress(e));
            };
            let result = work(&mut events, &token);
            let _ = tx.send(Msg::Done(result));
        });
    if spawned.is_err() {
        // Could not start a thread: report it like a crashed worker.
        let (tx, rx2) = sync_channel(1);
        let _ = tx.send(Msg::Lost);
        pump(cx, rx2, apply);
        return cancel;
    }
    pump(cx, rx, apply);
    cancel
}

fn pump<V: 'static, T: Send + 'static>(
    cx: &mut Context<V>,
    rx: Receiver<Msg<T>>,
    apply: impl Fn(&mut V, Msg<T>, &mut Context<V>) + 'static,
) {
    cx.spawn(async move |this, cx| loop {
        cx.background_executor()
            .timer(Duration::from_millis(50))
            .await;
        let mut latest: Option<Event> = None;
        let mut end: Option<Msg<T>> = None;
        loop {
            match rx.try_recv() {
                Ok(Msg::Progress(e)) => latest = Some(e),
                Ok(m) => {
                    end = Some(m);
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    end = Some(Msg::Lost);
                    break;
                }
            }
        }
        if latest.is_none() && end.is_none() {
            continue;
        }
        let finished = end.is_some();
        let alive = this
            .update(cx, |view, cx| {
                if let Some(e) = latest {
                    apply(view, Msg::Progress(e), cx);
                }
                if let Some(m) = end {
                    apply(view, m, cx);
                }
                cx.notify();
            })
            .is_ok();
        if finished || !alive {
            break;
        }
    })
    .detach();
}
