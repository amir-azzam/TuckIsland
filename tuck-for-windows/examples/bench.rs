//! What a picture costs, with the hand-over to Windows: a real see-through window, far outside every screen.
//! Prints milliseconds of processor time per frame, all threads together.
mod sample;
use std::sync::Arc;
use tuck::{data::settings::*, ui::{app::App, gfx::Gfx, island::Island, window::{Scene, H, W}}};
use windows::{core::w, Win32::{Foundation::*, System::{LibraryLoader::GetModuleHandleW, Threading::*}, UI::WindowsAndMessaging::*}};

fn cpu() -> f64 { unsafe {
    let (mut a, mut b, mut k, mut u) = Default::default();
    let _ = GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut k, &mut u);
    let t = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e4;
    t(k) + t(u)
} }
fn draw(g: &Gfx, i: &mut Island) { g.begin_in(i.extent()); i.draw(g); g.present().unwrap(); }

fn main() { unsafe {
    let inst = GetModuleHandleW(None).unwrap().into();
    unsafe extern "system" fn proc(h: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT { unsafe { DefWindowProcW(h, m, a, b) } }
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: w!("TuckBench"), ..Default::default() });
    let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT, w!("TuckBench"), w!(""), WS_POPUP, -9000, -9000, W as i32, H as i32, None, None, Some(inst), None).unwrap();
    let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
    for (name, page, playing) in [("pill, music", None, true), ("pill, clock", None, false), ("music page", Some(3), true), ("month page", Some(0), false)] {
        let mut app = App::new(Arc::new(Settings { language: Language::En, ..Default::default() }), false);
        sample::sample(&mut app);
        app.timers = Default::default(); app.downloads = Default::default(); app.audio.voice = None;
        if let Some(t) = &mut app.media.current { t.playing = playing; t.video = false; }
        let mut i = Island::new(app, None, HWND::default());
        let g = Gfx::new(h, W, H, 1.0).unwrap();
        if let Some(p) = page { i.test_page(p); }
        for _ in 0..90 { i.step(1.0 / 60.0); draw(&g, &mut i); }
        let (t, n) = (cpu(), 500);
        for k in 0..n { i.app.wave.bars = [0.3 + 0.5 * (k as f32 * 0.7).sin().abs(); 4]; i.app.wave.bass = (k as f32 * 0.4).sin().abs(); i.step(1.0 / 60.0); draw(&g, &mut i); }
        println!("{name:12} {:.3} ms a frame", (cpu() - t) / n as f64);
    }
} }
