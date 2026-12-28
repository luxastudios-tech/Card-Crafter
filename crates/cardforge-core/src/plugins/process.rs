//! Talking to a running plugin.
//!
//! One JSON object per line. The app writes to the program's standard input:
//!
//! - `{"id": 1, "method": "text.toAbilities", "params": {...}}`
//! - `{"cancel": 1}`
//!
//! The program answers on standard output, in any order:
//!
//! - `{"id": 1, "progress": {...}}`, any number of times
//! - `{"id": 1, "result": ...}` or `{"id": 1, "error": "in plain words"}`
//!
//! It ends when its input closes, so it never outlives the app. No port is
//! opened. Anything it writes to standard error goes to the app's log.

use crate::error::{CoreError, CoreResult};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The longest line a plugin may send.
const MAX_LINE: u64 = 8 * 1024 * 1024;
const STOPPED: &str = "the plugin stopped unexpectedly";

#[derive(Deserialize)]
struct Reply {
    id: u64,
    progress: Option<Value>,
    result: Option<Value>,
    error: Option<String>,
}

enum News {
    Progress(Value),
    Done(Result<Value, String>),
}

type Waiting = Arc<Mutex<Option<HashMap<u64, Sender<News>>>>>;

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

pub struct Process {
    child: Mutex<Child>,
    input: Mutex<Option<ChildStdin>>,
    /// The calls without an answer yet; `None` once the program has ended.
    waiting: Waiting,
    next: AtomicU64,
}

impl Process {
    pub fn start(program: &Path, folder: &Path) -> CoreResult<Self> {
        let mut c = Command::new(program);
        c.current_dir(folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            c.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = c.spawn().map_err(|e| CoreError::io(program, e))?;
        let name = program
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let input = child.stdin.take();
        let waiting: Waiting = Arc::new(Mutex::new(Some(HashMap::new())));
        if let Some(out) = child.stdout.take() {
            let waiting = waiting.clone();
            std::thread::spawn(move || {
                listen(BufReader::new(out), &waiting);
                // Dropping the senders tells every caller that it ended.
                held(&waiting).take();
            });
        }
        if let Some(err) = child.stderr.take() {
            std::thread::spawn(move || {
                let mut r = BufReader::new(err);
                let mut line = Vec::new();
                while (&mut r)
                    .take(4096)
                    .read_until(b'\n', &mut line)
                    .is_ok_and(|n| n > 0)
                {
                    tracing::info!(plugin = %name, "{}", String::from_utf8_lossy(&line).trim_end());
                    line.clear();
                }
            });
        }
        Ok(Process {
            child: Mutex::new(child),
            input: Mutex::new(input),
            waiting,
            next: AtomicU64::new(1),
        })
    }

    pub fn running(&self) -> bool {
        held(&self.waiting).is_some()
    }

    fn send(&self, v: &Value) -> CoreResult<()> {
        let mut line = v.to_string();
        line.push('\n');
        let mut input = held(&self.input);
        input
            .as_mut()
            .and_then(|i| i.write_all(line.as_bytes()).and_then(|()| i.flush()).ok())
            .ok_or_else(|| CoreError::Other(STOPPED.into()))
    }

    /// Ask for something and wait for the answer. `limit` is the longest
    /// silence allowed; progress counts as a sign of life.
    pub fn call(
        &self,
        method: &str,
        params: Value,
        limit: Duration,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(Value),
    ) -> CoreResult<Value> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = channel();
        held(&self.waiting)
            .as_mut()
            .ok_or_else(|| CoreError::Other(STOPPED.into()))?
            .insert(id, tx);
        let forget = || {
            if let Some(w) = held(&self.waiting).as_mut() {
                w.remove(&id);
            }
        };
        if let Err(e) = self.send(&json!({"id": id, "method": method, "params": params})) {
            forget();
            return Err(e);
        }
        let mut heard = Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok(News::Progress(p)) => {
                    heard = Instant::now();
                    progress(p);
                }
                Ok(News::Done(r)) => return r.map_err(CoreError::Other),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(CoreError::Other(STOPPED.into()))
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            let cancelled = cancel.load(Ordering::Relaxed);
            if cancelled || heard.elapsed() > limit {
                forget();
                let _ = self.send(&json!({"cancel": id}));
                return Err(if cancelled {
                    CoreError::Cancelled("the plugin's work".into())
                } else {
                    CoreError::Other("the plugin took too long to answer".into())
                });
            }
        }
    }

    /// End the program: ask by closing its input, then make it.
    pub fn stop(&self) {
        held(&self.input).take();
        let mut child = held(&self.child);
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            if !matches!(child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.stop();
    }
}

fn listen(mut out: impl BufRead, waiting: &Waiting) {
    let mut line = Vec::new();
    loop {
        line.clear();
        match (&mut out).take(MAX_LINE + 1).read_until(b'\n', &mut line) {
            Ok(n) if n > 0 => {}
            _ => return,
        }
        if line.len() as u64 > MAX_LINE {
            tracing::warn!(
                "a plugin sent a message that is too long; not listening to it any more"
            );
            return;
        }
        let Ok(r) = serde_json::from_slice::<Reply>(&line) else {
            tracing::warn!("a plugin sent something that is not an answer");
            continue;
        };
        let mut w = held(waiting);
        let Some(w) = w.as_mut() else { return };
        if let Some(p) = r.progress {
            if let Some(tx) = w.get(&r.id) {
                let _ = tx.send(News::Progress(p));
            }
        } else if let Some(tx) = w.remove(&r.id) {
            let _ = tx.send(News::Done(match r.error {
                Some(e) => Err(e),
                None => Ok(r.result.unwrap_or(Value::Null)),
            }));
        }
    }
}
