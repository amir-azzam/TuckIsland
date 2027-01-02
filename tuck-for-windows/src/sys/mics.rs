//! Nobody stays muted because of Tuck. What it mutes is on disk before it is muted: by the button (`mic-undo.json`) and for a
//! call (`call-undo.json`, see `sys::call`). It is given back when Tuck ends, by the guard when it was killed, at the next start
//! after a power cut, and before an uninstall takes the notes away. Device ids and exe names only.
use super::{call::rules::Undo, helpers};
use std::{path::{Path, PathBuf}, sync::{Mutex, mpsc}, time::Duration};
use windows::{core::*, Win32::{Media::Audio::{Endpoints::*, *}, System::Com::*}};

static ONE: Mutex<()> = Mutex::new(());
const FILES: [&str; 2] = ["mic-undo.json", "call-undo.json"];

pub fn read(file: &Path) -> Undo { std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
/// On the disk itself when it returns, so that a power cut finds it. False: it could not be written.
pub fn write(file: &Path, u: &Undo) -> bool {
    if *u == Undo::default() { return std::fs::remove_file(file).is_ok() || !file.exists(); }
    serde_json::to_vec(u).is_ok_and(|b| crate::data::util::write_whole(file, &b).is_ok())
}
fn ours() -> PathBuf { crate::data::dir().join(FILES[0]) }

/// Before the button mutes a microphone that is not muted. False: then it must not be muted either.
pub fn note(id: &str) -> bool { note_in(&ours(), id) }
fn note_in(file: &Path, id: &str) -> bool {
    let _one = crate::data::util::lock(&ONE);
    let mut u = read(file);
    if !u.mics.iter().any(|m| m == id) { u.mics.push(id.into()); }
    write(file, &u)
}
/// It is heard again, by our button or by anybody: nothing of ours is left on it. What he mutes himself later stays his.
pub fn forget(id: &str) { forget_in(&ours(), id) }
fn forget_in(file: &Path, id: &str) {
    if !file.exists() { return; }
    let _one = crate::data::util::lock(&ONE);
    let mut u = read(file); u.mics.retain(|m| m != id); write(file, &u);
}

/// Everything noted in this folder. What cannot be reached now (unplugged, a program that is closed) stays noted.
fn give_back_in(dir: &Path, heard: &dyn Fn(&str) -> bool, sounds: &dyn Fn(&str) -> bool) {
    let _one = crate::data::util::lock(&ONE);
    for f in FILES.map(|f| dir.join(f)) {
        if !f.exists() { continue; }
        let mut u = read(&f);
        u.mics.retain(|m| !heard(m)); u.sounds.retain(|s| !sounds(s));
        write(&f, &u);
    }
}
/// Waits for Windows' sound service, a moment at most. For the guard, the start, the end and the uninstaller.
pub fn give_back() {
    let dir = crate::data::dir();
    if !FILES.iter().any(|f| dir.join(f).exists()) { return; }
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().name("mics".into()).spawn(move || unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        give_back_in(&dir, &|id| unmute(id).is_ok(), &|exe| unmute_program(exe).unwrap_or(false));
        if com { CoUninitialize(); }
        let _ = tx.send(());
    });
    let _ = rx.recv_timeout(Duration::from_secs(4));
}
fn unmute(id: &str) -> Result<()> { unsafe {
    let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let v: IAudioEndpointVolume = all.GetDevice(&HSTRING::from(id))?.Activate(CLSCTX_ALL, None)?;
    v.SetMute(false, &GUID::zeroed())?;
    if v.GetMute()?.as_bool() { Err(windows::Win32::Foundation::E_FAIL.into()) } else { Ok(()) }
} }
fn unmute_program(exe: &str) -> Result<bool> { unsafe {
    let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let list = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
    let (mut done, mut tree) = (false, None);
    for d in (0..list.GetCount()?).filter_map(|i| list.Item(i).ok()) {
        let Ok(m) = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
        let Ok(s) = m.GetSessionEnumerator() else { continue };
        for c in (0..s.GetCount().unwrap_or(0)).filter_map(|i| s.GetSession(i).ok()) {
            let Some(pid) = c.cast::<IAudioSessionControl2>().ok().and_then(|c| c.GetProcessId().ok()) else { continue };
            let Some(mut path) = helpers::path_of(pid) else { continue };
            // the browser part of a web app belongs to the app
            if helpers::file_name(&path).eq_ignore_ascii_case(helpers::WEB_PART) { match helpers::web_host(pid, tree.get_or_insert_with(helpers::family_tree)).and_then(helpers::path_of) { Some(p) => path = p, None => continue } }
            if !helpers::file_name(&path).eq_ignore_ascii_case(exe) { continue; }
            if let Ok(v) = c.cast::<ISimpleAudioVolume>() { done |= v.SetMute(false, &GUID::zeroed()).is_ok(); }
        }
    }
    Ok(done)
} }

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, collections::BTreeSet};
    #[test] fn whatever_ends_it_the_next_one_gives_it_back() {
        let d = crate::data::util::test_dir("mics");
        let muted: RefCell<BTreeSet<String>> = RefCell::default();
        let heard = |id: &str| muted.borrow_mut().remove(id);
        // noted first, muted after: killed between the two, giving back does no harm
        assert!(note_in(&d.join(FILES[0]), "desk"));
        give_back_in(&d, &|_| true, &|_| true);
        assert!(!d.join(FILES[0]).exists());
        // killed while muted: by the button, for a call, and a program's sound
        assert!(note_in(&d.join(FILES[0]), "desk")); muted.borrow_mut().insert("desk".into());
        assert!(write(&d.join(FILES[1]), &Undo { mics: vec!["head".into(), "unplugged".into()], sounds: vec!["a.exe".into()] })); muted.borrow_mut().insert("head".into());
        give_back_in(&d, &heard, &|s| s == "a.exe");
        assert!(muted.borrow().is_empty() && !d.join(FILES[0]).exists());
        assert_eq!(read(&d.join(FILES[1])), Undo { mics: vec!["unplugged".into()], sounds: vec![] }, "kept until it is plugged in again");
        muted.borrow_mut().insert("unplugged".into()); give_back_in(&d, &heard, &|_| false);
        assert!(muted.borrow().is_empty() && std::fs::read_dir(&d).unwrap().next().is_none());
    }
    #[test] fn what_he_mutes_himself_stays_his() {
        let f = crate::data::util::test_dir("mics-own").join(FILES[0]);
        note_in(&f, "desk"); note_in(&f, "desk"); note_in(&f, "head"); forget_in(&f, "desk");
        assert_eq!(read(&f).mics, ["head"]);
        forget_in(&f, "head"); assert!(!f.exists());
    }
    #[test] fn without_a_note_it_is_not_muted() { assert!(!note_in(Path::new("Z:\\no such place\\x\\mic-undo.json"), "desk")); }
}
