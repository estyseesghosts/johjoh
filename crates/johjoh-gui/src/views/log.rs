//! Log is a secondary view of activity, never a workflow state.

use gpui::{div, prelude::*, px, Context, Window};
use silvestris::controls::{Button, ButtonStyle, ControlSize, Well};
use silvestris::convert::hsla;
use silvestris::ActiveTheme;

use crate::app::{Johjoh, Outcome};

pub fn render(
    app: &mut Johjoh,
    _window: &mut Window,
    cx: &mut Context<Johjoh>,
) -> impl IntoElement {
    let theme = cx.theme().clone();
    let mut lines = div().flex().flex_col().gap(px(2.));
    if let Some(Outcome::Failed { message, .. }) = &app.outcome {
        lines = lines.child(
            div()
                .text_color(hsla(theme.colors.error))
                .child(message.clone()),
        );
    }
    if app.log.is_empty() {
        lines = lines.child(
            div()
                .text_color(hsla(theme.colors.text_secondary))
                .child("No activity yet."),
        );
    } else {
        for line in &app.log {
            lines = lines.child(div().child(line.clone()));
        }
    }

    div()
        .id("log-page")
        .debug_selector(|| "log-page".to_string())
        .size_full()
        .relative()
        .child(
            div()
                .relative()
                .size_full()
                .flex()
                .flex_col()
                .gap(px(12.))
                .px(px(18.))
                .pt(px(14.))
                .pb(px(16.))
                .text_size(px(theme.type_.size_small))
                .font_family(theme.type_.mono)
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .child(Well::new("log-well").child(lines)),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            Button::new("copy-log", "Copy")
                                .size(ControlSize::Small)
                                .style(ButtonStyle::Push)
                                .on_click(cx.listener(|view: &mut Johjoh, _, _, cx| {
                                    let text = view
                                        .log
                                        .iter()
                                        .map(String::as_str)
                                        .collect::<Vec<_>>()
                                        .join("\n");
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                                })),
                        )
                        .child(
                            Button::new("save-log", "Save Log…")
                                .size(ControlSize::Small)
                                .style(ButtonStyle::Push)
                                .on_click(
                                    cx.listener(|view, _, window, cx| view.save_log(window, cx)),
                                ),
                        ),
                ),
        )
}
