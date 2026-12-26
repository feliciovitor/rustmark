use std::io::Read;
use std::net::TcpListener;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Weak};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use signal_hook::iterator::{Handle as SignalHandle, Signals};
use signal_hook::consts::{SIGINT, SIGTERM};

/// Windows has no process groups, so teardown needs a different mechanism.
/// This port targets Unix; the process-group logic below is Unix-only.

pub fn reserve_port() -> Result<u16, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    let port = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .port();
    drop(listener);
    Ok(port)
}

pub struct ServeHandle {
    pub url: String,
    pub port: u16,
    inner: Arc<ServeInner>,
}

impl ServeHandle {
    pub fn stop(&self) {
        self.inner.stop();
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ServeOptions {
    /// Milliseconds to wait for the server to answer.
    pub timeout_ms: u64,
    /// Milliseconds between the polite signal and the forceful one.
    pub grace_ms: u64,
    /// Stream the served command's output instead of capturing it.
    pub verbose: bool,
}

impl Default for ServeOptions {
    fn default() -> Self {
        Self {
            timeout_ms: 60_000,
            grace_ms: 5_000,
            verbose: false,
        }
    }
}

fn describe_output(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let lines = trimmed
        .split('\n')
        .map(|line| format!("    {line}"))
        .collect::<Vec<_>>()
        .join("\n");
    format!("\n\n  Output from the server command:\n{lines}")
}

fn format_secs(ms: u64) -> String {
    if ms % 1000 == 0 {
        format!("{}", ms / 1000)
    } else {
        let s = format!("{:.3}", ms as f64 / 1000.0);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn append_tail(tail: &Mutex<String>, chunk: &str) {
    let Ok(mut guard) = tail.lock() else {
        return;
    };
    guard.push_str(chunk);
    let count = guard.chars().count();
    if count > 2000 {
        let skip = count - 2000;
        *guard = guard.chars().skip(skip).collect();
    }
}

fn tail_snapshot(tail: &Mutex<String>) -> String {
    tail.lock().map(|g| g.clone()).unwrap_or_default()
}

fn spawn_reader<R: Read + Send + 'static>(mut reader: R, tail: Arc<Mutex<String>>) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut buf = [0u8; 1024];
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    let chunk = String::from_utf8_lossy(&buf[..n]).into_owned();
                    append_tail(&tail, &chunk);
                }
                Err(_) => break,
            }
        }
    })
}

struct ServeInner {
    pid: u32,
    grace_ms: u64,
    stopped: AtomicBool,
    child: Mutex<Option<Child>>,
    readers: Mutex<Vec<JoinHandle<()>>>,
}

impl ServeInner {
    fn signal_tree(pid: u32, force: bool) {
        let sig = if force { libc::SIGKILL } else { libc::SIGTERM };
        let r = unsafe { libc::kill(-(pid as i32), sig) };
        if r != 0 {
            unsafe {
                libc::kill(pid as i32, sig);
            }
        }
    }

    /// True while any process in the child's tree remains.
    fn group_alive(pid: u32, child: &mut Child) -> bool {
        let _ = child.try_wait();
        let r = unsafe { libc::kill(-(pid as i32), 0) };
        if r == 0 {
            return true;
        }
        let err = std::io::Error::last_os_error().raw_os_error();
        // ESRCH is the only answer that means "nothing left"; EPERM means
        // something is still there that we merely cannot signal.
        err != Some(libc::ESRCH)
    }

    fn kill_tree(&self) {
        let Ok(mut guard) = self.child.lock() else {
            return;
        };
        let Some(child) = guard.as_mut() else {
            return;
        };
        Self::signal_tree(self.pid, false);

        let deadline = Instant::now() + Duration::from_millis(self.grace_ms);
        while Instant::now() < deadline && Self::group_alive(self.pid, child) {
            thread::sleep(Duration::from_millis(50));
        }

        if !Self::group_alive(self.pid, child) {
            return;
        }

        Self::signal_tree(self.pid, true);
        let hard_deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < hard_deadline && Self::group_alive(self.pid, child) {
            thread::sleep(Duration::from_millis(50));
        }
    }

    fn join_readers(&self) {
        let handles: Vec<JoinHandle<()>> = match self.readers.lock() {
            Ok(mut g) => g.drain(..).collect(),
            Err(_) => Vec::new(),
        };
        for handle in handles {
            let _ = handle.join();
        }
    }

    fn stop(&self) {
        if self.stopped.swap(true, Ordering::SeqCst) {
            return;
        }
        unregister_server(self);
        self.kill_tree();
        self.join_readers();
    }
}

impl Drop for ServeInner {
    fn drop(&mut self) {
        // Never leave an orphaned server behind if the handle is dropped.
        if !self.stopped.swap(true, Ordering::SeqCst) {
            unregister_server(self);
            self.kill_tree();
            self.join_readers();
        }
    }
}

struct SignalThread {
    handle: SignalHandle,
    join: JoinHandle<()>,
}

#[derive(Default)]
struct SignalRegistry {
    servers: Vec<Weak<ServeInner>>,
    thread: Option<SignalThread>,
}

static REGISTRY: LazyLock<Mutex<SignalRegistry>> =
    LazyLock::new(|| Mutex::new(SignalRegistry::default()));

fn ensure_signal_thread(reg: &mut SignalRegistry) {
    if reg.thread.is_some() {
        return;
    }
    let Ok(mut signals) = Signals::new([SIGINT, SIGTERM]) else {
        return;
    };
    let handle = signals.handle();
    let join = thread::spawn(move || {
        for sig in signals.forever() {
            let servers: Vec<Arc<ServeInner>> = match REGISTRY.lock() {
                Ok(reg) => reg.servers.iter().filter_map(Weak::upgrade).collect(),
                Err(_) => Vec::new(),
            };
            for server in servers {
                server.kill_tree();
            }
            // Installing a signal listener suppresses the default termination,
            // so we have to terminate ourselves.
            let code = if sig == SIGINT { 130 } else { 143 };
            std::process::exit(code);
        }
    });
    reg.thread = Some(SignalThread { handle, join });
}

fn register_server(inner: &Arc<ServeInner>) {
    let Ok(mut reg) = REGISTRY.lock() else {
        return;
    };
    reg.servers.retain(|w| w.strong_count() > 0);
    reg.servers.push(Arc::downgrade(inner));
    ensure_signal_thread(&mut reg);
}

fn unregister_server(inner: &ServeInner) {
    let ptr = inner as *const ServeInner;
    let thread = {
        let Ok(mut reg) = REGISTRY.lock() else {
            return;
        };
        reg.servers.retain(|w| w.as_ptr() != ptr && w.strong_count() > 0);
        if reg.servers.is_empty() {
            reg.thread.take()
        } else {
            None
        }
    };
    if let Some(t) = thread {
        t.handle.close();
        let _ = t.join.join();
    }
}

fn probe_http(url: &str) -> Result<(), String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(2))
        .build();
    match agent.get(url).call() {
        Ok(_) => Ok(()),
        Err(ureq::Error::Status(code, _)) => {
            if code < 500 {
                Ok(())
            } else {
                Err(format!("HTTP {code}"))
            }
        }
        Err(e) => Err(e.to_string()),
    }
}

/// Start `command`, wait for it to serve, and return a handle to stop it.
///
/// The port is passed both as `PORT` in the environment and by substituting
/// `{port}` anywhere in the command.
pub fn start_server(command: &str, options: ServeOptions) -> Result<ServeHandle, String> {
    let port = reserve_port()?;
    let url = format!("http://localhost:{port}");
    let resolved = command.replace("{port}", &port.to_string());

    let mut cmd = Command::new("sh");
    cmd.arg("-c").arg(&resolved);
    cmd.env("PORT", port.to_string());
    if options.verbose {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit());
    } else {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
    }
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }

    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let pid = child.id();
    let tail = Arc::new(Mutex::new(String::new()));
    let mut readers = Vec::new();
    if !options.verbose {
        if let Some(stdout) = child.stdout.take() {
            readers.push(spawn_reader(stdout, Arc::clone(&tail)));
        }
        if let Some(stderr) = child.stderr.take() {
            readers.push(spawn_reader(stderr, Arc::clone(&tail)));
        }
    }

    let inner = Arc::new(ServeInner {
        pid,
        grace_ms: options.grace_ms,
        stopped: AtomicBool::new(false),
        child: Mutex::new(Some(child)),
        readers: Mutex::new(readers),
    });
    register_server(&inner);

    match wait_for_server(&url, options.timeout_ms, &inner, &tail) {
        Ok(()) => Ok(ServeHandle { url, port, inner }),
        Err(err) => {
            inner.stop();
            Err(err)
        }
    }
}

fn drain_output(readers: &Mutex<Vec<JoinHandle<()>>>) {
    let deadline = Instant::now() + Duration::from_millis(250);
    loop {
        let all_done = match readers.lock() {
            Ok(g) => g.iter().all(|h| h.is_finished()),
            Err(_) => true,
        };
        if all_done || Instant::now() >= deadline {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn wait_for_server(
    url: &str,
    timeout_ms: u64,
    inner: &ServeInner,
    tail: &Mutex<String>,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let mut last_error = "no response".to_string();

    while Instant::now() < deadline {
        {
            let Ok(mut guard) = inner.child.lock() else {
                return Err("Server process handle was lost".to_string());
            };
            if let Some(child) = guard.as_mut() {
                if let Ok(Some(status)) = child.try_wait() {
                    drain_output(&inner.readers);
                    let code = status.code().unwrap_or(-1);
                    return Err(format!(
                        "Server command exited with code {code} before serving {url}{}",
                        describe_output(&tail_snapshot(tail))
                    ));
                }
            }
        }

        match probe_http(url) {
            Ok(()) => return Ok(()),
            Err(err) => last_error = err,
        }

        thread::sleep(Duration::from_millis(250));
    }

    Err(format!(
        "Timed out after {}s waiting for {url} ({last_error}){}",
        format_secs(timeout_ms),
        describe_output(&tail_snapshot(tail))
    ))
}
