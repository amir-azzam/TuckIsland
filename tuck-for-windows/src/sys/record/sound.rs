//! What the computer plays and, only while switched on, the microphone: mixed on one timeline, 48 kHz stereo.
use std::collections::VecDeque;
use windows::{core::Result, Win32::{Media::Audio::*, System::Com::*}};

pub const RATE: u32 = 48_000;
/// A packet this close to where the last one ended follows it directly, or the joins click.
const SLACK: i64 = RATE as i64 / 50;

#[derive(Default)]
pub struct Mix { buf: VecDeque<i32>, /** frames already given out */ done: i64, next: [Option<i64>; 2] }
impl Mix {
    /// Adds stereo samples of one source, which began at frame `at`.
    pub fn push(&mut self, source: usize, at: i64, samples: &[i16]) {
        let at = self.next[source].filter(|n| (n - at).abs() <= SLACK).unwrap_or(at);
        let frames = (samples.len() / 2) as i64;
        self.next[source] = Some(at + frames);
        // a clock gone wild must not ask for gigabytes
        if at > self.done + 10 * RATE as i64 { return; }
        let skip = (self.done - at).clamp(0, frames);
        let from = ((at + skip - self.done) * 2) as usize;
        let samples = &samples[(skip * 2) as usize..];
        if self.buf.len() < from + samples.len() { self.buf.resize(from + samples.len(), 0); }
        for (n, s) in samples.iter().enumerate() { self.buf[from + n] += *s as i32; }
    }
    /// Everything before frame `upto`; silence where nobody said anything.
    pub fn take(&mut self, upto: i64) -> Vec<i16> {
        let n = ((upto - self.done).max(0) * 2) as usize;
        self.done = upto.max(self.done);
        let have = n.min(self.buf.len());
        let mut out: Vec<i16> = self.buf.drain(..have).map(|v| v.clamp(i16::MIN as i32, i16::MAX as i32) as i16).collect();
        out.resize(n, 0);
        out
    }
}

/// One open capture: the output's loopback, or the microphone.
pub struct Tap { client: IAudioClient, take: IAudioCaptureClient }
impl Tap {
    pub fn open(microphone: bool) -> Result<Self> { unsafe {
        let all: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = all.GetDefaultAudioEndpoint(if microphone { eCapture } else { eRender }, eConsole)?;
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let format = WAVEFORMATEX { wFormatTag: 1, nChannels: 2, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 4, nBlockAlign: 4, wBitsPerSample: 16, cbSize: 0 };
        let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY | if microphone { 0 } else { AUDCLNT_STREAMFLAGS_LOOPBACK };
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 5_000_000, 0, &format, None)?;
        let take: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        Ok(Self { client, take })
    } }
    /// Moves what arrived into the mix. `start`: the film's first moment, in the performance counter's 100 ns.
    pub fn drain(&self, mix: &mut Mix, source: usize, start: i64) -> Result<()> { unsafe {
        while self.take.GetNextPacketSize()? > 0 {
            let (mut data, mut frames, mut flags, mut when) = (std::ptr::null_mut(), 0u32, 0u32, 0u64);
            self.take.GetBuffer(&mut data, &mut frames, &mut flags, None, Some(&mut when))?;
            if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 == 0 && !data.is_null() {
                let at = (when as i64 - start) * RATE as i64 / 10_000_000;
                mix.push(source, at, std::slice::from_raw_parts(data as *const i16, frames as usize * 2));
            }
            self.take.ReleaseBuffer(frames)?;
        }
        Ok(())
    } }
}
impl Drop for Tap { fn drop(&mut self) { unsafe { let _ = self.client.Stop(); } } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn silence_fills_the_gaps_and_two_sources_add_up() {
        let mut m = Mix::default();
        m.push(0, 2000, &[100, -100, 100, -100]);
        m.push(1, 2001, &[30000, 30000]);
        let out = m.take(2003);
        assert_eq!(2003 * 2, out.len());
        assert!(out[..4000].iter().all(|&s| s == 0));
        assert_eq!(&out[4000..4002], &[100, -100]);
        // source 1 follows nothing yet, so it lands where it says
        assert_eq!(&out[4002..], &[30100, 29900, 0, 0]);
    }
    #[test] fn jitter_is_closed_up_and_late_sound_is_cut() {
        let mut m = Mix::default();
        m.push(0, 0, &[1; 20]);
        m.push(0, 13, &[2; 20]);
        assert_eq!([[1i16; 20], [2; 20]].concat(), m.take(20));
        m.push(1, 15, &[9; 20]);
        assert_eq!(vec![9; 10], m.take(25));
        m.push(1, i64::MAX / 4, &[9; 2]);
        assert_eq!(vec![0; 2], m.take(26));
    }
    #[test] fn loud_is_clipped() {
        let mut m = Mix::default();
        m.push(0, 0, &[30000, -30000]);
        m.push(1, 0, &[30000, -30000]);
        assert_eq!(vec![i16::MAX, i16::MIN], m.take(1));
    }
}
