//! Pictures from disk, decoded and made small by Windows (WIC): the wallpaper's colours and his photos.
use crate::bus::Image;
use chrono::{Datelike, NaiveDate};
use std::path::{Path, PathBuf};
use windows::{core::*, Win32::{Foundation::GENERIC_READ, Graphics::Imaging::*, System::Com::*}};

/// Scaled to cover `w` by `h` (never enlarged), premultiplied BGRA.
pub fn load(p: &Path, w: u32, h: u32) -> Option<Image> { unsafe {
    // the thread may have it already; either answer is fine
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    (|| -> Result<Image> {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let name = HSTRING::from(p.as_os_str());
        let frame = f.CreateDecoderFromFilename(&name, None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut iw, mut ih) = (0, 0);
        frame.GetSize(&mut iw, &mut ih)?;
        let k = (w as f32 / iw.max(1) as f32).max(h as f32 / ih.max(1) as f32).min(1.0);
        let (nw, nh) = (((iw as f32 * k).round() as u32).max(1), ((ih as f32 * k).round() as u32).max(1));
        let small = f.CreateBitmapScaler()?;
        small.Initialize(&frame, nw, nh, WICBitmapInterpolationModeFant)?;
        let bgra = f.CreateFormatConverter()?;
        bgra.Initialize(&small, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut out = vec![0u8; (nw * nh * 4) as usize];
        bgra.CopyPixels(std::ptr::null(), nw * 4, &mut out)?;
        Ok(Image { w: nw, h: nh, bgra: std::sync::Arc::new(out) })
    })().ok()
} }

fn pictures(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()).is_some_and(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png" | "bmp" | "heic" | "webp"))).collect()
}
/// The last ones that came into the folder, the newest first.
pub fn newest(folder: &Path, n: usize) -> Vec<PathBuf> {
    let mut all: Vec<_> = pictures(folder).into_iter().map(|p| (std::fs::metadata(&p).and_then(|m| m.modified()).ok(), p)).collect();
    all.sort_by(|a, b| b.cmp(a));
    all.into_iter().take(n).map(|a| a.1).collect()
}

/// Two pictures of the folder for this day; the same all day. Folders inside it are not looked into.
pub fn pick(folder: &Path, day: NaiveDate) -> Vec<PathBuf> {
    let mut all = pictures(folder);
    all.sort();
    if all.is_empty() { return all; }
    let from = day.num_days_from_ce() as usize * 2 % all.len();
    (0..all.len().min(2)).map(|n| all[(from + n) % all.len()].clone()).collect()
}
