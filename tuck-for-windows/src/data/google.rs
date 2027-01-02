//! Google Calendar by signing in: the browser opens, the user picks an account, Google sends a code back to this PC.
//! Google's way for desktop programs (loopback address, PKCE). Tuck asks to read calendars, nothing else. The key it
//! gets is kept encrypted by Windows for this user; keys, codes and addresses stay out of every error and log.
use super::{calendar::{Event, Problem}, ics, util::{lock, log_once, percent, web, write_whole}};
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, NaiveTime};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{io::{Read, Write}, net::{TcpListener, TcpStream}, path::{Path, PathBuf}, sync::{Mutex, atomic::{AtomicU64, Ordering}}, time::{Duration, Instant}};
use windows::{Win32::{Foundation::{HLOCAL, LocalFree}, Security::Cryptography::*, UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL}}, core::HSTRING};

/// What a `CalendarLink::url` starts with when it is an account; the rest is its address.
pub const MARK: &str = "google:";
const SCOPE: &str = "https://www.googleapis.com/auth/calendar.readonly";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const API: &str = "https://www.googleapis.com/calendar/v3";
const PATIENCE: Duration = Duration::from_secs(5 * 60);

#[derive(Clone, Debug, Default, PartialEq)]
pub enum SignIn { #[default] Off, /** the browser is open */ Waiting, /** words for the user, in English */ Failed(&'static str), /** the account's address */ Done(String) }

/// Tuck's own name at Google. For a desktop program the second part is no secret (Google's words); PKCE does its work.
#[derive(Clone)]
struct Client { id: String, secret: String }

pub struct Google { client: Option<Client>, file: PathBuf, /** one at a time: a newer sign-in or a cancel ends the older */ turn: AtomicU64, keys: Mutex<()> }
impl Google {
    pub fn new(dir: &Path) -> Self {
        let built_in = option_env!("TUCK_GOOGLE_ID").zip(option_env!("TUCK_GOOGLE_SECRET")).filter(|c| !c.0.is_empty()).map(|(id, s)| Client { id: id.into(), secret: s.into() });
        // the file as Google's console hands it out
        let client = built_in.or_else(|| client(&std::fs::read_to_string(dir.join("google-client.json")).ok()?));
        Self { client, file: dir.join("google.bin"), turn: AtomicU64::new(0), keys: Mutex::new(()) }
    }
    /// False: this Tuck was built without a name at Google, so there is no signing in.
    pub fn ready(&self) -> bool { self.client.is_some() }
    pub fn cancel(&self) { self.turn.fetch_add(1, Ordering::AcqRel); }

    /// The whole sign-in, up to five minutes: run it on a thread of its own. None: cancelled.
    pub fn sign_in(&self) -> Option<SignIn> {
        let mine = self.turn.fetch_add(1, Ordering::AcqRel) + 1;
        let on = || self.turn.load(Ordering::Acquire) == mine;
        let done = self.ask(&on);
        on().then(|| match done { Ok(email) => SignIn::Done(email), Err(why) => SignIn::Failed(why) })
    }
    fn ask(&self, on: &dyn Fn() -> bool) -> Result<String, &'static str> {
        const BROKEN: &str = "Signing in did not work. Try again.";
        let c = self.client.as_ref().ok_or(BROKEN)?;
        let door = TcpListener::bind(("127.0.0.1", 0)).map_err(|_| BROKEN)?;
        door.set_nonblocking(true).map_err(|_| BROKEN)?;
        let back = format!("http://127.0.0.1:{}", door.local_addr().map_err(|_| BROKEN)?.port());
        let (state, proof) = (random().ok_or(BROKEN)?, random().ok_or(BROKEN)?);
        let page = address(&c.id, &back, &state, &proof);
        if unsafe { ShellExecuteW(None, None, &HSTRING::from(page), None, None, SW_SHOWNORMAL) }.0 as usize <= 32 { return Err("The browser could not be opened."); }
        let until = Instant::now() + PATIENCE;
        loop {
            if !on() { return Err(BROKEN); }
            if Instant::now() >= until { return Err("Nobody signed in, so Tuck stopped waiting."); }
            let Ok((mut s, _)) = door.accept() else { std::thread::sleep(Duration::from_millis(150)); continue };
            let Some(answer) = request(&mut s).and_then(|r| answer(&r, &state)) else { say(&mut s, "404 Not Found", "Tuck"); continue };
            let done = answer.map_err(|()| "Calendar access was not allowed.").and_then(|code| self.enter(c, &code, &proof, &back, on));
            say(&mut s, "200 OK", if done.is_ok() { "Tuck is connected. You can close this tab." } else { "Tuck could not connect. Go back to Tuck and try again." });
            return done;
        }
    }
    fn enter(&self, c: &Client, code: &str, proof: &str, back: &str, on: &dyn Fn() -> bool) -> Result<String, &'static str> {
        let words = |p| match p { Problem::Offline => "Could not be reached. Check the internet.", _ => "Google did not accept the sign-in." };
        let agent = web(Duration::from_secs(30));
        let t = post(&agent, TOKEN, &[("client_id", &c.id), ("client_secret", &c.secret), ("code", code), ("code_verifier", proof), ("redirect_uri", back), ("grant_type", "authorization_code")]).map_err(words)?;
        let (Some(access), Some(key)) = (t["access_token"].as_str(), t["refresh_token"].as_str()) else { return Err(words(Problem::Refused)) };
        // the user may have unticked the calendar
        if !t["scope"].as_str().unwrap_or("").split(' ').any(|s| s == SCOPE) { return Err("Calendar access was not allowed."); }
        // the main calendar's id is the account's address
        let email = ask(&agent, access, &format!("{API}/calendars/primary?fields=id")).map_err(words)?["id"].as_str().filter(|e| !e.is_empty()).ok_or(words(Problem::Refused))?.to_string();
        if !on() { return Err(words(Problem::Refused)); }
        self.change(|all| { all.retain(|k| k.0 != email); all.push((email.clone(), key.into())); }).map_err(|_| "The sign-in could not be saved.")?;
        Ok(email)
    }

    /// The account's events between two moments, from the calendars it shows.
    pub(super) fn events(&self, agent: &ureq::Agent, email: &str, name: &str, from: NaiveDateTime, to: NaiveDateTime) -> Result<Vec<Event>, Problem> {
        let c = self.client.as_ref().ok_or(Problem::Refused)?;
        let key = self.keys().into_iter().find(|k| k.0 == email).ok_or(Problem::Refused)?.1;
        let t = post(agent, TOKEN, &[("client_id", &c.id), ("client_secret", &c.secret), ("refresh_token", &key), ("grant_type", "refresh_token")])?;
        let access = t["access_token"].as_str().ok_or(Problem::Refused)?;
        let mut out = vec![];
        let utc = |t: NaiveDateTime| percent(&format!("{}Z", t.format("%Y-%m-%dT%H:%M:%S")));
        for cal in pages(agent, access, &format!("{API}/users/me/calendarList?minAccessRole=reader&maxResults=250&fields=nextPageToken,items(id,selected)"))? {
            let Some(id) = cal["id"].as_str().filter(|_| cal["selected"].as_bool() == Some(true)) else { continue };
            let url = format!("{API}/calendars/{}/events?singleEvents=true&maxResults=2500&timeMin={}&timeMax={}&fields=nextPageToken,items(status,summary,location,description,start,end,hangoutLink,conferenceData/entryPoints(entryPointType,uri),attendees(self,responseStatus))",
                percent(id), utc(from), utc(to));
            out.extend(pages(agent, access, &url)?.iter().filter_map(|e| event(e, name)));
        }
        Ok(out)
    }
    /// Forgets the account here, and tells Google that Tuck may not read it any more.
    pub(super) fn forget(&self, agent: &ureq::Agent, email: &str) {
        let Some((_, key)) = self.keys().into_iter().find(|k| k.0 == email) else { return };
        if self.change(|all| all.retain(|k| k.0 != email)).is_err() { log_once("a Google sign-in could not be removed", ""); }
        let _ = post(agent, "https://oauth2.googleapis.com/revoke", &[("token", &key)]);
    }

    fn keys(&self) -> Vec<(String, String)> { let _one = lock(&self.keys); self.load() }
    fn load(&self) -> Vec<(String, String)> { std::fs::read(&self.file).ok().and_then(|b| sealed(&b, false)).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
    fn change(&self, f: impl FnOnce(&mut Vec<(String, String)>)) -> std::io::Result<()> {
        let _one = lock(&self.keys);
        let mut all = self.load();
        f(&mut all);
        if all.is_empty() { return match std::fs::remove_file(&self.file) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e), _ => Ok(()) }; }
        write_whole(&self.file, &sealed(&serde_json::to_vec(&all)?, true).ok_or(std::io::ErrorKind::Other)?)
    }
}

fn client(json: &str) -> Option<Client> {
    let v: Value = serde_json::from_str(json).ok()?;
    let c = &v["installed"];
    Some(Client { id: c["client_id"].as_str()?.into(), secret: c["client_secret"].as_str()?.into() })
}
/// 32 random bytes as text.
fn random() -> Option<String> { let mut b = [0u8; 32]; getrandom::fill(&mut b).ok()?; Some(base64(&b)) }
/// The kind for addresses, without padding.
fn base64(b: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    b.chunks(3).flat_map(|c| {
        let n = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0));
        (0..=c.len()).map(move |i| ABC[(n >> (18 - 6 * i) & 63) as usize] as char)
    }).collect()
}
fn address(id: &str, back: &str, state: &str, proof: &str) -> String {
    format!("https://accounts.google.com/o/oauth2/v2/auth?response_type=code&client_id={}&redirect_uri={}&scope={}&state={state}&code_challenge={}&code_challenge_method=S256&access_type=offline&prompt=select_account%20consent",
        percent(id), percent(back), percent(SCOPE), base64(&Sha256::digest(proof)))
}
/// The first line of what the browser asks.
fn request(s: &mut TcpStream) -> Option<String> {
    s.set_nonblocking(false).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let _ = s.set_write_timeout(Some(Duration::from_secs(2)));
    let (mut all, mut b, start) = (vec![], [0u8; 2048], Instant::now());
    while !all.windows(4).any(|w| w == b"\r\n\r\n") {
        if all.len() > 16384 || start.elapsed() > Duration::from_secs(4) { return None; }
        match s.read(&mut b) { Ok(n) if n > 0 => all.extend_from_slice(&b[..n]), _ => return None }
    }
    String::from_utf8_lossy(&all).lines().next().map(str::to_string)
}
/// None: not Google's answer to this sign-in. Err: the user said no.
fn answer(line: &str, state: &str) -> Option<Result<String, ()>> {
    let query = line.strip_prefix("GET /?")?.split(' ').next()?;
    let get = |name: &str| query.split('&').filter_map(|p| p.split_once('=')).find(|p| p.0 == name).map(|p| plain(p.1));
    if get("state")? != state { return None; }
    Some(get("code").filter(|c| !c.is_empty()).ok_or(()))
}
fn plain(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        let two = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        if let Some(c) = two { out.push(c); i += 3; } else { out.push(b[i]); i += 1; }
    }
    String::from_utf8_lossy(&out).into_owned()
}
fn say(s: &mut TcpStream, status: &str, words: &str) {
    let page = format!("<!doctype html><meta charset=utf-8><title>Tuck</title><body style=\"margin:0;height:100vh;display:grid;place-items:center;background:#000;color:#fff;font:500 18px 'Segoe UI',sans-serif\"><p>{words}</p>");
    let _ = write!(s, "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{page}", page.len());
}

fn problem(e: ureq::Error) -> Problem { match e { ureq::Error::StatusCode(429) => Problem::Offline, ureq::Error::StatusCode(400..=499) => Problem::Refused, _ => Problem::Offline } }
fn body(r: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Value, Problem> {
    let b = r.map_err(problem)?.body_mut().with_config().limit(30 << 20).read_to_vec().map_err(problem)?;
    if b.is_empty() { return Ok(Value::Null); }
    serde_json::from_slice(&b).map_err(|_| Problem::NotACalendar)
}
fn post(agent: &ureq::Agent, url: &str, form: &[(&str, &str)]) -> Result<Value, Problem> { body(agent.post(url).send_form(form.iter().copied())) }
fn ask(agent: &ureq::Agent, access: &str, url: &str) -> Result<Value, Problem> { body(agent.get(url).header("Authorization", format!("Bearer {access}")).call()) }
fn pages(agent: &ureq::Agent, access: &str, url: &str) -> Result<Vec<Value>, Problem> {
    let (mut out, mut next) = (vec![], String::new());
    for _ in 0..20 {
        let mut v = ask(agent, access, &format!("{url}{next}"))?;
        if let Some(Value::Array(a)) = v.get_mut("items").map(Value::take) { out.extend(a); }
        match v["nextPageToken"].as_str() { Some(t) => next = format!("&pageToken={}", percent(t)), None => break }
    }
    Ok(out)
}
/// None: cancelled, turned down, or without a start.
fn event(e: &Value, name: &str) -> Option<Event> {
    if e["status"] == "cancelled" { return None; }
    if e["attendees"].as_array().is_some_and(|a| a.iter().any(|p| p["self"] == true && p["responseStatus"] == "declined")) { return None; }
    let all_day = e["start"]["date"].is_string();
    let at = |v: &Value| if all_day { NaiveDate::parse_from_str(v["date"].as_str()?, "%Y-%m-%d").ok().map(|d| d.and_time(NaiveTime::MIN)) }
        else { DateTime::parse_from_rfc3339(v["dateTime"].as_str()?).ok().map(|t| t.with_timezone(&Local).naive_local()) };
    let words = |k: &str| e[k].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
    let https = |v: &Value| v.as_str().filter(|u| u.starts_with("https://")).map(str::to_string);
    let link = https(&e["hangoutLink"])
        .or_else(|| e["conferenceData"]["entryPoints"].as_array()?.iter().find(|p| p["entryPointType"] == "video").and_then(|p| https(&p["uri"])))
        .or_else(|| ["location", "description"].iter().find_map(|k| ics::call_in(e[*k].as_str()?)));
    let start = at(&e["start"])?;
    Some(Event { title: words("summary"), start, end: at(&e["end"]).filter(|end| *end > start), all_day, location: words("location"), link, calendar: name.into() })
}

/// Locked (or opened) by Windows with a key only this user on this PC has.
fn sealed(b: &[u8], lock: bool) -> Option<Vec<u8>> { unsafe {
    let from = CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as _ };
    let mut to = CRYPT_INTEGER_BLOB::default();
    if lock { CryptProtectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to).ok()?; }
    else { CryptUnprotectData(&from, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut to).ok()?; }
    let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
    let _ = LocalFree(Some(HLOCAL(to.pbData as _)));
    Some(out)
} }

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test] fn proof_as_in_the_standard() {
        // RFC 7636, appendix B
        assert_eq!(base64(&Sha256::digest("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk")), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!((base64(b"a"), base64(b"ab"), base64(b"")), ("YQ".into(), "YWI".into(), String::new()));
        assert_eq!(random().unwrap().len(), 43);
        let a = address("id.apps", "http://127.0.0.1:5", "s", "p");
        assert!(a.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A5&") && a.contains("calendar.readonly&") && !a.contains("code_verifier"));
    }
    #[test] fn only_the_answer_to_this_sign_in_counts() {
        assert_eq!(answer("GET /?state=abc&code=4%2F0x HTTP/1.1", "abc"), Some(Ok("4/0x".into())));
        assert_eq!(answer("GET /?error=access_denied&state=abc HTTP/1.1", "abc"), Some(Err(())));
        for no in ["GET /?state=other&code=1 HTTP/1.1", "GET /?code=1 HTTP/1.1", "GET /favicon.ico HTTP/1.1", "POST /?state=abc&code=1 HTTP/1.1", ""] { assert_eq!(answer(no, "abc"), None, "{no}"); }
        assert_eq!(plain("%é%4"), "%é%4");
    }
    #[test] fn keys_are_locked_on_disk() {
        let dir = std::env::temp_dir().join(format!("tuck-google-{}", std::process::id()));
        let g = Google::new(&dir);
        assert!(g.keys().is_empty());
        g.change(|a| a.push(("a@example.com".into(), "very-secret".into()))).unwrap();
        assert_eq!(g.keys(), [("a@example.com".to_string(), "very-secret".to_string())]);
        let raw = std::fs::read(&g.file).unwrap();
        for word in [&b"very-secret"[..], b"example.com"] { assert!(!raw.windows(word.len()).any(|w| w == word)); }
        g.change(|a| a.clear()).unwrap();
        assert!(!g.file.exists());
        let _ = std::fs::remove_dir_all(dir);
    }
    /// Asks the real Google with made-up keys: `cargo test -- --ignored google_says_no`
    #[test] #[ignore = "uses the internet"] fn google_says_no() {
        let a = web(Duration::from_secs(20));
        assert_eq!(post(&a, TOKEN, &[("client_id", "none"), ("client_secret", "none"), ("refresh_token", "none"), ("grant_type", "refresh_token")]), Err(Problem::Refused));
        assert_eq!(ask(&a, "none", &format!("{API}/calendars/primary?fields=id")), Err(Problem::Refused));
    }
    #[test] fn events_as_google_sends_them() {
        let e = event(&json!({ "summary": "Trip\nhome", "start": { "date": "2026-12-01" }, "end": { "date": "2026-12-03" } }), "me").unwrap();
        assert_eq!((e.title.as_str(), e.all_day, e.end.unwrap() - e.start, e.calendar.as_str()), ("Trip home", true, chrono::TimeDelta::days(2), "me"));
        let e = event(&json!({ "start": { "dateTime": "2026-12-01T10:00:00+02:00" }, "end": { "dateTime": "2026-12-01T08:30:00Z" }, "description": "join https://zoom.us/j/5 now" }), "").unwrap();
        assert_eq!((e.end.unwrap() - e.start, e.link.as_deref()), (chrono::TimeDelta::minutes(30), Some("https://zoom.us/j/5")));
        assert_eq!(event(&json!({ "start": { "date": "2026-12-01" }, "hangoutLink": "https://meet.google.com/x" }), "").unwrap().link.as_deref(), Some("https://meet.google.com/x"));
        for no in [json!({ "status": "cancelled", "start": { "date": "2026-12-01" } }), json!({ "start": { "date": "2026-12-01" }, "attendees": [{ "self": true, "responseStatus": "declined" }] }), json!({})] { assert!(event(&no, "").is_none()); }
    }
    #[test] fn the_browser_gets_through_the_door() {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut c = TcpStream::connect(door.local_addr().unwrap()).unwrap();
        c.write_all(b"GET /?state=s&code=c HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut s = door.accept().unwrap().0;
        assert_eq!(answer(&request(&mut s).unwrap(), "s"), Some(Ok("c".into())));
        say(&mut s, "200 OK", "fine"); drop(s);
        let mut got = String::new(); c.read_to_string(&mut got).unwrap();
        assert!(got.starts_with("HTTP/1.1 200 OK") && got.contains("fine"));
    }
}
