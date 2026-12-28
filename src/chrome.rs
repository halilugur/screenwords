//! One headless Chrome, driven from this process over the DevTools protocol.
//!
//! Chrome is the film's renderer: the player page draws every frame, and the
//! MP4 render, `preview_frames` and page screenshots all ask it through
//! here. The protocol is JSON over a WebSocket; both ends of that are small
//! enough to live in this file (RFC 6455 client: text frames, fragments,
//! ping/pong), so nothing but Chrome itself is needed.
//!
//! [`Chrome`] is a browser with one page attached: `send` a protocol method,
//! `evaluate` an expression, `navigate` and wait for load. [`Stage`] is that
//! page holding a Screenwords player, sized to the project's frame and drawn
//! only when asked.

use crate::json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The Chrome every film is drawn with: one fixed build of Chrome for
/// Testing, fetched once by this program into [`crate::fetch::home`]. The
/// same build on every machine draws the same pixels and has the same
/// encoders, and an update of the system's own Chrome changes nothing.
pub const PINNED_CHROME: &str = "158.0.8127.107";

/// This system's name in Chrome for Testing's downloads, and where the
/// program sits inside the unpacked folder.
fn pinned_platform() -> Option<(&'static str, &'static str)> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => ("mac-arm64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing"),
        ("macos", "x86_64") => ("mac-x64", "Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing"),
        ("linux", "x86_64") => ("linux64", "chrome"),
        ("linux", "aarch64") => ("linux-arm64", "chrome"),
        ("windows", "x86_64") => ("win64", "chrome.exe"),
        _ => return None,
    })
}

/// Where the pinned Chrome's program is, once installed.
fn pinned_path() -> Option<PathBuf> {
    let (platform, program) = pinned_platform()?;
    Some(crate::fetch::home().join("chrome").join(PINNED_CHROME).join(format!("chrome-{platform}")).join(program))
}

/// The system's own Chrome, where each system installs it.
fn system_chrome() -> Option<PathBuf> {
    let known: &[&str] = if cfg!(target_os = "macos") {
        &["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "/Applications/Chromium.app/Contents/MacOS/Chromium"]
    } else if cfg!(windows) {
        &["C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", "C:\\Program Files (x86)\\Google\\Chrome\\Application\\chrome.exe"]
    } else {
        &["/usr/bin/google-chrome", "/usr/bin/google-chrome-stable", "/usr/bin/chromium", "/usr/bin/chromium-browser", "/snap/bin/chromium"]
    };
    known.iter().map(PathBuf::from).find(|p| p.exists())
}

/// Unpacks a zip into `dest`, keeping what a program needs to run: which
/// files may be executed, and links (a Mac application is full of them).
fn unpack(zip: &[u8], dest: &Path) -> Result<(), String> {
    let entries = crate::zip::read_entries(zip).map_err(|e| e.to_string())?;
    for entry in &entries {
        if entry.name.split('/').any(|part| part == "..") || entry.name.starts_with('/') {
            return Err(format!("the archive names a path outside itself: {}", entry.name));
        }
        let path = dest.join(&entry.name);
        if entry.is_dir() {
            std::fs::create_dir_all(&path).map_err(|e| format!("cannot create {}: {e}", path.display()))?;
            continue;
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        }
        let bytes = crate::zip::extract(zip, entry).map_err(|e| e.to_string())?;
        let mode = entry.external_attr >> 16;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if mode & 0o170000 == 0o120000 {
                let target = String::from_utf8(bytes).map_err(|_| format!("{}: a link to nowhere", entry.name))?;
                std::os::unix::fs::symlink(&target, &path).map_err(|e| format!("cannot link {}: {e}", path.display()))?;
                continue;
            }
            std::fs::write(&path, &bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            if mode & 0o777 != 0 {
                std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode & 0o777)).map_err(|e| format!("cannot set {}: {e}", path.display()))?;
            }
        }
        #[cfg(not(unix))]
        {
            let _ = mode;
            std::fs::write(&path, &bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        }
    }
    Ok(())
}

/// Fetches and unpacks the pinned Chrome (about 200 MB, once) and returns
/// its program. `say` hears how far the download is.
pub fn install_pinned_chrome(say: &dyn Fn(u64, u64)) -> Result<PathBuf, String> {
    let (platform, _) = pinned_platform().ok_or_else(|| format!("there is no Chrome for Testing for {} {}", std::env::consts::OS, std::env::consts::ARCH))?;
    let program = pinned_path().expect("a platform");
    if program.exists() {
        return Ok(program);
    }
    let folder = crate::fetch::home().join("chrome");
    let zip_path = folder.join(format!("chrome-{platform}-{PINNED_CHROME}.zip"));
    let url = format!("https://storage.googleapis.com/chrome-for-testing-public/{PINNED_CHROME}/{platform}/chrome-{platform}.zip");
    crate::fetch::download(&url, &zip_path, say)?;
    let zip = std::fs::read(&zip_path).map_err(|e| format!("cannot read {}: {e}", zip_path.display()))?;
    // Unpacked beside its place and moved in whole: a folder that is there is complete.
    let staging = folder.join(format!("{PINNED_CHROME}.{}.part", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    let unpacked = unpack(&zip, &staging).and_then(|_| {
        let place = folder.join(PINNED_CHROME);
        match std::fs::rename(&staging, &place) {
            Ok(()) => Ok(()),
            // Another run put it there first.
            Err(_) if program.exists() => Ok(()),
            Err(e) => Err(format!("cannot move Chrome into {}: {e}", place.display())),
        }
    });
    let _ = std::fs::remove_dir_all(&staging);
    match unpacked {
        Ok(()) => {
            let _ = std::fs::remove_file(&zip_path);
            Ok(program)
        }
        Err(e) => {
            // A broken archive is fetched again next time.
            let _ = std::fs::remove_file(&zip_path);
            Err(format!("Chrome {PINNED_CHROME} could not be unpacked: {e}"))
        }
    }
}

/// The Chrome to use, without fetching anything: `CHROME_PATH` when set,
/// else the pinned build when it is installed, else the system's own.
/// The path may not exist when there is none at all.
pub fn chrome_path() -> PathBuf {
    if let Some(path) = std::env::var_os("CHROME_PATH").filter(|p| !p.is_empty()) {
        return PathBuf::from(path);
    }
    pinned_path().filter(|p| p.exists()).or_else(system_chrome).or_else(pinned_path).unwrap_or_else(|| PathBuf::from("chrome"))
}

/// The Chrome to use, fetched first when need be: `CHROME_PATH` when set;
/// else the pinned build, installed on its first use. SCREENWORDS_CHROME=system
/// asks for the system's own Chrome instead, which is also what is used —
/// with a line on stderr — when the pinned one cannot be fetched.
pub fn ensure_chrome() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("CHROME_PATH").filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    if std::env::var("SCREENWORDS_CHROME").as_deref() == Ok("system") {
        return system_chrome().ok_or_else(|| "SCREENWORDS_CHROME=system and no Chrome is installed on this system".to_string());
    }
    if let Some(program) = pinned_path().filter(|p| p.exists()) {
        return Ok(program);
    }
    eprintln!("screenwords: fetching Chrome {PINNED_CHROME} (about 200 MB, once) into {}", crate::fetch::home().join("chrome").display());
    match install_pinned_chrome(&crate::fetch::say_progress("Chrome")) {
        Ok(program) => Ok(program),
        Err(why) => match system_chrome() {
            Some(own) => {
                eprintln!("screenwords: {why}; using {} instead (frames may differ from the pinned build's)", own.display());
                Ok(own)
            }
            None => Err(format!("{why}, and no Chrome is installed on this system (set CHROME_PATH to one)")),
        },
    }
}

/// How long one protocol call may take before Chrome counts as stuck: a
/// frozen renderer becomes an error to report, not a render that never ends.
const CALL_TIMEOUT: Duration = Duration::from_secs(300);

/// A folder of this process's own under the system's temporary one.
pub(crate) fn temp_dir(prefix: &str) -> Result<PathBuf, String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("{prefix}{}-{nanos:x}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::SeqCst)));
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    Ok(dir)
}

/// Lowers a child's priority, so the machine stays usable while it works.
pub(crate) fn lower_priority(child: &Child) {
    #[cfg(unix)]
    {
        extern "C" {
            fn setpriority(which: i32, who: u32, priority: i32) -> i32;
        }
        // SAFETY: a plain system call on a process id we own; a failure is ignored.
        unsafe {
            setpriority(0, child.id(), 10);
        }
    }
    #[cfg(not(unix))]
    let _ = child;
}

/// Has the system end the child when the thread that starts it is gone, however
/// that came about: a killed process runs no handler, and its Chrome would go
/// on drawing. Only a child used no longer than its thread lives may ask for it.
pub(crate) fn end_with_us(command: &mut Command) {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        extern "C" {
            fn prctl(option: i32, ...) -> i32;
        }
        const PR_SET_PDEATHSIG: i32 = 1;
        const SIGKILL: std::ffi::c_ulong = 9;
        let us = std::process::id();
        // SAFETY: between fork and exec only two plain system calls are made.
        unsafe {
            command.pre_exec(move || {
                if prctl(PR_SET_PDEATHSIG, SIGKILL) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                // gone already, before the wish was heard
                if std::os::unix::process::parent_id() != us {
                    return Err(std::io::ErrorKind::BrokenPipe.into());
                }
                Ok(())
            });
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = command;
}

/// The children to take down with this process: a Chrome or an encoder left
/// running after Ctrl-C would hold the machine for nothing.
static CHILDREN: [AtomicU32; 8] = [const { AtomicU32::new(0) }; 8];

/// Remembers a child until [`forget_child`]; the first call also makes
/// Ctrl-C and a polite kill end the children before this process.
pub(crate) fn remember_child(child: &Child) {
    #[cfg(unix)]
    {
        extern "C" {
            fn signal(signum: i32, handler: extern "C" fn(i32)) -> usize;
            fn kill(pid: i32, sig: i32) -> i32;
            fn _exit(code: i32) -> !;
        }
        extern "C" fn on_signal(signum: i32) {
            for slot in &CHILDREN {
                let pid = slot.load(Ordering::SeqCst);
                if pid != 0 {
                    // SAFETY: kill and _exit are async-signal-safe.
                    unsafe {
                        kill(pid as i32, 9);
                    }
                }
            }
            unsafe { _exit(128 + signum) }
        }
        static ONCE: std::sync::Once = std::sync::Once::new();
        // SAFETY: installs a handler that only calls async-signal-safe functions.
        ONCE.call_once(|| unsafe {
            signal(2, on_signal);
            signal(15, on_signal);
        });
    }
    for slot in &CHILDREN {
        if slot.compare_exchange(0, child.id(), Ordering::SeqCst, Ordering::SeqCst).is_ok() {
            return;
        }
    }
}

pub(crate) fn forget_child(child: &Child) {
    for slot in &CHILDREN {
        let _ = slot.compare_exchange(child.id(), 0, Ordering::SeqCst, Ordering::SeqCst);
    }
}

/// A WebSocket client connection (RFC 6455) carrying text messages.
struct Socket {
    reader: BufReader<TcpStream>,
    writer: TcpStream,
}

impl Socket {
    /// Opens `ws://host:port/path`.
    fn open(url: &str) -> Result<Socket, String> {
        let rest = url.strip_prefix("ws://").ok_or_else(|| format!("not a ws:// address: {url}"))?;
        let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
        let mut stream = TcpStream::connect(host).map_err(|e| format!("cannot reach Chrome at {host}: {e}"))?;
        stream.set_nodelay(true).ok();
        stream.set_read_timeout(Some(CALL_TIMEOUT)).ok();
        let request = format!(
            "GET /{path} HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: c2NyZWVud29yZHMtY2RwIQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).map_err(|e| format!("Chrome closed the connection: {e}"))?;
        let mut reader = BufReader::with_capacity(1 << 16, stream.try_clone().map_err(|e| e.to_string())?);
        let mut status = String::new();
        reader.read_line(&mut status).map_err(|e| format!("Chrome did not answer: {e}"))?;
        if !status.contains(" 101 ") {
            return Err(format!("Chrome refused the connection: {}", status.trim()));
        }
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).map_err(|e| e.to_string())? == 0 || line == "\r\n" {
                break;
            }
        }
        Ok(Socket { reader, writer: stream })
    }

    fn write_frame(&mut self, opcode: u8, payload: &[u8]) -> Result<(), String> {
        let mut head = Vec::with_capacity(14);
        head.push(0x80 | opcode);
        // A client's frames are masked; a key of zeros is a valid key and
        // leaves the payload as it is.
        match payload.len() {
            n if n < 126 => head.push(0x80 | n as u8),
            n if n < 65536 => {
                head.push(0x80 | 126);
                head.extend_from_slice(&(n as u16).to_be_bytes());
            }
            n => {
                head.push(0x80 | 127);
                head.extend_from_slice(&(n as u64).to_be_bytes());
            }
        }
        head.extend_from_slice(&[0; 4]);
        self.writer.write_all(&head).and_then(|_| self.writer.write_all(payload)).map_err(|e| format!("Chrome closed the connection: {e}"))
    }

    /// The next whole text message, or None when `until` passes first.
    fn read(&mut self, until: Option<Instant>) -> Result<Option<String>, String> {
        let mut message: Vec<u8> = Vec::new();
        loop {
            let wait = match until {
                Some(end) => match end.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) {
                    Some(left) => left,
                    None if message.is_empty() => return Ok(None),
                    None => CALL_TIMEOUT,
                },
                None => CALL_TIMEOUT,
            };
            self.writer.set_read_timeout(Some(wait)).ok();
            let mut head = [0u8; 2];
            match self.reader.read_exact(&mut head) {
                Ok(()) => {}
                Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                    if until.is_some() && message.is_empty() {
                        return Ok(None);
                    }
                    return Err(format!("Chrome did not answer for {} s", CALL_TIMEOUT.as_secs()));
                }
                Err(e) => return Err(format!("Chrome closed the connection: {e}")),
            }
            // The rest of a frame that has started is always waited for.
            self.writer.set_read_timeout(Some(CALL_TIMEOUT)).ok();
            let (fin, opcode) = (head[0] & 0x80 != 0, head[0] & 0x0f);
            let mut len = (head[1] & 0x7f) as u64;
            let broken = |e: std::io::Error| format!("Chrome closed the connection: {e}");
            if len == 126 {
                let mut b = [0u8; 2];
                self.reader.read_exact(&mut b).map_err(broken)?;
                len = u16::from_be_bytes(b) as u64;
            } else if len == 127 {
                let mut b = [0u8; 8];
                self.reader.read_exact(&mut b).map_err(broken)?;
                len = u64::from_be_bytes(b);
            }
            let mut mask = [0u8; 4];
            if head[1] & 0x80 != 0 {
                self.reader.read_exact(&mut mask).map_err(broken)?;
            }
            let mut payload = Vec::new();
            let target = if matches!(opcode, 0 | 1 | 2) { &mut message } else { &mut payload };
            let start = target.len();
            target.resize(start + len as usize, 0);
            self.reader.read_exact(&mut target[start..]).map_err(broken)?;
            if mask != [0; 4] {
                for (i, b) in target[start..].iter_mut().enumerate() {
                    *b ^= mask[i % 4];
                }
            }
            match opcode {
                0..=2 if fin => return String::from_utf8(message).map(Some).map_err(|_| "Chrome sent text that is not UTF-8".to_string()),
                0..=2 => {}
                8 => return Err("Chrome closed the connection".into()),
                9 => self.write_frame(10, &payload)?,
                _ => {}
            }
        }
    }
}

/// One headless Chrome with its first page attached. Dropping it ends the
/// browser and removes its profile.
pub struct Chrome {
    child: Child,
    profile: PathBuf,
    socket: Socket,
    session: String,
    next_id: i64,
    /// Protocol events not yet asked about, by method name.
    events: Vec<String>,
}

impl Chrome {
    pub fn open() -> Result<Chrome, String> {
        let path = ensure_chrome()?;
        let profile = temp_dir("sw-chrome-")?;
        let blank = profile.join("blank.html");
        std::fs::write(&blank, "<!doctype html><title>screenwords</title>").map_err(|e| format!("cannot write {}: {e}", blank.display()))?;
        let mut command = Command::new(&path);
        end_with_us(&mut command);
        let mut child = command
            .args([
                "--headless=new",
                "--remote-debugging-port=0",
                "--window-size=800,600",
                "--hide-scrollbars",
                "--mute-audio",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-extensions",
                "--disable-background-networking",
                "--disable-sync",
                "--disable-background-timer-throttling",
                "--disable-renderer-backgrounding",
                // a screenshot is the finished frame: animations stay on the
                // main thread and every compositor stage has run before it is
                // taken, so the same frame is the same pixels on every run
                "--disable-threaded-animation",
                "--run-all-compositor-stages-before-draw",
                "--disable-checker-imaging",
                // pages here are this program's own: a film's page may read
                // the footage beside it, and a video's frames may be read back
                "--allow-file-access-from-files",
            ])
            .args(std::env::var("CHROME_FLAGS").unwrap_or_default().split_whitespace())
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                let _ = std::fs::remove_dir_all(&profile);
                format!("cannot start Chrome ({}): {e}", path.display())
            })?;
        remember_child(&child);
        lower_priority(&child);
        // Chrome names its debugging address on stderr once it listens; the
        // rest of what it prints is read and dropped so it never blocks.
        let stderr = child.stderr.take().expect("piped stderr");
        let (found, address) = std::sync::mpsc::channel::<String>();
        std::thread::spawn(move || {
            let mut said = String::new();
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if let Some(at) = line.find("ws://") {
                    let _ = found.send(line[at..].trim().to_string());
                } else if said.len() < 2000 {
                    said.push_str(&line);
                    said.push('\n');
                }
            }
            let _ = found.send(format!("!{}", said.trim()));
        });
        let opened = (|| -> Result<Socket, String> {
            let url = match address.recv_timeout(Duration::from_secs(30)) {
                Ok(url) if !url.starts_with('!') => url,
                Ok(said) => return Err(format!("Chrome stopped before it could be driven: {}", said[1..].lines().last().unwrap_or("no output"))),
                Err(_) => return Err("Chrome did not open a debugging address in 30 s".into()),
            };
            Socket::open(&url)
        })();
        let socket = match opened {
            Ok(socket) => socket,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                forget_child(&child);
                let _ = std::fs::remove_dir_all(&profile);
                return Err(e);
            }
        };
        let mut chrome = Chrome { child, profile, socket, session: String::new(), next_id: 0, events: Vec::new() };
        let targets = chrome.send("Target.getTargets", Value::obj())?;
        let page = targets
            .get("targetInfos")
            .and_then(Value::as_array)
            .and_then(|list| list.iter().find(|t| t.get("type").and_then(Value::as_str) == Some("page")))
            .and_then(|t| t.get("targetId").and_then(Value::as_str))
            .ok_or("Chrome opened no page")?
            .to_string();
        let mut attach = Value::obj();
        attach.set("targetId", Value::str(&page));
        attach.set("flatten", Value::Bool(true));
        chrome.session = chrome.send("Target.attachToTarget", attach)?.get("sessionId").and_then(Value::as_str).ok_or("Chrome attached no page")?.to_string();
        chrome.send("Page.enable", Value::obj())?;
        // An empty page of this machine's own, not about:blank: Chrome gives
        // its encoders and decoders only to a page it can trust. Opened here
        // and waited for, so nothing a caller puts on the page is lost to a
        // page still on its way in.
        chrome.navigate(&file_url(&blank), Duration::from_secs(15))?;
        Ok(chrome)
    }

    /// One protocol call on the page: its result, or the protocol's error.
    pub fn send(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next_id += 1;
        let id = self.next_id;
        let mut call = Value::obj();
        call.set("id", Value::Int(id));
        call.set("method", Value::str(method));
        call.set("params", params);
        if !self.session.is_empty() {
            call.set("sessionId", Value::str(&self.session));
        }
        self.socket.write_frame(1, call.to_string().as_bytes())?;
        loop {
            let text = self.socket.read(None)?.ok_or_else(|| format!("{method}: no answer"))?;
            let mut message = Value::parse(&text).map_err(|e| format!("{method}: Chrome's answer is not JSON ({e})"))?;
            if message.get("id").and_then(Value::as_i64) != Some(id) {
                self.note(&message);
                continue;
            }
            if let Some(error) = message.get("error") {
                return Err(format!("{method}: {}", error.get("message").and_then(Value::as_str).unwrap_or("failed")));
            }
            return Ok(message.remove("result").unwrap_or(Value::Null));
        }
    }

    fn note(&mut self, message: &Value) {
        if let Some(method) = message.get("method").and_then(Value::as_str) {
            if self.events.len() < 256 {
                self.events.push(method.to_string());
            }
        }
    }

    /// Waits until the page has sent `event`; false when `timeout` passes first.
    fn wait_event(&mut self, event: &str, timeout: Duration) -> Result<bool, String> {
        let until = Instant::now() + timeout;
        loop {
            if let Some(at) = self.events.iter().position(|e| e == event) {
                self.events.remove(at);
                return Ok(true);
            }
            match self.socket.read(Some(until))? {
                Some(text) => {
                    if let Ok(message) = Value::parse(&text) {
                        self.note(&message);
                    }
                }
                None => return Ok(false),
            }
        }
    }

    /// The value of a JavaScript expression in the page (a promise is awaited).
    pub fn evaluate(&mut self, expression: &str) -> Result<Value, String> {
        let mut params = Value::obj();
        params.set("expression", Value::str(expression));
        params.set("returnByValue", Value::Bool(true));
        params.set("awaitPromise", Value::Bool(true));
        let mut r = self.send("Runtime.evaluate", params)?;
        if let Some(thrown) = r.get("exceptionDetails") {
            let text = thrown.get("text").and_then(Value::as_str).unwrap_or("");
            let said = thrown.get("exception").and_then(|e| e.get("description")).and_then(Value::as_str).unwrap_or("");
            return Err(format!("{text} {said}").trim().to_string());
        }
        Ok(r.get_mut("result").and_then(|v| v.remove("value")).unwrap_or(Value::Null))
    }

    /// Opens `url`; true once the page has loaded, false when it is still
    /// loading after `timeout` (what it shows by then is used as it is).
    pub fn navigate(&mut self, url: &str, timeout: Duration) -> Result<bool, String> {
        self.events.retain(|e| e != "Page.loadEventFired");
        let mut params = Value::obj();
        params.set("url", Value::str(url));
        let r = self.send("Page.navigate", params)?;
        if let Some(error) = r.get("errorText").and_then(Value::as_str).filter(|e| !e.is_empty()) {
            return Err(format!("cannot open {url}: {error}"));
        }
        self.wait_event("Page.loadEventFired", timeout)
    }

    /// The page's size in CSS pixels, at `scale` device pixels each.
    pub fn set_size(&mut self, width: f64, height: f64, scale: f64) -> Result<(), String> {
        let params = Value::parse(&format!(r#"{{"width": {width:.0}, "height": {height:.0}, "deviceScaleFactor": {scale}, "mobile": false}}"#)).expect("valid JSON");
        self.send("Emulation.setDeviceMetricsOverride", params).map(|_| ())
    }

    /// A picture of the page's top-left `width` x `height`, base64: PNG, or
    /// JPEG at `jpeg_quality`. `fast` trades file size for speed.
    pub fn screenshot(&mut self, width: f64, height: f64, scale: f64, jpeg_quality: Option<u32>, fast: bool) -> Result<String, String> {
        let format = match jpeg_quality {
            Some(q) => format!(r#""format": "jpeg", "quality": {q}"#),
            None => r#""format": "png""#.to_string(),
        };
        let params = Value::parse(&format!(
            r#"{{{format}, "optimizeForSpeed": {fast}, "clip": {{"x": 0, "y": 0, "width": {width}, "height": {height}, "scale": {scale}}}}}"#
        ))
        .expect("valid JSON");
        let mut shot = self.send("Page.captureScreenshot", params)?;
        match shot.remove("data") {
            Some(Value::Str(data)) => Ok(data),
            _ => Err("Chrome returned no picture".into()),
        }
    }
}

impl Drop for Chrome {
    fn drop(&mut self) {
        let _ = self.socket.write_frame(8, &[]);
        let _ = self.child.kill();
        let _ = self.child.wait();
        forget_child(&self.child);
        let _ = std::fs::remove_dir_all(&self.profile);
    }
}

/// `file:///…` for a path on this machine.
pub fn file_url(path: &Path) -> String {
    let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = full.to_string_lossy().replace('\\', "/");
    let text = text.strip_prefix("//?/").unwrap_or(&text);
    let mut url = String::from(if text.starts_with('/') { "file://" } else { "file:///" });
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' | b':' => url.push(b as char),
            _ => url.push_str(&format!("%{b:02X}")),
        }
    }
    url
}

/// The stage's in-page half: sizing, fonts, pictures (assets/stage/stage.js).
const STAGE_JS: &str = include_str!("assets/stage/stage.js");

/// A player page in headless Chrome, sized to the film's frame, its own
/// controls hidden and its clock stopped: `draw` shows any moment.
pub struct Stage {
    pub chrome: Chrome,
    pub width: f64,
    pub height: f64,
    /// The film's length in seconds.
    pub duration: f64,
}

impl Stage {
    /// Opens the player page at `html`.
    pub fn open(html: &Path) -> Result<Stage, String> {
        let mut chrome = Chrome::open()?;
        chrome.send("Emulation.setEmulatedMedia", Value::parse(r#"{"features": [{"name": "prefers-reduced-motion", "value": "reduce"}]}"#).expect("valid JSON"))?;
        chrome.navigate(&file_url(html), Duration::from_secs(15))?;
        chrome.evaluate(&format!("window.__stage = {STAGE_JS}; true"))?;
        let parsed = |v: Value, what: &str| -> Result<Value, String> { v.as_str().and_then(|s| Value::parse(s).ok()).ok_or_else(|| format!("the player page did not report {what}")) };
        let dims = parsed(chrome.evaluate("__stage.size()")?, "its size")?;
        let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        chrome.set_size(num(&dims, "w"), num(&dims, "h"), 1.0)?;
        let info = parsed(chrome.evaluate("__stage.pin()")?, "its frame")?;
        chrome.evaluate("__stage.fonts()")?;
        chrome.evaluate("__stage.pictures()")?;
        Ok(Stage { chrome, width: num(&info, "width"), height: num(&info, "height"), duration: num(&info, "duration") })
    }

    /// Draws the film at `time` seconds.
    pub fn draw(&mut self, time: f64) -> Result<(), String> {
        self.chrome.evaluate(&format!("t = {time:.5}; safeDraw(); true")).map(|_| ())
    }

    /// A picture of the frame as it is drawn now, base64.
    pub fn screenshot(&mut self, scale: f64, jpeg_quality: Option<u32>, fast: bool) -> Result<String, String> {
        self.chrome.screenshot(self.width, self.height, scale, jpeg_quality, fast)
    }
}

/// The film's sound as the player page at `html` embeds it (a data: URI),
/// read from the file: a long film's track is too big for one protocol
/// message, and Chrome then never answers.
pub fn embedded_sound(html: &Path) -> Option<Vec<u8>> {
    let mut page = Vec::new();
    std::fs::File::open(html).ok()?.read_to_end(&mut page).ok()?;
    let key = b"\"audioData\":\"";
    let at = page.windows(key.len()).position(|w| w == key)? + key.len();
    let end = at + page[at..].iter().position(|b| *b == b'"')?;
    let uri = std::str::from_utf8(&page[at..end]).ok()?;
    crate::render::base64_decode(uri.split_once(',')?.1)
}

/// For tests that need Chrome: false (the test passes unrun) on a machine
/// that has none yet — unless SW_REQUIRE_CHROME is set, as on CI, where the
/// pinned Chrome is fetched and a missing one is a failure, not a skip.
#[cfg(test)]
pub(crate) fn chrome_for_tests() -> bool {
    // On CI the pinned Chrome is fetched like on any first run.
    if std::env::var_os("SW_REQUIRE_CHROME").is_some() {
        let program = ensure_chrome().unwrap_or_else(|e| panic!("SW_REQUIRE_CHROME is set and {e}"));
        assert!(program.exists(), "SW_REQUIRE_CHROME is set and there is no Chrome at {}", program.display());
        return true;
    }
    if chrome_path().exists() {
        return true;
    }
    eprintln!("skipped: no Chrome at {}", chrome_path().display());
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_local_path_becomes_a_file_url() {
        let url = file_url(Path::new("/tmp/does not exist/ö.html"));
        assert!(url.starts_with("file:///") && url.ends_with("/does%20not%20exist/%C3%B6.html"), "{url}");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_child_ends_with_the_thread_that_started_it() {
        use std::os::unix::process::ExitStatusExt;
        let start = || {
            let mut command = Command::new("sleep");
            end_with_us(&mut command);
            command.arg("30").spawn().unwrap()
        };
        let mut kept = start();
        let mut left = std::thread::spawn(start).join().unwrap();
        assert_eq!(left.wait().unwrap().signal(), Some(9));
        assert!(kept.try_wait().unwrap().is_none(), "its own thread still lives");
        kept.kill().unwrap();
        kept.wait().unwrap();
    }

    #[test]
    fn frames_are_written_with_their_length_and_a_mask() {
        // A listener stands in for Chrome: the handshake, then one frame of
        // each length class read back byte for byte, and a fragmented
        // message with a ping in the middle read as one.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut peer, _) = listener.accept().unwrap();
            let mut request = [0u8; 1024];
            let n = peer.read(&mut request).unwrap();
            assert!(String::from_utf8_lossy(&request[..n]).contains("Upgrade: websocket"));
            peer.write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\n\r\n").unwrap();
            let mut lengths = Vec::new();
            for _ in 0..3 {
                let mut head = [0u8; 2];
                peer.read_exact(&mut head).unwrap();
                assert_eq!(head[0], 0x81);
                assert!(head[1] & 0x80 != 0, "client frames are masked");
                let len = match head[1] & 0x7f {
                    126 => {
                        let mut b = [0u8; 2];
                        peer.read_exact(&mut b).unwrap();
                        u16::from_be_bytes(b) as usize
                    }
                    127 => {
                        let mut b = [0u8; 8];
                        peer.read_exact(&mut b).unwrap();
                        u64::from_be_bytes(b) as usize
                    }
                    n => n as usize,
                };
                let mut rest = vec![0u8; 4 + len];
                peer.read_exact(&mut rest).unwrap();
                assert!(rest[4..].iter().all(|b| *b == b'x'));
                lengths.push(len);
            }
            peer.write_all(&[0x01, 3, b'o', b'n', b'e']).unwrap();
            peer.write_all(&[0x89, 0]).unwrap();
            peer.write_all(&[0x80, 4, b' ', b't', b'w', b'o']).unwrap();
            let mut pong = [0u8; 6];
            peer.read_exact(&mut pong).unwrap();
            assert_eq!(pong[0], 0x8a);
            lengths
        });
        let mut socket = Socket::open(&format!("ws://127.0.0.1:{port}/devtools")).unwrap();
        for len in [5usize, 300, 70_000] {
            socket.write_frame(1, &vec![b'x'; len]).unwrap();
        }
        assert_eq!(socket.read(None).unwrap().as_deref(), Some("one two"));
        assert_eq!(server.join().unwrap(), vec![5, 300, 70_000]);
    }

    #[test]
    fn the_embedded_sound_is_read_from_the_page_file() {
        let dir = temp_dir("sw-test-").unwrap();
        let page = dir.join("p.html");
        std::fs::write(&page, format!("<script>const D = {{\"audioData\":\"data:audio/wav;base64,{}\"}}</script>", crate::render::base64_encode(b"RIFFdata"))).unwrap();
        assert_eq!(embedded_sound(&page).as_deref(), Some(&b"RIFFdata"[..]));
        std::fs::write(&page, "<script>const D = {}</script>").unwrap();
        assert!(embedded_sound(&page).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_html_scene_that_stands_still_reads_as_the_same_picture() {
        // The render paints the overlays again only when they change. A scene
        // whose animations have run out is the same picture frame after
        // frame, and says so; one in the middle of an animation is not.
        if !chrome_for_tests() {
            return;
        }
        let dir = temp_dir("sw-key-").unwrap();
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/scenes");
        let project = crate::project::load_bundle(&base).unwrap();
        let page = dir.join("scenes.html");
        std::fs::write(&page, crate::render::render_html_in(&project, Some(&base))).unwrap();
        let mut stage = Stage::open(&page).unwrap();
        let mut key = |time: f64| -> String {
            stage.draw(time).unwrap();
            stage.chrome.evaluate("swHtmlKey()").unwrap().as_str().unwrap().to_string()
        };
        // 0.1 s and 0.2 s: the title is still coming in.
        assert_ne!(key(0.1), key(0.2));
        // 2.6 s and 3.2 s: everything in the first scene has arrived.
        let (still, later) = (key(2.6), key(3.2));
        assert!(!still.is_empty());
        assert_eq!(still, later);
        // Another scene is another picture.
        assert_ne!(still, key(8.0));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
