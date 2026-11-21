//! Running the bundled makerom/bannertool: hash-verified paths only, argument
//! vectors (never a shell), private ASCII working directory, captured
//! output, timeout and cancellation with kill + reap.

use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use johjoh_profiles::bundle::{Bundle, ToolRef};

use crate::CtrError;

#[derive(Clone, Debug)]
pub struct Tool {
    pub name: &'static str,
    pub path: PathBuf,
    pub version: String,
}

#[derive(Clone, Debug)]
pub struct Tools {
    pub makerom: Tool,
    pub bannertool: Tool,
}

impl Tools {
    /// Verify every bundled executable and support library, then return
    /// their paths. Fails if anything is missing or altered.
    pub fn from_bundle(bundle: &Bundle) -> Result<Tools, CtrError> {
        let t = bundle.tools()?;
        for lib in &t.support {
            bundle.verified_ref(lib)?;
        }
        let tool = |name: &'static str, r: &ToolRef| -> Result<Tool, CtrError> {
            Ok(Tool { name, path: bundle.verified(&r.file, &r.sha256)?, version: r.version.clone() })
        };
        Ok(Tools { makerom: tool("makerom", &t.makerom)?, bannertool: tool("bannertool", &t.bannertool)? })
    }

    /// Developer override (`--unsafe-developer-tools`): unverified paths.
    pub fn unverified(makerom: PathBuf, bannertool: PathBuf) -> Tools {
        Tools {
            makerom: Tool { name: "makerom", path: makerom, version: "override".into() },
            bannertool: Tool { name: "bannertool", path: bannertool, version: "override".into() },
        }
    }
}

pub struct RunOutput {
    pub stdout: String,
    pub stderr: String,
}

pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(120);

/// Run `tool` with `args` in `cwd`. Output is captured; the child is killed
/// and reaped on timeout or cancellation.
pub fn run(tool: &Tool, args: &[OsString], cwd: &Path, timeout: Duration, cancel: &AtomicBool) -> Result<RunOutput, CtrError> {
    let mut cmd = Command::new(&tool.path);
    cmd.args(args).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // Only the tool's own directory (its bundled runtime DLLs) and the OS on
    // the search path: never whatever the host PATH resolves.
    if let Some(dir) = tool.path.parent() {
        let mut path = OsString::from(dir);
        #[cfg(windows)]
        if let Some(root) = std::env::var_os("SystemRoot") {
            path.push(";");
            path.push(Path::new(&root).join("System32"));
        }
        #[cfg(not(windows))]
        path.push(":/usr/bin:/bin");
        cmd.env("PATH", path);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|e| CtrError::Tool {
        tool: tool.name,
        status: "could not start".into(),
        detail: e.to_string(),
    })?;
    let mut out_pipe = child.stdout.take().unwrap();
    let mut err_pipe = child.stderr.take().unwrap();
    let out_t = std::thread::spawn(move || {
        let mut s = Vec::new();
        let _ = out_pipe.read_to_end(&mut s);
        s
    });
    let err_t = std::thread::spawn(move || {
        let mut s = Vec::new();
        let _ = err_pipe.read_to_end(&mut s);
        s
    });
    let start = Instant::now();
    let status = loop {
        if let Some(st) = child.try_wait()? {
            break Ok(st);
        }
        if cancel.load(Ordering::Relaxed) {
            break Err(CtrError::Cancelled);
        }
        if start.elapsed() > timeout {
            break Err(CtrError::Timeout { tool: tool.name, secs: timeout.as_secs() });
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    if status.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let stdout = String::from_utf8_lossy(&out_t.join().unwrap_or_default()).into_owned();
    let stderr = String::from_utf8_lossy(&err_t.join().unwrap_or_default()).into_owned();
    let status = status?;
    if !status.success() {
        let detail = [stderr.trim(), stdout.trim()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("\n");
        return Err(CtrError::Tool { tool: tool.name, status: status.to_string(), detail });
    }
    Ok(RunOutput { stdout, stderr })
}
