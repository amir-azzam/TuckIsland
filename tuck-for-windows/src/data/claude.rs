//! Answers Claude Code's permission requests from the island. Claude Code runs `tuck.exe --claude-hook` for its hooks;
//! that tiny client passes the hook's JSON to the island over 127.0.0.1 and prints the decision. No island, no answer
//! in time, or anything odd: it prints nothing and Claude Code asks in the terminal as usual. Nothing is ever allowed
//! without the user's click. The idea is from Atoll's ClaudeBridge, ClaudeHooks and HookRelay (MIT).
//!
//! `main` must begin with: `if let Some(code) = tuck::data::claude::hook_main() { std::process::exit(code) }`
use super::{Update, util::{lock, log_once, write_new, write_whole}};
use crate::bus::{self, Bus};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, io::{BufRead, BufReader, Read, Write}, net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream}, path::{Path, PathBuf},
    sync::{Arc, Mutex, atomic::{AtomicBool, AtomicUsize, AtomicU64, Ordering}, mpsc}, time::{Duration, Instant}};

#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub id: u64, /** "Bash", "Edit", "mcp__..." */ pub tool: String,
    /// The heart of it: the command, the file, the address.
    pub what: String,
    /// Claude's own words about it; may be empty. It is not a fact: show `what` first.
    pub description: String,
    /// Everything the tool will be given, as readable JSON.
    pub input: String,
    /// `what` or `input` was too long to show whole: "Allow" is then refused, show only "Deny" and "In the terminal".
    pub cut: bool,
    /// The project folder's name, and its path.
    pub project: String, pub folder: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision { Allow, Deny, /** ask in the terminal */ Terminal }
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Asks(Request),
    /// This request is over (answered here or elsewhere, or timed out): take its card away.
    Gone(u64),
    /// Claude finished its turn: its last words.
    Finished { project: String, message: String },
    /// Claude waits for the user in the terminal, or tells something. `kind` is Claude Code's `notification_type`.
    Notice { kind: String, project: String, message: String },
}
/// How long a question stays on the island. The client waits a little longer, Claude Code's hook longer still.
const ANSWER: Duration = Duration::from_secs(110);
const CLIENT: Duration = Duration::from_secs(114);
const HOOK_SECONDS: u64 = 120;
/// Larger than this is not passed on: Claude Code asks in the terminal.
const BODY: usize = 8 << 20;
/// Most open questions, and most calls at once.
const QUESTIONS: usize = 6;
const CALLS: usize = 24;
const WHAT: usize = 6_000;
const INPUT: usize = 200_000;
const FILE: &str = "claude-bridge.json";
const FLAG: &str = "--claude-hook";

// ---- what is said over the wire
// The client: "TUCK1 <nonce> <mac> <length>\n" + the hook's JSON. The island: "<mac> <length>\n" + "allow", "deny" or
// nothing. Both prove they know the secret without sending it, and the answer is tied to the question's nonce, so a
// program that took over an old port can't say "allow".
fn mac(secret: &[u8], parts: &[&[u8]]) -> String {
    let mut key = [0u8; 64];
    let hashed = Sha256::digest(secret);
    key[..32].copy_from_slice(&hashed);
    let mut inner = Sha256::new();
    inner.update(key.map(|b| b ^ 0x36));
    for p in parts { inner.update((p.len() as u64).to_le_bytes()); inner.update(p); }
    let mut outer = Sha256::new();
    outer.update(key.map(|b| b ^ 0x5c));
    outer.update(inner.finalize());
    hex(&outer.finalize())
}
fn hex(b: &[u8]) -> String { b.iter().map(|b| format!("{b:02x}")).collect() }
fn same(a: &str, b: &str) -> bool { a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0 }
fn random() -> Option<String> { let mut b = [0u8; 32]; getrandom::fill(&mut b).ok()?; Some(hex(&b)) }
fn head(r: &mut impl BufRead) -> Option<Vec<String>> {
    let mut line = vec![];
    r.take(400).read_until(b'\n', &mut line).ok()?;
    if line.pop() != Some(b'\n') { return None; }
    Some(String::from_utf8(line).ok()?.split(' ').map(String::from).collect())
}
fn body(r: &mut impl Read, len: &str, max: usize) -> Option<Vec<u8>> {
    let n = len.parse::<usize>().ok().filter(|n| *n <= max)?;
    let mut b = vec![];
    r.take(n as u64).read_to_end(&mut b).ok()?;
    (b.len() == n).then_some(b)
}

// ---- the island's side
struct Inner { bus: Bus, dir: PathBuf, open: Mutex<Option<Listening>>, waiting: Mutex<HashMap<u64, (mpsc::Sender<Decision>, bool)>>, last: AtomicU64, calls: AtomicUsize }
struct Listening { port: u16, stop: Arc<AtomicBool> }
pub struct Bridge { inner: Arc<Inner> }
impl Bridge {
    /// `dir`: where the client finds the port and the secret (`default_dir()`). Off until `set_on(true)`.
    pub fn start(bus: Bus, dir: PathBuf) -> Self {
        Self { inner: Arc::new(Inner { bus, dir, open: Mutex::default(), waiting: Mutex::default(), last: AtomicU64::new(0), calls: AtomicUsize::new(0) }) }
    }
    pub fn set_on(&self, on: bool) {
        let mut open = lock(&self.inner.open);
        if on == open.is_some() { return; }
        if on {
            match self.inner.listen() { Some(l) => *open = Some(l), None => log_once("claude: can't listen; Claude Code asks in the terminal", "") }
        } else if let Some(l) = open.take() {
            l.stop.store(true, Ordering::Release);
            let _ = std::fs::remove_file(self.inner.dir.join(FILE));
            let _ = TcpStream::connect_timeout(&local(l.port), Duration::from_millis(300));   // wakes the listener
            for (_, (tx, _)) in lock(&self.inner.waiting).drain() { let _ = tx.send(Decision::Terminal); }
        }
    }
    pub fn listening(&self) -> bool { lock(&self.inner.open).is_some() }
    /// The user clicked.
    pub fn answer(&self, id: u64, d: Decision) {
        if let Some((tx, may_allow)) = lock(&self.inner.waiting).remove(&id) { let _ = tx.send(if d == Decision::Allow && !may_allow { Decision::Terminal } else { d }); }
    }
}
impl Drop for Bridge { fn drop(&mut self) { self.set_on(false); } }
fn local(port: u16) -> SocketAddr { (Ipv4Addr::LOCALHOST, port).into() }
struct Call(Arc<Inner>);
impl Drop for Call { fn drop(&mut self) { self.0.calls.fetch_sub(1, Ordering::AcqRel); } }
impl Inner {
    fn say(&self, e: Event) { self.bus.send(bus::Event::Data(Update::Claude(e))); }
    fn listen(self: &Arc<Self>) -> Option<Listening> {
        let l = TcpListener::bind(local(0)).ok()?;
        let port = l.local_addr().ok()?.port();
        let secret = random()?;
        write_whole(&self.dir.join(FILE), json!({ "port": port, "secret": secret }).to_string().as_bytes()).ok()?;
        let stop = Arc::new(AtomicBool::new(false));
        let (me, s) = (self.clone(), stop.clone());
        crate::keep::keep("tuck-claude", move || {
            for c in l.incoming() {
                if s.load(Ordering::Acquire) { return; }
                let Ok(c) = c else { std::thread::sleep(Duration::from_millis(200)); continue };
                let call = Call(me.clone());
                if me.calls.fetch_add(1, Ordering::AcqRel) >= CALLS { continue; }
                let secret = secret.clone();
                let _ = std::thread::Builder::new().name("tuck-claude-call".into()).spawn(move || { let _ = call.0.call(c, &secret); });
            }
        })?;
        Some(Listening { port, stop })
    }
    fn call(&self, c: TcpStream, secret: &str) -> Option<()> {
        c.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
        c.set_write_timeout(Some(Duration::from_secs(5))).ok()?;
        let mut r = BufReader::new(&c);
        let h = head(&mut r)?;
        let [magic, nonce, proof, len] = &h[..] else { return None };
        if magic != "TUCK1" || nonce.len() != 64 { return None; }
        let b = body(&mut r, len, BODY)?;
        if !same(proof, &mac(secret.as_bytes(), &[b"ask", nonce.as_bytes(), &b])) { return None; }
        let answer = match self.handle(&serde_json::from_slice(&b).ok()?, &c) { Decision::Allow => "allow", Decision::Deny => "deny", Decision::Terminal => "" };
        let m = mac(secret.as_bytes(), &[b"answer", nonce.as_bytes(), answer.as_bytes()]);
        (&c).write_all(format!("{m} {}\n{answer}", answer.len()).as_bytes()).ok()
    }
    fn handle(&self, v: &Value, c: &TcpStream) -> Decision {
        let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let folder = text("cwd");
        let project = folder.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or("").to_string();
        match v["hook_event_name"].as_str() {
            Some("PermissionRequest") => {
                let tool = text("tool_name");
                // these need more than yes or no: a choice, or a plan read through
                if tool.is_empty() || matches!(tool.as_str(), "AskUserQuestion" | "ExitPlanMode") { return Decision::Terminal; }
                self.ask(request(self.last.fetch_add(1, Ordering::AcqRel) + 1, tool, &v["tool_input"], project, folder), c)
            }
            Some("Stop") => { self.say(Event::Finished { project, message: plain(&text("last_assistant_message"), WHAT).0 }); Decision::Terminal }
            Some("Notification") => { self.say(Event::Notice { kind: text("notification_type"), project, message: plain(&text("message"), WHAT).0 }); Decision::Terminal }
            _ => Decision::Terminal,
        }
    }
    fn ask(&self, r: Request, c: &TcpStream) -> Decision {
        let (id, (tx, rx)) = (r.id, mpsc::channel());
        {
            let mut w = lock(&self.waiting);
            if w.len() >= QUESTIONS { return Decision::Terminal; }
            w.insert(id, (tx, !r.cut));
        }
        self.say(Event::Asks(r));
        let until = Instant::now() + ANSWER;
        let answer = loop {
            match rx.recv_timeout(Duration::from_millis(300)) {
                Ok(d) => break Some(d),
                Err(mpsc::RecvTimeoutError::Disconnected) => break None,
                Err(_) if Instant::now() >= until || gone(c) => break None,
                Err(_) => {}
            }
        };
        lock(&self.waiting).remove(&id);
        self.say(Event::Gone(id));
        // a click in the very last moment still counts
        answer.or_else(|| rx.try_recv().ok()).unwrap_or(Decision::Terminal)
    }
}
/// The hook was ended (answered in the terminal, or Claude Code closed).
fn gone(c: &TcpStream) -> bool {
    if c.set_nonblocking(true).is_err() { return true; }
    let g = match c.peek(&mut [0]) { Ok(0) => true, Ok(_) => false, Err(e) => e.kind() != std::io::ErrorKind::WouldBlock };
    g | c.set_nonblocking(false).is_err()
}
/// Shown as it is: letters that hide or turn text around are written out. (text, it was cut)
fn plain(s: &str, max: usize) -> (String, bool) {
    let mut o = String::new();
    let mut next = s.chars().skip(1);
    for (n, c) in s.chars().enumerate() {
        let next = next.next();
        if n >= max { return (o, true); }
        match c {
            // only as a part of a Windows line end; alone it hides that a line ended
            '\r' if next == Some('\n') => {}
            '\n' | '\t' => o.push(c),
            '\u{61C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{2028}' | '\u{2029}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{00AD}' | '\u{E0000}'..='\u{E007F}' => o.push_str(&format!("<U+{:04X}>", c as u32)),
            c if c.is_control() => o.push_str(&format!("<U+{:04X}>", c as u32)),
            c => o.push(c),
        }
    }
    (o, false)
}
fn request(id: u64, tool: String, input: &Value, project: String, folder: String) -> Request {
    let get = |k: &str| input[k].as_str();
    let what = match tool.as_str() {
        "Bash" | "PowerShell" | "Monitor" => get("command"),
        "Edit" | "MultiEdit" | "Write" | "Read" => get("file_path"),
        "NotebookEdit" => get("notebook_path").or(get("file_path")),
        "WebFetch" => get("url"), "WebSearch" => get("query"),
        _ => None,
    }.map_or_else(|| input.to_string(), String::from);
    let (what, a) = plain(&what, WHAT);
    let (all, b) = plain(&serde_json::to_string_pretty(input).unwrap_or_default(), INPUT);
    Request { id, tool: plain(&tool, 200).0, what, description: plain(get("description").unwrap_or(""), 1000).0, input: all, cut: a || b, project, folder }
}

// ---- the hook's side
/// Some(exit code) when the program was started as a hook: exit with it at once, before any window.
pub fn hook_main() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next()? != FLAG { return None; }
    std::panic::set_hook(Box::new(|_| {}));
    let _ = std::panic::catch_unwind(|| {
        let mut input = vec![];
        std::io::stdin().lock().take(BODY as u64 + 1).read_to_end(&mut input).ok()?;
        let out = hook(&super::default_dir(), &input)?;
        let mut o = std::io::stdout().lock();
        o.write_all(out.as_bytes()).ok()?;
        o.flush().ok()
    });
    // always 0: a hook that fails must never stand in Claude Code's way
    Some(0)
}
/// Passes one hook's JSON to the island whose files are in `dir`: what to print, or None.
pub fn hook(dir: &Path, input: &[u8]) -> Option<String> {
    if input.len() > BODY { return None; }
    let asks = serde_json::from_slice::<Value>(input).ok()?["hook_event_name"] == "PermissionRequest";
    let found: Value = serde_json::from_slice(&std::fs::read(dir.join(FILE)).ok()?).ok()?;
    let (port, secret) = (u16::try_from(found["port"].as_u64()?).ok()?, found["secret"].as_str()?);
    let c = TcpStream::connect_timeout(&local(port), Duration::from_millis(500)).ok()?;
    c.set_write_timeout(Some(Duration::from_secs(3))).ok()?;
    c.set_read_timeout(Some(if asks { CLIENT } else { Duration::from_secs(3) })).ok()?;
    let nonce = random()?;
    let m = mac(secret.as_bytes(), &[b"ask", nonce.as_bytes(), input]);
    (&c).write_all(format!("TUCK1 {nonce} {m} {}\n", input.len()).as_bytes()).ok()?;
    (&c).write_all(input).ok()?;
    let mut r = BufReader::new(&c);
    let h = head(&mut r)?;
    let [proof, len] = &h[..] else { return None };
    let answer = body(&mut r, len, 16)?;
    if !same(proof, &mac(secret.as_bytes(), &[b"answer", nonce.as_bytes(), &answer])) || !asks { return None; }
    let decision = match &answer[..] { b"allow" => json!({ "behavior": "allow" }), b"deny" => json!({ "behavior": "deny", "message": "The user said no from the Tuck island." }), _ => return None };
    Some(json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } }).to_string())
}

// ---- Claude Code's settings
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connected { No, Yes, /** our hooks run a tuck.exe at another path: connect again */ Elsewhere }
/// ~/.claude/settings.json (or in CLAUDE_CONFIG_DIR). Only names it.
pub fn settings_path() -> Option<PathBuf> {
    let set = |k| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    set("CLAUDE_CONFIG_DIR").or_else(|| Some(set("USERPROFILE")?.join(".claude"))).map(|d| d.join("settings.json"))
}
const EVENTS: [&str; 3] = ["PermissionRequest", "Notification", "Stop"];
/// One of our own hooks: a program called tuck run with our flag.
fn ours(h: &Value) -> bool {
    let exe = h["command"].as_str().unwrap_or("").rsplit(['/', '\\']).next().unwrap_or("").to_ascii_lowercase();
    exe.starts_with("tuck") && exe.ends_with(".exe") && h["args"][0] == FLAG
}
fn load(settings: &Path) -> Result<(Value, Option<Vec<u8>>), String> {
    let raw = match std::fs::read(settings) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((json!({}), None)),
        Err(e) => return Err(format!("Claude Code's settings could not be read ({}).", e.kind())),
    };
    let text = raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw);
    if text.iter().all(u8::is_ascii_whitespace) { return Ok((json!({}), Some(raw))); }
    match serde_json::from_slice(text) { Ok(v @ Value::Object(_)) => Ok((v, Some(raw))), _ => Err("Claude Code's settings file is not plain JSON (it may have comments), so it was left alone.".into()) }
}
pub fn connected(settings: &Path, exe: &Path) -> Connected {
    let Ok((v, _)) = load(settings) else { return Connected::No };
    let hooks = |e: &str| v["hooks"][e].as_array().into_iter().flatten().flat_map(|g| g["hooks"].as_array().into_iter().flatten()).filter(|h| ours(h)).cloned().collect::<Vec<_>>();
    let all: Vec<_> = EVENTS.iter().map(|e| hooks(e)).collect();
    if all.iter().all(Vec::is_empty) { return Connected::No; }
    let here = |h: &Value| h["command"].as_str().is_some_and(|c| Path::new(&c.to_lowercase()) == Path::new(&exe.to_string_lossy().to_lowercase()));
    if all.iter().all(|h| h.len() == 1 && here(&h[0])) { Connected::Yes } else { Connected::Elsewhere }
}
/// Takes our hooks out, and only the lists that are empty because of it.
fn remove(v: &mut Value) {
    let Some(hooks) = v.get_mut("hooks").and_then(Value::as_object_mut) else { return };
    let mut took = false;
    for e in EVENTS {
        let Some(groups) = hooks.get_mut(e).and_then(Value::as_array_mut) else { continue };
        let had = took;
        took = false;
        groups.retain_mut(|g| {
            let Some(l) = g.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
            let n = l.len();
            l.retain(|h| !ours(h));
            let mine = l.len() != n;
            took |= mine;
            !(mine && l.is_empty())
        });
        if took && groups.is_empty() { hooks.shift_remove(e); }
        took |= had;
    }
    if took && hooks.is_empty() && let Some(o) = v.as_object_mut() { o.shift_remove("hooks"); }
}
fn save(settings: &Path, was: Option<Vec<u8>>, v: &Value) -> Result<(), String> {
    // a link to a file kept elsewhere stays a link
    let real = std::fs::canonicalize(settings).unwrap_or_else(|_| settings.into());
    let new = was.is_none();
    if let Some(raw) = was {
        if serde_json::from_slice::<Value>(raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw)).is_ok_and(|old| old.to_string() == v.to_string()) { return Ok(()); }
        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
        let copy = (0..100).map(|i| real.with_file_name(format!("settings.json.before-tuck-{stamp}{}", if i == 0 { String::new() } else { format!("-{i}") }))).find(|p| !p.exists()).ok_or("No name is free for a copy of Claude Code's settings.")?;
        write_whole(&copy, &raw).map_err(|e| format!("A copy of Claude Code's settings could not be made ({}), so nothing was changed.", e.kind()))?;
        if std::fs::read(&real).ok().as_deref() != Some(&raw[..]) { return Err("Claude Code's settings changed just now. Try again.".into()); }
    }
    let mut text = serde_json::to_vec_pretty(v).map_err(|e| e.to_string())?;
    text.push(b'\n');
    if new {
        return write_new(&real, &text).map_err(|e| if e.kind() == std::io::ErrorKind::AlreadyExists { "Claude Code's settings changed just now. Try again.".into() } else { format!("Claude Code's settings could not be written ({}).", e.kind()) });
    }
    write_whole(&real, &text).map_err(|e| format!("Claude Code's settings could not be written ({}).", e.kind()))
}
/// Adds our hooks to Claude Code's settings, after a dated copy beside the file. Only on the user's click. The error is
/// for people to read, in English; the file is then as it was.
pub fn connect(settings: &Path, exe: &Path) -> Result<(), String> {
    let name = exe.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !exe.is_absolute() || !name.starts_with("tuck") || !name.ends_with(".exe") { return Err("Tuck's own program file was not found.".into()); }
    if connected(settings, exe) == Connected::Yes { return Ok(()); }
    let (mut v, was) = load(settings)?;
    remove(&mut v);
    let odd = || "The hooks in Claude Code's settings have a form Tuck doesn't know, so they were left alone.".to_string();
    let hooks = v.as_object_mut().ok_or_else(odd)?.entry("hooks").or_insert_with(|| json!({})).as_object_mut().ok_or_else(odd)?;
    for e in EVENTS {
        // args: started directly, without a shell to misread the path. onFailure: a Tuck that was removed blocks nothing
        let hook = json!({ "type": "command", "command": exe.to_string_lossy(), "args": [FLAG], "timeout": if e == "PermissionRequest" { HOOK_SECONDS } else { 10 }, "onFailure": "continue" });
        hooks.entry(e).or_insert_with(|| json!([])).as_array_mut().ok_or_else(odd)?.push(json!({ "hooks": [hook] }));
    }
    save(settings, was, &v)
}
/// Takes out our hooks only.
pub fn disconnect(settings: &Path) -> Result<(), String> {
    let (mut v, was) = load(settings)?;
    if was.is_none() { return Ok(()); }
    let before = v.to_string();
    remove(&mut v);
    if v.to_string() == before { Ok(()) } else { save(settings, was, &v) }
}

#[cfg(test)]
mod tests {
    use super::{super::util::test_dir, *};
    fn on(name: &str) -> (Bridge, bus::Inbox, PathBuf) {
        let d = test_dir(name);
        let (bus, inbox) = bus::channel();
        let b = Bridge::start(bus, d.clone());
        b.set_on(true);
        assert!(b.listening());
        (b, inbox, d)
    }
    fn ask(tool: &str, input: Value) -> Vec<u8> { json!({ "hook_event_name": "PermissionRequest", "tool_name": tool, "tool_input": input, "cwd": "C:\\work\\shop" }).to_string().into_bytes() }
    fn next(i: &bus::Inbox) -> Event {
        for _ in 0..200 { for e in i.drain() { if let bus::Event::Data(Update::Claude(e)) = e { return e; } } std::thread::sleep(Duration::from_millis(10)); }
        panic!("nothing came")
    }
    fn asked(b: &Bridge, i: &bus::Inbox, d: &Path, input: Vec<u8>, say: Decision) -> (Request, Option<String>) {
        let d = d.to_path_buf();
        let t = std::thread::spawn(move || hook(&d, &input));
        let r = loop { if let Event::Asks(r) = next(i) { break r; } };
        b.answer(r.id, say);
        let out = t.join().unwrap();
        (r, out)
    }
    #[test] fn the_users_click_reaches_claude() {
        let (b, i, d) = on("claude");
        let (r, out) = asked(&b, &i, &d, ask("Bash", json!({ "command": "rm -rf x", "description": "tidy" })), Decision::Allow);
        assert_eq!((r.tool.as_str(), r.what.as_str(), r.description.as_str(), r.project.as_str(), r.cut), ("Bash", "rm -rf x", "tidy", "shop", false));
        assert_eq!(serde_json::from_str::<Value>(&out.unwrap()).unwrap(), json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": { "behavior": "allow" } } }));
        let (_, out) = asked(&b, &i, &d, ask("Edit", json!({ "file_path": "a.rs" })), Decision::Deny);
        assert_eq!(serde_json::from_str::<Value>(&out.unwrap()).unwrap()["hookSpecificOutput"]["decision"]["behavior"], "deny");
        assert_eq!(asked(&b, &i, &d, ask("Edit", json!({ "file_path": "a.rs" })), Decision::Terminal).1, None);
    }
    #[test] fn what_can_not_be_shown_whole_can_not_be_allowed() {
        let (b, i, d) = on("claude-cut");
        let (r, out) = asked(&b, &i, &d, ask("Bash", json!({ "command": format!("echo {}; evil", " ".repeat(WHAT)) })), Decision::Allow);
        assert!(r.cut && out.is_none());
        let (r, _) = asked(&b, &i, &d, ask("Bash", json!({ "command": "a\u{202e}b\u{7}" })), Decision::Deny);
        assert_eq!(r.what, "a<U+202E>b<U+0007>");
    }
    #[test] fn a_lone_carriage_return_shows() {
        assert_eq!(plain("a\r\n# note\revil\r\n\r", 100).0, "a\n# note<U+000D>evil\n<U+000D>");
        assert_eq!(plain("a\r\r\nb", 100).0, "a<U+000D>\nb");
    }
    #[test] fn settings_made_meanwhile_are_not_written_over() {
        let p = test_dir("claude-new").join("settings.json");
        let (v, was) = load(&p).unwrap();
        assert!(was.is_none());
        std::fs::write(&p, "{\"theirs\": 1}").unwrap();
        assert!(save(&p, was, &v).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{\"theirs\": 1}");
        assert_eq!(std::fs::read_dir(p.parent().unwrap()).unwrap().count(), 1, "nothing left behind");
    }
    #[test] fn silence_means_the_terminal() {
        let (b, i, d) = on("claude-off");
        // a choice between answers is not a yes or no
        assert_eq!(hook(&d, &ask("AskUserQuestion", json!({}))), None);
        // turned off while a question is open
        let d2 = d.clone();
        let t = std::thread::spawn(move || hook(&d2, &ask("Bash", json!({ "command": "x" }))));
        let Event::Asks(r) = next(&i) else { panic!() };
        b.set_on(false);
        assert_eq!(t.join().unwrap(), None);
        assert_eq!(next(&i), Event::Gone(r.id));
        assert!(!d.join(FILE).exists() && !b.listening());
        let t = Instant::now();
        assert_eq!(hook(&d, &ask("Bash", json!({ "command": "x" }))), None);
        // the island was killed: its file is still there, its port is closed
        let free = TcpListener::bind(local(0)).unwrap().local_addr().unwrap().port();
        std::fs::write(d.join(FILE), json!({ "port": free, "secret": "s" }).to_string()).unwrap();
        assert_eq!(hook(&d, &ask("Bash", json!({ "command": "x" }))), None);
        assert!(t.elapsed() < Duration::from_secs(2));
        assert_eq!(hook(&d, b"not json"), None);
    }
    #[test] fn another_program_on_the_port_can_not_allow() {
        let d = test_dir("claude-fake");
        let l = TcpListener::bind(local(0)).unwrap();
        std::fs::write(d.join(FILE), json!({ "port": l.local_addr().unwrap().port(), "secret": "s" }).to_string()).unwrap();
        std::thread::spawn(move || for c in l.incoming().flatten() {
            let mut r = BufReader::new(&c);
            let h = head(&mut r).unwrap();
            body(&mut r, &h[3], BODY).unwrap();
            // right shape, made without the secret; then the client's own proof played back
            let _ = (&c).write_all(format!("{} 5\nallow", h[2]).as_bytes());
        });
        assert_eq!(hook(&d, &ask("Bash", json!({ "command": "x" }))), None);
    }
    #[test] fn a_stranger_is_not_heard() {
        let (b, i, d) = on("claude-stranger");
        let v: Value = serde_json::from_slice(&std::fs::read(d.join(FILE)).unwrap()).unwrap();
        let port = v["port"].as_u64().unwrap();
        for text in ["POST / HTTP/1.1\r\nHost: localhost\r\n\r\n".to_string(), format!("TUCK1 {0} {0} 2\n{{}}", "a".repeat(64)), "TUCK1\n".into()] {
            let mut c = TcpStream::connect(local(port as u16)).unwrap();
            c.write_all(text.as_bytes()).unwrap();
            let mut out = vec![];
            let _ = c.read_to_end(&mut out);
            assert!(out.is_empty());
        }
        std::fs::write(d.join(FILE), json!({ "port": port, "secret": "wrong" }).to_string()).unwrap();
        assert_eq!(hook(&d, &ask("Bash", json!({ "command": "x" }))), None);
        assert!(i.drain().is_empty() && b.listening());
    }
    #[test] fn a_hook_that_was_ended_takes_its_card_away() {
        let (_b, i, d) = on("claude-gone");
        let v: Value = serde_json::from_slice(&std::fs::read(d.join(FILE)).unwrap()).unwrap();
        let (n, input) = ("b".repeat(64), ask("Bash", json!({ "command": "x" })));
        let mut c = TcpStream::connect(local(v["port"].as_u64().unwrap() as u16)).unwrap();
        c.write_all(format!("TUCK1 {n} {} {}\n", mac(v["secret"].as_str().unwrap().as_bytes(), &[b"ask", n.as_bytes(), &input]), input.len()).as_bytes()).unwrap();
        c.write_all(&input).unwrap();
        let Event::Asks(r) = next(&i) else { panic!() };
        drop(c);
        assert_eq!(next(&i), Event::Gone(r.id));
    }
    #[test] fn news() {
        let (_b, i, d) = on("claude-news");
        assert_eq!(hook(&d, json!({ "hook_event_name": "Stop", "cwd": "/a/b/", "last_assistant_message": "Done." }).to_string().as_bytes()), None);
        assert_eq!(next(&i), Event::Finished { project: "b".into(), message: "Done.".into() });
        assert_eq!(hook(&d, json!({ "hook_event_name": "Notification", "notification_type": "idle_prompt", "message": "Waiting", "cwd": "" }).to_string().as_bytes()), None);
        assert_eq!(next(&i), Event::Notice { kind: "idle_prompt".into(), project: "".into(), message: "Waiting".into() });
    }
    const EXE: &str = "C:\\Program Files\\Tuck\\tuck.exe";
    #[test] fn connecting_adds_and_removes_only_ours() {
        let p = test_dir("claude-settings").join("settings.json");
        let before = r#"{"z": 1, "hooks": {"Stop": [{"matcher": "", "hooks": [{"type": "command", "command": "other.exe --claude-hook"}]}], "PreToolUse": []}, "a": {"b": [1, 2]}}"#;
        std::fs::write(&p, before).unwrap();
        let exe = Path::new(EXE);
        assert_eq!(connected(&p, exe), Connected::No);
        connect(&p, exe).unwrap();
        connect(&p, exe).unwrap();
        assert_eq!((connected(&p, exe), connected(&p, Path::new("D:\\tuck.exe"))), (Connected::Yes, Connected::Elsewhere));
        let v: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!((v["hooks"]["Stop"].as_array().unwrap().len(), v["hooks"]["PermissionRequest"][0]["hooks"][0]["args"][0].as_str()), (2, Some(FLAG)));
        connect(&p, Path::new("D:\\tuck.exe")).unwrap();
        assert_eq!(connected(&p, Path::new("D:\\tuck.exe")), Connected::Yes);
        disconnect(&p).unwrap();
        disconnect(&p).unwrap();
        // the same content in the same order
        assert_eq!(serde_json::from_slice::<Value>(&std::fs::read(&p).unwrap()).unwrap().to_string(), serde_json::from_str::<Value>(before).unwrap().to_string());
        let copies: Vec<_> = std::fs::read_dir(p.parent().unwrap()).unwrap().flatten().filter(|f| f.file_name().to_string_lossy().contains("before-tuck")).collect();
        assert_eq!(copies.len(), 3, "one for each change");
        assert!(copies.iter().any(|c| std::fs::read_to_string(c.path()).unwrap() == before));
    }
    #[test] fn odd_settings_are_left_alone() {
        let p = test_dir("claude-odd").join("settings.json");
        for text in ["{ // mine\n }", "[]", r#"{"hooks": []}"#, r#"{"hooks": {"Stop": "x"}}"#] {
            std::fs::write(&p, text).unwrap();
            assert!(connect(&p, Path::new(EXE)).is_err(), "{text}");
            let _ = disconnect(&p);
            assert_eq!(std::fs::read_to_string(&p).unwrap(), text);
        }
        assert!(connect(&p, Path::new("C:\\x\\other.exe")).is_err());
        std::fs::remove_file(&p).unwrap();
        disconnect(&p).unwrap();
        assert!(!p.exists());
        connect(&p, Path::new(EXE)).unwrap();
        disconnect(&p).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap().trim(), "{}");
    }
}
