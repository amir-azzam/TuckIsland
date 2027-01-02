//! Sound to bars that move with the beat. Ported from Atoll (MIT), see THIRD-PARTY-NOTICES.md.

pub const SIZE: usize = 2048;
pub const BANDS: usize = 48;

pub fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && im.len() == n);
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 { j ^= bit; bit >>= 1; }
        j ^= bit;
        if i < j { re.swap(i, j); im.swap(i, j); }
    }
    let mut len = 2;
    while len <= n {
        let (wi, wr) = (-std::f32::consts::TAU / len as f32).sin_cos();
        for i in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for a in i..i + len / 2 {
                let b = a + len / 2;
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr; im[b] = im[a] - ti;
                re[a] += tr; im[a] += ti;
                (cr, ci) = (cr * wr - ci * wi, cr * wi + ci * wr);
            }
        }
        len <<= 1;
    }
}

/// Band edges in bins, evenly spaced on a log scale; every band is at least one bin wide.
pub fn band_edges(rate: u32) -> [usize; BANDS + 1] {
    let (lo, hi) = (30.0f64, 16000.0f64);
    let bin = rate as f64 / SIZE as f64;
    let max = SIZE / 2 - 1;
    let mut e = [0; BANDS + 1];
    for i in 0..=BANDS {
        let hz = lo * (hi / lo).powf(i as f64 / BANDS as f64);
        e[i] = ((hz / bin).round() as usize).clamp(1, max);
        if i > 0 && e[i] <= e[i - 1] { e[i] = max.min(e[i - 1] + 1); }
    }
    e
}

/// Loudness of each band, 0 (-70 dB) to 1 (0 dB), of the newest `SIZE` mono samples.
pub fn bands(samples: &[f32], edges: &[usize; BANDS + 1]) -> [f32; BANDS] {
    let mut re = vec![0.0; SIZE];
    let mut im = vec![0.0; SIZE];
    for (i, s) in samples.iter().take(SIZE).enumerate() {
        re[i] = s * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (SIZE - 1) as f32).cos());
    }
    fft(&mut re, &mut im);
    std::array::from_fn(|b| {
        let best = (edges[b]..edges[b + 1].max(edges[b] + 1)).map(|k| re[k] * re[k] + im[k] * im[k]).fold(0.0, f32::max);
        let mag = best.sqrt() * 4.0 / SIZE as f32;
        ((20.0 * mag.max(1e-9).log10() + 70.0) / 70.0).clamp(0.0, 1.0)
    })
}

/// Four bars, bass on the left. Each measures the sound against its own last few seconds, so quiet songs move too.
#[derive(Clone, Debug)]
pub struct Beat { floor: [f32; 4], ceiling: [f32; 4], pub levels: [f32; 4], pub bass: f32 }

impl Default for Beat { fn default() -> Self { Self { floor: [1.0; 4], ceiling: [0.0; 4], levels: [0.0; 4], bass: 0.0 } } }

impl Beat {
    /// One look at the bands, about 30 a second.
    pub fn step(&mut self, bands: &[f32; BANDS]) {
        const PARTS: [(usize, usize); 4] = [(0, 8), (8, 21), (21, 34), (34, 48)];
        let mut hit = 0.0;
        for (i, (from, to)) in PARTS.into_iter().enumerate() {
            let v = bands[from..to].iter().copied().fold(0.0, f32::max);
            self.ceiling[i] = v.max(self.ceiling[i] - 0.004);
            self.floor[i] = if v < self.floor[i] { v } else { self.floor[i] + (v - self.floor[i]) * 0.02 };
            let range = (self.ceiling[i] - self.floor[i]).max(0.1);
            let t = ((v - self.floor[i]) / range).clamp(0.0, 1.0).powi(2);
            self.levels[i] += (t - self.levels[i]) * if t > self.levels[i] { 0.75 } else { 0.22 };
            if i == 0 { hit = t; }
        }
        self.bass += (hit - self.bass) * if hit > self.bass { 0.8 } else { 0.2 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sine(hz: f32, amp: f32) -> Vec<f32> { (0..SIZE).map(|i| amp * (std::f32::consts::TAU * hz * i as f32 / 48000.0).sin()).collect() }
    #[test] fn a_tone_lands_in_its_own_band() {
        let e = band_edges(48000);
        let b = bands(&sine(1000.0, 1.0), &e);
        let top = (0..BANDS).max_by(|a, c| b[*a].total_cmp(&b[*c])).unwrap();
        let bin = (1000.0f32 * SIZE as f32 / 48000.0).round() as usize;
        assert!((e[top]..=e[top + 1]).contains(&bin), "band {top}");
        assert!(b[top] > 0.95);
    }
    #[test] fn silence_is_zero() { assert!(bands(&vec![0.0; SIZE], &band_edges(48000)).iter().all(|v| *v == 0.0)); }
    #[test] fn edges_always_rise() { for r in [44100, 48000, 96000, 192000] { assert!(band_edges(r).windows(2).all(|w| w[0] < w[1])); } }
    #[test] fn bass_bar_follows_a_quiet_kick() {
        let mut b = Beat::default();
        let (mut hi, mut lo) = (0.0f32, 1.0f32);
        for f in 0..300 {
            let mut x = [0.2; BANDS];
            if f % 15 < 3 { x[..8].fill(0.45); }
            b.step(&x);
            if f > 150 { hi = hi.max(b.levels[0]); lo = lo.min(b.levels[0]); }
        }
        assert!(hi > 0.8 && lo < 0.2, "{hi} {lo}");
        assert!(b.levels[3] < 0.2);
    }
}
