//! A headless Chrome or Chromium, driven over the Chrome DevTools Protocol (CDP).
//!
//! The browser runs with a fresh, throwaway profile, so no cookies or logins are ever sent. CDP is
//! spoken over a plain sync WebSocket to `127.0.0.1`.

use std::io::{BufRead, BufReader, ErrorKind};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tungstenite::protocol::WebSocketConfig;
use tungstenite::{Message, WebSocket};

use crate::Result;

/// How to install a browser, appended to `RUSTY-E060`.
const INSTALL_HINT: &str = "install Google Chrome or Chromium (`brew install --cask google-chrome`, \
`sudo apt install chromium`, or `npx playwright install chromium`), or set RUSTY_CHROME=/path/to/chrome";

/// Finds a Chrome-compatible browser: `RUSTY_CHROME`, then well-known names on `PATH`, then the
/// usual install locations, then a Chromium downloaded by Playwright.
pub fn find() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("RUSTY_CHROME").filter(|v| !v.is_empty()) {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Ok(path);
        }
        return Err(format!(
            "[RUSTY-E060] RUSTY_CHROME={} is not a file. Point it at a Chrome or Chromium binary, or unset it; to get one, {INSTALL_HINT}",
            path.display()
        ));
    }
    let names = [
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
        "chrome",
        "microsoft-edge",
        "msedge",
    ];
    if let Some(path) = names.iter().find_map(|n| on_path(n)) {
        return Ok(path);
    }
    let mut fixed: Vec<PathBuf> = vec![
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".into(),
        "/Applications/Chromium.app/Contents/MacOS/Chromium".into(),
        "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge".into(),
    ];
    for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(base) = std::env::var_os(var) {
            let base = PathBuf::from(base);
            fixed.push(base.join(r"Google\Chrome\Application\chrome.exe"));
            fixed.push(base.join(r"Microsoft\Edge\Application\msedge.exe"));
        }
    }
    if let Some(path) = fixed.into_iter().find(|p| p.is_file()) {
        return Ok(path);
    }
    if let Some(path) = playwright_chromium() {
        return Ok(path);
    }
    Err(format!(
        "[RUSTY-E060] no Chrome or Chromium found for `rusty capture`: {INSTALL_HINT}"
    ))
}

fn on_path(name: &str) -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(&exe))
        .find(|p| p.is_file())
}

/// The newest `chromium-*` build in Playwright's browser cache.
fn playwright_chromium() -> Option<PathBuf> {
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    let cache = match std::env::var_os("PLAYWRIGHT_BROWSERS_PATH").filter(|v| !v.is_empty()) {
        Some(p) => PathBuf::from(p),
        None if cfg!(target_os = "macos") => home()?.join("Library/Caches/ms-playwright"),
        None if cfg!(windows) => {
            PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("ms-playwright")
        }
        None => home()?.join(".cache/ms-playwright"),
    };
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&cache)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("chromium-"))
        })
        .collect();
    dirs.sort();
    dirs.iter().rev().find_map(|dir| {
        [
            "chrome-linux64/chrome",
            "chrome-linux/chrome",
            "chrome-mac-arm64/Chromium.app/Contents/MacOS/Chromium",
            "chrome-mac/Chromium.app/Contents/MacOS/Chromium",
            "chrome-win64/chrome.exe",
            "chrome-win/chrome.exe",
        ]
        .iter()
        .map(|rel| dir.join(rel))
        .find(|p| p.is_file())
    })
}

/// A running headless browser with one attached page.
pub struct Browser {
    child: Child,
    ws: WebSocket<TcpStream>,
    profile: PathBuf,
    next_id: u64,
    session: Option<String>,
}

impl Browser {
    /// Launches `binary` headless with a throwaway profile and opens a blank page.
    pub fn launch(binary: &Path) -> Result<Browser> {
        let profile = std::env::temp_dir().join(format!(
            "rusty-capture-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&profile).map_err(|e| {
            format!(
                "[RUSTY-E061] cannot create a browser profile in {}: {e}",
                profile.display()
            )
        })?;
        let mut cmd = Command::new(binary);
        cmd.arg("--headless=new")
            .arg("--remote-debugging-port=0")
            .arg(format!("--user-data-dir={}", profile.display()))
            .args([
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-gpu",
                "--disable-extensions",
                "--disable-sync",
                "--disable-background-networking",
                "--disable-component-update",
                "--hide-scrollbars",
                "--mute-audio",
                "about:blank",
            ]);
        if running_as_root() {
            // Chrome refuses to start as root with its sandbox on (containers, CI).
            cmd.arg("--no-sandbox");
        }
        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                let _ = std::fs::remove_dir_all(&profile);
                format!("[RUSTY-E061] cannot start {}: {e}", binary.display())
            })?;

        // Chrome prints `DevTools listening on ws://...` on stderr. Keep draining stderr afterwards
        // so the pipe never fills up and blocks the browser.
        let stderr = child.stderr.take().expect("piped stderr");
        let (tx, rx) = mpsc::channel::<std::result::Result<String, String>>();
        std::thread::spawn(move || {
            let mut tail: Vec<String> = Vec::new();
            let mut sent = false;
            for line in BufReader::new(stderr)
                .lines()
                .map_while(std::result::Result::ok)
            {
                if sent {
                    continue;
                }
                if let Some(url) = line.split("DevTools listening on ").nth(1) {
                    let _ = tx.send(Ok(url.trim().to_string()));
                    sent = true;
                } else {
                    tail.push(line);
                    if tail.len() > 8 {
                        tail.remove(0);
                    }
                }
            }
            if !sent {
                let _ = tx.send(Err(tail.join("\n")));
            }
        });
        let fail = |child: &mut Child, msg: String| {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_dir_all(&profile);
            msg
        };
        let ws_url = match rx.recv_timeout(Duration::from_secs(30)) {
            Ok(Ok(url)) => url,
            Ok(Err(tail)) => {
                return Err(fail(
                    &mut child,
                    format!(
                        "[RUSTY-E061] {} exited before opening DevTools. Its last output:\n{tail}",
                        binary.display()
                    ),
                ))
            }
            Err(_) => {
                return Err(fail(
                    &mut child,
                    format!(
                        "[RUSTY-E061] {} did not open DevTools within 30 s",
                        binary.display()
                    ),
                ))
            }
        };
        let ws = match connect(&ws_url) {
            Ok(ws) => ws,
            Err(e) => return Err(fail(&mut child, e)),
        };
        let mut browser = Browser {
            child,
            ws,
            profile,
            next_id: 0,
            session: None,
        };
        let target = browser.call("Target.createTarget", json!({ "url": "about:blank" }))?;
        let target_id = target["targetId"].as_str().unwrap_or_default().to_string();
        let attached = browser.call(
            "Target.attachToTarget",
            json!({ "targetId": target_id, "flatten": true }),
        )?;
        browser.session = attached["sessionId"].as_str().map(str::to_string);
        if browser.session.is_none() {
            return Err("[RUSTY-E061] the browser did not attach to the new page".into());
        }
        Ok(browser)
    }

    /// Sends one CDP command to the page (or to the browser before a page is attached) and
    /// waits for its result. Events that arrive meanwhile are ignored.
    pub fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.next_id += 1;
        let id = self.next_id;
        let mut msg = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = &self.session {
            msg["sessionId"] = json!(session);
        }
        self.ws
            .send(Message::text(msg.to_string()))
            .map_err(|e| format!("[RUSTY-E061] lost the connection to the browser: {e}"))?;
        let deadline = Instant::now() + Duration::from_secs(90);
        loop {
            if Instant::now() > deadline {
                return Err(format!(
                    "[RUSTY-E061] the browser did not answer `{method}` within 90 s"
                ));
            }
            let frame = match self.ws.read() {
                Ok(frame) => frame,
                Err(tungstenite::Error::Io(e))
                    if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    continue
                }
                Err(e) => {
                    return Err(format!(
                        "[RUSTY-E061] lost the connection to the browser: {e}"
                    ))
                }
            };
            let Message::Text(text) = frame else { continue };
            let Ok(reply) = serde_json::from_str::<Value>(text.as_str()) else {
                continue;
            };
            if reply["id"].as_u64() != Some(id) {
                continue;
            }
            if let Some(err) = reply.get("error") {
                return Err(format!(
                    "[RUSTY-E061] browser command `{method}` failed: {}",
                    err["message"].as_str().unwrap_or("unknown error")
                ));
            }
            return Ok(reply["result"].clone());
        }
    }

    /// Evaluates a JavaScript expression in the page (awaiting promises) and returns its value.
    pub fn eval(&mut self, expression: &str) -> Result<Value> {
        let result = self.call(
            "Runtime.evaluate",
            json!({ "expression": expression, "returnByValue": true, "awaitPromise": true }),
        )?;
        if let Some(ex) = result.get("exceptionDetails") {
            let text = ex["exception"]["description"]
                .as_str()
                .or_else(|| ex["text"].as_str())
                .unwrap_or("unknown exception");
            return Err(format!("[RUSTY-E061] page script failed: {text}"));
        }
        Ok(result["result"]["value"].clone())
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.ws.close(None);
        let _ = self.child.kill();
        let _ = self.child.wait();
        for _ in 0..5 {
            if std::fs::remove_dir_all(&self.profile).is_ok() || !self.profile.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

fn connect(ws_url: &str) -> Result<WebSocket<TcpStream>> {
    let addr = ws_url
        .strip_prefix("ws://")
        .and_then(|rest| rest.split('/').next())
        .ok_or_else(|| format!("[RUSTY-E061] unexpected DevTools address {ws_url}"))?;
    let stream = TcpStream::connect(addr)
        .map_err(|e| format!("[RUSTY-E061] cannot connect to DevTools at {addr}: {e}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .map_err(|e| e.to_string())?;
    // Full-page screenshots arrive as one large base64 message.
    let config = WebSocketConfig::default()
        .max_message_size(Some(512 << 20))
        .max_frame_size(Some(512 << 20));
    let (ws, _) = tungstenite::client::client_with_config(ws_url, stream, Some(config))
        .map_err(|e| format!("[RUSTY-E061] DevTools handshake failed: {e}"))?;
    // Short reads from here on, so `Browser::call` can enforce its own deadline.
    ws.get_ref()
        .set_read_timeout(Some(Duration::from_secs(1)))
        .map_err(|e| e.to_string())?;
    Ok(ws)
}

fn running_as_root() -> bool {
    std::fs::read_to_string("/proc/self/status").is_ok_and(|s| {
        s.lines()
            .find(|l| l.starts_with("Uid:"))
            .and_then(|l| l.split_whitespace().nth(1))
            == Some("0")
    })
}
