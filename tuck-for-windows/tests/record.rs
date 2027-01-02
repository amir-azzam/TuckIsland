//! The whole recorder on a window the test draws: computer sound and microphone off. Every way a film can end.
//! Ignored by default (it shows a small window): `cargo test --test record -- --ignored --test-threads=1 --nocapture`
mod common;
use common::*;
use std::{path::Path, sync::{Arc, Mutex, atomic::{AtomicBool, Ordering::SeqCst}}, thread::sleep, time::Duration};
use tuck::sys::record::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn options() -> Options { Options { system_sound: false, microphone: false, folder: Some(films()), reserve: 1 << 20, ..Default::default() } }

fn start(show: &Show, o: Options) -> (Recorder, Arc<Mutex<Vec<Ended>>>) {
    let told = Arc::new(Mutex::new(vec![]));
    let t = told.clone();
    let r = Recorder::start(Source::Window(show.hwnd), o, move |e| t.lock().unwrap().push(e)).expect("start");
    println!("encoder {:?}, {:?}", r.encoder, r.size);
    (r, told)
}
/// Waits for the recorder to end by itself and checks what it said.
fn ended(r: &Recorder, told: &Mutex<Vec<Ended>>, why: Why) {
    for _ in 0..200 { if r.over().is_some() { break; } sleep(Duration::from_millis(25)); }
    let e = r.over().expect("it did not end");
    println!("{why:?}: {e:?}");
    assert_eq!(why, e.why);
    assert!(e.error.is_none() && e.pictures > 0);
    assert_eq!(1, told.lock().unwrap().len());
    good(&e.path);
}
fn good(p: &Path) { assert!(std::fs::metadata(p).unwrap().len() > 5_000, "{p:?}"); }

#[test] #[ignore] fn stop_by_hand() {
    let show = Show::open(640, 360);
    let (r, told) = start(&show, options());
    sleep(Duration::from_secs(10));
    let e = r.stop().unwrap();
    println!("{e:?}");
    assert!(e.why == Why::Stopped && e.error.is_none() && e.pictures + 3 >= (e.seconds * 30.0) as u64 / 2);
    assert_eq!(1, told.lock().unwrap().len());
    good(&e.path);
}
#[test] #[ignore] fn lock_sleep_and_shutdown() {
    for (message, w, why) in [(WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK as usize, Why::Locked), (WM_POWERBROADCAST, PBT_APMSUSPEND as usize, Why::Sleep), (WM_ENDSESSION, 1, Why::Shutdown)] {
        let show = Show::open(640, 360);
        let (r, told) = start(&show, options());
        sleep(Duration::from_millis(1500));
        assert!(tell_recorder(message, w));
        // closed before the answer went back to Windows
        assert!(r.over().is_some());
        ended(&r, &told, why);
    }
}
static FULL: AtomicBool = AtomicBool::new(false);
#[test] #[ignore] fn a_disk_filling_up() {
    let show = Show::open(640, 360);
    let (r, told) = start(&show, Options { free: |_| if FULL.load(SeqCst) { 0 } else { u64::MAX }, ..options() });
    sleep(Duration::from_millis(1500));
    FULL.store(true, SeqCst);
    ended(&r, &told, Why::DiskFull);
}
#[test] #[ignore] fn the_window_closes() {
    let mut show = Show::open(640, 360);
    let (r, told) = start(&show, options());
    sleep(Duration::from_millis(1500));
    show.close();
    ended(&r, &told, Why::SourceClosed);
}
#[test] #[ignore] fn tuck_quits() {
    let show = Show::open(640, 360);
    let (r, told) = start(&show, Options { fps: 60, ..options() });
    sleep(Duration::from_millis(1500));
    drop(r);
    let e = told.lock().unwrap().pop().unwrap();
    println!("{e:?}");
    assert!(e.why == Why::Quit && e.error.is_none());
    good(&e.path);
}
/// Run alone: ends the process in the middle of a film, as a crash would. The file must still play.
#[test] #[ignore] fn killed() {
    if std::env::var_os("TUCK_KILL").is_none() { return; }
    let show = Show::open(640, 360);
    let (r, _told) = start(&show, options());
    println!("killed {}", r.path.display());
    sleep(Duration::from_secs(8));
    std::process::exit(0);
}
