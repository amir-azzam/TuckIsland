//! The MP4: Media Foundation's sink writer (H.264 and AAC), fed with NV12 textures the graphics card makes from the
//! captured BGRA ones. Fragmented MP4: what is on disk plays even if the program is killed or the disk fills.
use std::path::Path;
use windows::{core::*, Win32::{Foundation::*, Graphics::{Direct3D::*, Direct3D11::*, Dxgi::Common::*}, Media::MediaFoundation::*, System::Com::CoTaskMemFree}};

pub struct Gpu { pub device: ID3D11Device, pub context: ID3D11DeviceContext }
impl Gpu {
    pub fn new() -> Result<Self> { unsafe {
        let (mut device, mut context) = (None, None);
        let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
        let device: ID3D11Device = device.ok_or(E_FAIL)?;
        let _ = device.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
        Ok(Self { device, context: context.ok_or(E_FAIL)? })
    } }
    /// A BGRA picture of ours, black or filled.
    pub fn picture(&self, w: u32, h: u32, pixels: Option<&[u8]>) -> Result<ID3D11Texture2D> { unsafe {
        let d = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT, BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, ..Default::default() };
        let black;
        let pixels = match pixels { Some(p) => p, None => { black = vec![0u8; (w * h * 4) as usize]; &black } };
        let first = D3D11_SUBRESOURCE_DATA { pSysMem: pixels.as_ptr() as _, SysMemPitch: w * 4, SysMemSlicePitch: 0 };
        let mut t = None;
        self.device.CreateTexture2D(&d, Some(&first), Some(&mut t))?;
        t.ok_or_else(|| E_FAIL.into())
    } }
}

/// BGRA of any size into NV12 of the film's size, letterboxed.
struct Scaler { from: (u32, u32), processor: ID3D11VideoProcessor, list: ID3D11VideoProcessorEnumerator }

pub struct Film {
    writer: IMFSinkWriter, allocator: IMFVideoSampleAllocatorEx, _manager: IMFDXGIDeviceManager,
    video: ID3D11VideoDevice, context: ID3D11VideoContext, scaler: Option<Scaler>,
    stream_video: u32, stream_audio: u32,
    pub size: (u32, u32), pub fps: u32,
    /// The encoder Windows picked, and whether it is the graphics chip's.
    pub encoder: (String, bool),
}

/// Even numbers, and no larger than H.264 takes.
pub fn film_size(w: u32, h: u32) -> (u32, u32) {
    let k = (4096.0 / w as f64).min(2304.0 / h as f64).min(1.0);
    let even = |v: u32| (((v as f64 * k) as u32) & !1).max(64);
    (even(w), even(h))
}
pub fn bitrate(w: u32, h: u32, fps: u32) -> u32 { ((w as u64 * h as u64 * fps as u64) / 8).clamp(2_000_000, 40_000_000) as u32 }
/// Where a picture of `from` lies inside `to`, keeping its shape.
pub fn fit(from: (u32, u32), to: (u32, u32)) -> RECT {
    let k = (to.0 as f64 / from.0 as f64).min(to.1 as f64 / from.1 as f64);
    let (w, h) = (((from.0 as f64 * k).round() as i32).min(to.0 as i32), ((from.1 as f64 * k).round() as i32).min(to.1 as i32));
    let (x, y) = ((to.0 as i32 - w) / 2, (to.1 as i32 - h) / 2);
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

unsafe fn kind(major: &GUID, sub: &GUID) -> Result<IMFMediaType> { unsafe {
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, major)?;
    t.SetGUID(&MF_MT_SUBTYPE, sub)?;
    Ok(t)
} }
unsafe fn video_kind(sub: &GUID, (w, h): (u32, u32), fps: u32) -> Result<IMFMediaType> { unsafe {
    let t = kind(&MFMediaType_Video, sub)?;
    t.SetUINT64(&MF_MT_FRAME_SIZE, (w as u64) << 32 | h as u64)?;
    t.SetUINT64(&MF_MT_FRAME_RATE, (fps as u64) << 32 | 1)?;
    t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)?;
    t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
    t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
    t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
    t.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
    t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
    Ok(t)
} }

impl Film {
    /// `hardware`: the graphics chip's encoder first; off: Windows' own.
    pub fn new(gpu: &Gpu, path: &Path, size: (u32, u32), fps: u32, hardware: bool) -> Result<Self> { unsafe {
        let (mut token, mut manager) = (0, None);
        MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
        let manager: IMFDXGIDeviceManager = manager.ok_or(E_FAIL)?;
        manager.ResetDevice(&gpu.device, token)?;

        let mut how = None;
        MFCreateAttributes(&mut how, 4)?;
        let how: IMFAttributes = how.ok_or(E_FAIL)?;
        how.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_FMPEG4)?;
        how.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
        if hardware {
            how.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            how.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &manager)?;
        }
        let wide = HSTRING::from(path.as_os_str());
        let writer = MFCreateSinkWriterFromURL(&wide, None, &how)?;

        let out = video_kind(&MFVideoFormat_H264, size, fps)?;
        out.SetUINT32(&MF_MT_AVG_BITRATE, bitrate(size.0, size.1, fps))?;
        out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
        let stream_video = writer.AddStream(&out)?;
        let feed = video_kind(&MFVideoFormat_NV12, size, fps)?;
        writer.SetInputMediaType(stream_video, &feed, None)?;

        let sound = |sub: &GUID| -> Result<IMFMediaType> {
            let t = kind(&MFMediaType_Audio, sub)?;
            t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, super::sound::RATE)?;
            t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
            t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            Ok(t)
        };
        let aac = sound(&MFAudioFormat_AAC)?;
        aac.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 20_000)?;
        let stream_audio = writer.AddStream(&aac)?;
        let pcm = sound(&MFAudioFormat_PCM)?;
        pcm.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
        pcm.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, super::sound::RATE * 4)?;
        writer.SetInputMediaType(stream_audio, &pcm, None)?;
        writer.BeginWriting()?;

        let mut allocator: *mut core::ffi::c_void = std::ptr::null_mut();
        MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut allocator)?;
        let allocator = IMFVideoSampleAllocatorEx::from_raw(allocator);
        allocator.SetDirectXManager(&manager)?;
        let mut pool = None;
        MFCreateAttributes(&mut pool, 1)?;
        let pool: IMFAttributes = pool.ok_or(E_FAIL)?;
        pool.SetUINT32(&MF_SA_D3D11_BINDFLAGS, D3D11_BIND_RENDER_TARGET.0 as u32)?;
        allocator.InitializeSampleAllocatorEx(4, 24, &pool, &feed)?;

        let encoder = which(&writer, stream_video).unwrap_or_else(|| ("unknown".into(), false));
        Ok(Self { writer, allocator, _manager: manager, video: gpu.device.cast()?, context: gpu.context.cast()?, scaler: None, stream_video, stream_audio, size, fps, encoder })
    } }

    fn scaler(&mut self, from: (u32, u32)) -> Result<&Scaler> { unsafe {
        if self.scaler.as_ref().is_none_or(|s| s.from != from) {
            let rate = DXGI_RATIONAL { Numerator: self.fps, Denominator: 1 };
            let d = D3D11_VIDEO_PROCESSOR_CONTENT_DESC { InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, InputFrameRate: rate, InputWidth: from.0, InputHeight: from.1,
                OutputFrameRate: rate, OutputWidth: self.size.0, OutputHeight: self.size.1, Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL };
            let list = self.video.CreateVideoProcessorEnumerator(&d)?;
            let processor = self.video.CreateVideoProcessor(&list, 0)?;
            let c = &self.context;
            c.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            // RGB over the full range in, BT.709 over 16..235 out
            c.VideoProcessorSetStreamColorSpace(&processor, 0, &D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 0 });
            c.VideoProcessorSetOutputColorSpace(&processor, &D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 1 << 2 | 1 << 4 });
            let to = fit(from, self.size);
            c.VideoProcessorSetStreamSourceRect(&processor, 0, true, Some(&RECT { left: 0, top: 0, right: from.0 as i32, bottom: from.1 as i32 }));
            c.VideoProcessorSetStreamDestRect(&processor, 0, true, Some(&to));
            c.VideoProcessorSetOutputTargetRect(&processor, true, Some(&RECT { left: 0, top: 0, right: self.size.0 as i32, bottom: self.size.1 as i32 }));
            // the bars beside a narrower picture: black (luma 16, chroma in the middle)
            let black = D3D11_VIDEO_COLOR { Anonymous: D3D11_VIDEO_COLOR_0 { YCbCr: D3D11_VIDEO_COLOR_YCbCrA { Y: 16.0 / 255.0, Cb: 0.5, Cr: 0.5, A: 1.0 } } };
            c.VideoProcessorSetOutputBackgroundColor(&processor, true, &black);
            self.scaler = Some(Scaler { from, processor, list });
        }
        self.scaler.as_ref().ok_or_else(|| E_FAIL.into())
    } }

    /// One picture, shown from `time` for `length` (100 ns). False: the encoder is behind and it was left out.
    pub fn picture(&mut self, from: &ID3D11Texture2D, time: i64, length: i64) -> Result<bool> { unsafe {
        let mut d = D3D11_TEXTURE2D_DESC::default();
        from.GetDesc(&mut d);
        let sample = match self.allocator.AllocateSample() {
            Ok(s) => s,
            Err(e) if e.code() == MF_E_SAMPLEALLOCATOR_EMPTY => return Ok(false),
            Err(e) => return Err(e),
        };
        let buffer = sample.GetBufferByIndex(0)?;
        let dxgi: IMFDXGIBuffer = buffer.cast()?;
        let mut to: Option<ID3D11Texture2D> = None;
        dxgi.GetResource(&ID3D11Texture2D::IID, &mut to as *mut _ as *mut _)?;
        let to = to.ok_or(E_FAIL)?;
        let slice = dxgi.GetSubresourceIndex()?;
        self.scaler((d.Width, d.Height))?;
        let s = self.scaler.as_ref().ok_or(E_FAIL)?;
        let i = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { FourCC: 0, ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_VPIV { MipSlice: 0, ArraySlice: 0 } } };
        let mut input = None;
        self.video.CreateVideoProcessorInputView(from, &s.list, &i, Some(&mut input))?;
        let mut od = D3D11_TEXTURE2D_DESC::default();
        to.GetDesc(&mut od);
        let o = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: if od.ArraySize > 1 { D3D11_VPOV_DIMENSION_TEXTURE2DARRAY } else { D3D11_VPOV_DIMENSION_TEXTURE2D },
            Anonymous: if od.ArraySize > 1 { D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 { Texture2DArray: D3D11_TEX2D_ARRAY_VPOV { MipSlice: 0, FirstArraySlice: slice, ArraySize: 1 } } }
                else { D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 } } } };
        let mut output = None;
        self.video.CreateVideoProcessorOutputView(&to, &s.list, &o, Some(&mut output))?;
        let stream = D3D11_VIDEO_PROCESSOR_STREAM { Enable: true.into(), pInputSurface: std::mem::ManuallyDrop::new(input), ..Default::default() };
        let blit = self.context.VideoProcessorBlt(&s.processor, &output.ok_or(E_FAIL)?, 0, std::slice::from_ref(&stream));
        drop(std::mem::ManuallyDrop::into_inner(stream.pInputSurface));
        blit?;
        buffer.SetCurrentLength(buffer.cast::<IMF2DBuffer>()?.GetContiguousLength()?)?;
        sample.SetSampleTime(time)?;
        sample.SetSampleDuration(length)?;
        self.writer.WriteSample(self.stream_video, &sample)?;
        Ok(true)
    } }

    /// Stereo 16 bit at 48 kHz, starting at frame `at`.
    pub fn sound(&mut self, samples: &[i16], at: i64) -> Result<()> { unsafe {
        if samples.is_empty() { return Ok(()); }
        let bytes = (samples.len() * 2) as u32;
        let buffer = MFCreateMemoryBuffer(bytes)?;
        let mut p = std::ptr::null_mut();
        buffer.Lock(&mut p, None, None)?;
        std::ptr::copy_nonoverlapping(samples.as_ptr() as *const u8, p, bytes as usize);
        buffer.Unlock()?;
        buffer.SetCurrentLength(bytes)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        let t = |frames: i64| frames * 10_000_000 / super::sound::RATE as i64;
        sample.SetSampleTime(t(at))?;
        sample.SetSampleDuration(t(at + samples.len() as i64 / 2) - t(at))?;
        self.writer.WriteSample(self.stream_audio, &sample)
    } }

    pub fn finish(self) -> Result<()> { unsafe { self.writer.Finalize() } }
}

fn which(writer: &IMFSinkWriter, stream: u32) -> Option<(String, bool)> { unsafe {
    let ex: IMFSinkWriterEx = writer.cast().ok()?;
    for n in 0..8 {
        let (mut category, mut transform) = (GUID::zeroed(), None);
        ex.GetTransformForStream(stream, n, Some(&mut category), &mut transform).ok()?;
        if category != MFT_CATEGORY_VIDEO_ENCODER { continue; }
        let a = transform?.GetAttributes().ok()?;
        let text = |key: &GUID| { let (mut p, mut len) = (PWSTR::null(), 0); a.GetAllocatedString(key, &mut p, &mut len).ok()?; let s = p.to_string().ok(); CoTaskMemFree(Some(p.0 as _)); s };
        let hardware = text(&MFT_ENUM_HARDWARE_URL_Attribute).is_some();
        let name = text(&MFT_FRIENDLY_NAME_Attribute).unwrap_or_else(|| if hardware { "hardware H.264".into() } else { "Microsoft H.264 (software)".into() });
        return Some((name, hardware));
    }
    None
} }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn sizes() {
        assert_eq!((1920, 1080), film_size(1921, 1081));
        assert_eq!((4096, 2304), film_size(7680, 4320));
        assert_eq!((64, 64), film_size(3, 3));
        assert_eq!(RECT { left: 656, top: 0, right: 1264, bottom: 1080 }, fit((563, 1000), (1920, 1080)));
        assert_eq!(7_776_000, bitrate(1920, 1080, 30));
    }
}
