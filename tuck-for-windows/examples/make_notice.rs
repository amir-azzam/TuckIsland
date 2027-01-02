//! Notifications of our own test app, with no words, no popup and no sound: a Tuck that is in use passes them over.
//! `make_notice show <n>`, `count` (how many Windows has, his too; nothing of them is told), `ours` (number and moment of each of
//! ours), `away`: ours are taken back and the app is forgotten.
use windows::{core::*, Data::Xml::Dom::XmlDocument, UI::Notifications::{*, Management::*}, Win32::System::{Registry::*, WinRT::*}};
const APP: &str = "Tuck.Test.Notices";
const KEY: &str = r"Software\Classes\AppUserModelId\Tuck.Test.Notices";
fn main() -> Result<()> {
    unsafe { let _ = RoInitialize(RO_INIT_MULTITHREADED); }
    let a: Vec<String> = std::env::args().collect();
    let app = HSTRING::from(APP);
    let all = || -> Result<Vec<UserNotification>> { Ok(UserNotificationListener::Current()?.GetNotificationsAsync(NotificationKinds::Toast)?.join()?.into_iter().collect()) };
    match &*a[1] {
        "away" => {
            println!("history: {:?}", ToastNotificationManager::History()?.ClearWithId(&app));
            unsafe { println!("app: {:?}", RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(KEY))); }
        }
        "count" => println!("{}", all()?.len()),
        "ours" => {
            let wordless = |n: &UserNotification| n.Notification().and_then(|n| n.Visual()).and_then(|v| v.GetBinding(&KnownNotificationBindings::ToastGeneric()?)).and_then(|b| b.GetTextElements()).is_ok_and(|t| t.into_iter().next().is_none());
            let v: Vec<_> = all()?.iter().filter(|n| n.AppInfo().is_err() && wordless(n)).filter_map(|n| Some((n.Id().ok()?, n.CreationTime().ok()?.universal_time))).collect();
            println!("{}", serde_json::to_string(&v).unwrap());
        }
        _ => {
            unsafe { let mut k = HKEY::default(); RegCreateKeyW(HKEY_CURRENT_USER, &HSTRING::from(KEY), &mut k).ok()?; let _ = RegCloseKey(k); }
            let notifier = ToastNotificationManager::CreateToastNotifierWithId(&app)?;
            for n in 0..a[2].parse().unwrap_or(1) {
                let x = XmlDocument::new()?;
                x.LoadXml(&HSTRING::from("<toast><visual><binding template='ToastGeneric'></binding></visual><audio silent='true'/></toast>"))?;
                let t = ToastNotification::CreateToastNotification(&x)?;
                t.SetSuppressPopup(true)?; t.SetTag(&HSTRING::from(format!("t{n}{}", std::process::id())))?;
                notifier.Show(&t)?;
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
    }
    Ok(())
}
