//! The window previews, far off every screen, over windows of our own: a picture, the clicks, and what closing gives back.
//! Nothing appears, nothing of anybody else's is read. `check_previews <out.png>`
mod sample;
use std::time::{Duration, Instant};
use tuck::{bus::Image, ui::previews::*};
use windows::{core::*, Win32::{Foundation::*, Graphics::{Dwm::DwmFlush, Gdi::*}, Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow}, System::{LibraryLoader::GetModuleHandleW, ProcessStatus::*, Threading::*}, UI::{HiDpi::*, WindowsAndMessaging::*}}};

unsafe extern "system" fn paints(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT { unsafe {
    if m == WM_PAINT {
        let n = GetWindowLongPtrW(h, GWLP_USERDATA) as i32;
        let mut s = PAINTSTRUCT::default(); let dc = BeginPaint(h, &mut s);
        let mut r = RECT::default(); let _ = GetClientRect(h, &mut r);
        let fill = |r: RECT, c: u32| { let b = CreateSolidBrush(COLORREF(c)); FillRect(dc, &r, b); let _ = DeleteObject(b.into()); };
        fill(r, 0x00F4F4F4); fill(RECT { bottom: 90, ..r }, [0x00D98A3C, 0x004A9C57, 0x005050C8][n as usize % 3]);
        for i in 0..6 { fill(RECT { left: 40, top: 130 + i * 44, right: r.right - 60 - (i * 70) % 190, bottom: 148 + i * 44 }, 0x00C8C8C8); }
        let _ = EndPaint(h, &s);
        return LRESULT(0);
    }
    DefWindowProcW(h, m, wp, lp)
} }
fn pump(ms: u64) { unsafe {
    let end = Instant::now() + Duration::from_millis(ms);
    while Instant::now() < end { let mut m = MSG::default(); while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); } std::thread::sleep(Duration::from_millis(3)); }
} }
fn private_kb() -> usize { unsafe { tuck::keep::give_back(); let mut c = PROCESS_MEMORY_COUNTERS_EX::default(); let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut c as *mut _ as _, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32); c.PrivateUsage / 1024 } }
/// What Windows shows of a window, wherever it is.
fn picture(h: HWND) -> (u32, u32, Vec<u8>) { unsafe {
    let mut r = RECT::default(); GetWindowRect(h, &mut r).unwrap(); let (w, hh) = (r.right - r.left, r.bottom - r.top);
    let screen = GetDC(None); let dc = CreateCompatibleDC(Some(screen)); let map = CreateCompatibleBitmap(screen, w, hh); let was = SelectObject(dc, map.into());
    println!("PrintWindow: {}", PrintWindow(h, dc, PRINT_WINDOW_FLAGS(2)).as_bool());
    SelectObject(dc, was);
    let mut i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -hh, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut p = vec![0u8; (w * hh * 4) as usize];
    GetDIBits(dc, map, 0, hh as u32, Some(p.as_mut_ptr() as _), &mut i, DIB_RGB_COLORS);
    let _ = DeleteObject(map.into()); let _ = DeleteDC(dc); ReleaseDC(None, screen);
    (w as u32, hh as u32, p)
} }
fn main() { unsafe {
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let inst: HINSTANCE = GetModuleHandleW(None).unwrap().into();
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(paints), hInstance: inst, lpszClassName: w!("PreviewTest"), ..Default::default() });
    // tool windows: no taskbar button, and nobody's screen is that far left
    let all: Vec<isize> = (0..8).map(|n| {
        let t: Vec<u16> = format!("Test window {} with a longer name\0", n + 1).encode_utf16().collect();
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("PreviewTest"), PCWSTR(t.as_ptr()), WS_OVERLAPPEDWINDOW, -20000, 100, 900, 560, None, None, Some(inst), None).unwrap();
        SetWindowLongPtrW(h, GWLP_USERDATA, n); let _ = ShowWindow(h, SW_SHOWNOACTIVATE); h.0 as isize
    }).collect();
    let icon = Image { w: 64, h: 64, bgra: std::sync::Arc::new([200u8, 120, 60, 255].repeat(64 * 64)) };
    let screen = RECT { left: -20000, top: 0, right: -18080, bottom: 1080 };
    let target = |l: &[isize]| Target { key: "t".into(), icon: Some(icon.clone()), windows: l.to_vec(), anchor: (-19040, 900), screen, scale: 1.0, arabic: false, theme: tuck::ui::material::now() };
    let mut p = Previews::default();
    let open = |p: &mut Previews, l: &[isize]| { p.over(Some("t")); pump(OPEN_AFTER.as_millis() as u64 + 20); let t = Instant::now(); p.tick(|_| Some(target(l))); let t = t.elapsed(); pump(60); t };
    pump(300);
    let before = private_kb();
    println!("opened in {:?}", open(&mut p, &all[..3]));
    let while_open = private_kb();
    let send = |msg: u32, on: Hit| { let (h, _) = probe().unwrap(); let (x, y) = point_of(on).unwrap(); SendMessageW(h, msg, Some(WPARAM(0)), Some(LPARAM((x | y << 16) as isize))); };
    send(WM_MOUSEMOVE, Hit::Cross(1)); pump(60);
    let _ = DwmFlush(); let _ = DwmFlush();
    if let Some(to) = std::env::args().nth(1) { sample::save(&to, picture(probe().unwrap().0)); }
    // a new title while a button is down does not lose the click
    send(WM_LBUTTONDOWN, Hit::Cross(1)); let _ = SetWindowTextW(HWND(all[0] as _), w!("Another title")); p.update(target(&all[..3])); send(WM_LBUTTONUP, Hit::Cross(1));
    println!("cross: {}", p.tick(|_| None) == [Did::Close(all[1])]);
    send(WM_LBUTTONDOWN, Hit::Window(0)); send(WM_LBUTTONUP, Hit::Window(0));
    println!("click: {}, gone: {}", p.tick(|_| None) == [Did::Bring(all[0])], probe().is_none());
    pump(100);
    let mut kb = vec![private_kb()];
    for _ in 0..3 { for _ in 0..10 { p.over(None); p.tick(|_| None); open(&mut p, &all); p.shut(); } pump(50); kb.push(private_kb()); }
    println!("private KB: before {before}, open {while_open}, closed and after 10, 20, 30 more {kb:?}");
    for h in all { let _ = DestroyWindow(HWND(h as _)); }
} }
