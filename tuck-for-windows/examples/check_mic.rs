//! Is the microphone Windows gives to calls muted now? Only asked, never changed. For scripts/guard_try.py.
use windows::Win32::{Media::Audio::{Endpoints::*, *}, System::Com::*};
fn main() -> windows::core::Result<()> { unsafe {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let v: IAudioEndpointVolume = all.GetDefaultAudioEndpoint(eCapture, eCommunications)?.Activate(CLSCTX_ALL, None)?;
    println!("{}", if v.GetMute()?.as_bool() { "muted" } else { "heard" });
    Ok(())
} }
