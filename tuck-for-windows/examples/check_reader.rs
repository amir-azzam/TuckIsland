//! Does reading Windows' notification list again and again leave memory behind? Prints counts and megabytes only.
use windows::{UI::Notifications::{*, Management::*}, Win32::System::{ProcessStatus::*, Threading::*, WinRT::*}};
fn mem() -> f64 { unsafe { let mut m = PROCESS_MEMORY_COUNTERS_EX::default(); let _ = K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as _, size_of_val(&m) as u32); m.PrivateUsage as f64 / 1048576.0 } }
fn main() -> windows::core::Result<()> {
    unsafe { let _ = RoInitialize(RO_INIT_MULTITHREADED); }
    let l = UserNotificationListener::Current()?;
    let list = |f: &dyn Fn(&UserNotification)| -> windows::core::Result<u32> { let v = l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?; let n = v.Size()?; for x in v { f(&x); } Ok(n) };
    let n = list(&|_| {})?; println!("{n} notices, {:.1} MB", mem());
    for r in 0..3 { let a = mem(); for _ in 0..40 { list(&|_| {})?; } println!("list only      round {r}: {:+.1} KB a read", (mem() - a) * 1024.0 / 40.0); }
    for r in 0..3 { let a = mem(); for _ in 0..40 { list(&|n| { let _ = n.Id(); })?; } println!("and their ids  round {r}: {:+.1} KB a read", (mem() - a) * 1024.0 / 40.0); }
    let a = mem(); for _ in 0..20 { list(&|n| { let _ = n.AppInfo().and_then(|i| i.DisplayInfo()).and_then(|d| d.DisplayName()); })?; } println!("and names: {:+.1} KB a read", (mem() - a) * 1024.0 / 20.0);
    std::thread::sleep(std::time::Duration::from_secs(5)); println!("after a rest {:.1} MB", mem());
    drop(l); unsafe { RoUninitialize(); } println!("COM let go {:.1} MB", mem());
    Ok(())
}
