//! One optical size for every app icon, without Windows: what can be seen of an icon is measured, then the picture is
//! scaled and centred to match the others. Colours and shapes stay. Pictures are premultiplied BGRA.
use std::collections::HashMap;

/// A square as large as this part of the canvas looks as large as a circle that fills it.
const EVEN: f32 = 0.886;
/// Fainter than this is shadow and is not measured.
const SEEN: u8 = 40;

/// Windows puts an app that has only small icons as a tiny picture inside a faint box.
pub fn framed(w: u32, h: u32, p: &[u8]) -> bool {
    if w < 48 || w != h { return false; }
    let a = |x: u32, y: u32| p[((y * w + x) * 4 + 3) as usize];
    let clear = |d: u32| (d..w - d).all(|i| a(i, d) == 0 && a(i, w - 1 - d) == 0 && a(d, i) == 0 && a(w - 1 - d, i) == 0);
    let faint = |f: &dyn Fn(u32) -> u8| { let most = (0..6).map(f).max().unwrap_or(0); most > 0 && most < 110 };
    let m = w / 2;
    faint(&|d| a(d, m)) && faint(&|d| a(w - 1 - d, m)) && faint(&|d| a(m, d)) && faint(&|d| a(m, w - 1 - d)) && clear(8) && clear(w / 6)
}

/// The largest real picture: `get` asks Windows for one of a size.
pub fn best(get: impl Fn(u32) -> Option<(u32, u32, Vec<u8>)>) -> Option<(u32, u32, Vec<u8>)> {
    let large = get(256)?;
    if !framed(large.0, large.1, &large.2) { return Some(large); }
    [48, 32].into_iter().filter_map(&get).find(|i| !framed(i.0, i.1, &i.2)).or(Some(large))
}

/// What can be seen: left, top, right, bottom, and the area inside a string stretched around it.
pub fn seen(w: u32, h: u32, p: &[u8]) -> Option<([u32; 4], f32)> {
    let mut edge: Vec<(f32, f32)> = vec![];
    let mut b = [w, h, 0, 0];
    for y in 0..h {
        let on = |x: &u32| p[((y * w + x) * 4 + 3) as usize] > SEEN;
        let Some(l) = (0..w).find(on) else { continue };
        let r = (0..w).rev().find(on).unwrap_or(l) + 1;
        b = [b[0].min(l), b[1].min(y), b[2].max(r), b[3].max(y + 1)];
        for x in [l, r] { edge.push((x as f32, y as f32)); edge.push((x as f32, y as f32 + 1.0)); }
    }
    (b[2] > 0).then(|| (b, hull_area(edge)))
}

fn hull_area(mut p: Vec<(f32, f32)>) -> f32 {
    p.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let turn = |o: (f32, f32), a: (f32, f32), b: (f32, f32)| (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0);
    let mut hull: Vec<(f32, f32)> = vec![];
    for half in 0..2 {
        let from = hull.len();
        for &q in &p {
            while hull.len() >= from + 2 && turn(hull[hull.len() - 2], hull[hull.len() - 1], q) <= 0.0 { hull.pop(); }
            hull.push(q);
        }
        hull.pop();
        if half == 0 { p.reverse(); }
    }
    (0..hull.len()).map(|i| { let (a, b) = (hull[i], hull[(i + 1) % hull.len()]); a.0 * b.1 - b.0 * a.1 }).sum::<f32>().abs() / 2.0
}

/// The icon on a canvas of `n` by `n` pixels, as large to the eye as the others.
pub fn even(w: u32, h: u32, p: &[u8], n: u32) -> Vec<u8> {
    let Some(([l, t, r, b], area)) = seen(w, h, p) else { return vec![0; (n * n * 4) as usize] };
    let scale = (EVEN * n as f32 / area.max(1.0).sqrt()).min(n as f32 / (r - l).max(b - t) as f32);
    let across = shares(w, n, (l + r) as f32 / 2.0, scale);
    let down = shares(h, n, (t + b) as f32 / 2.0, scale);
    let (n, w) = (n as usize, w as usize);
    let mut half = vec![0f32; n * h as usize * 4];
    for y in 0..h as usize {
        for (x, (first, k)) in across.iter().enumerate() {
            for (i, k) in k.iter().enumerate() { for c in 0..4 { half[(y * n + x) * 4 + c] += k * p[(y * w + first + i) * 4 + c] as f32; } }
        }
    }
    let mut out = vec![0u8; n * n * 4];
    for (y, (first, k)) in down.iter().enumerate() {
        for x in 0..n {
            let mut v = [0f32; 4];
            for (i, k) in k.iter().enumerate() { for c in 0..4 { v[c] += k * half[((first + i) * n + x) * 4 + c]; } }
            let a = v[3].clamp(0.0, 255.0).round();
            for c in 0..4 { out[(y * n + x) * 4 + c] = if c == 3 { a as u8 } else { v[c].clamp(0.0, a).round() as u8 }; }
        }
    }
    out
}

/// For each new pixel the old ones it is made of and their weights: Lanczos to make smaller, Catmull-Rom to make larger.
/// What lies outside the old picture is clear.
fn shares(from: u32, to: u32, middle: f32, scale: f32) -> Vec<(usize, Vec<f32>)> {
    let wide = (1.0 / scale).max(1.0);
    let smaller = scale < 1.0;
    let reach = if smaller { 3.0 } else { 2.0 };
    let sinc = |x: f32| if x == 0.0 { 1.0 } else { let x = x * std::f32::consts::PI; x.sin() / x };
    let weight = |x: f32| {
        let x = x.abs();
        if x >= reach { 0.0 }
        else if smaller { sinc(x) * sinc(x / 3.0) }
        else if x < 1.0 { 1.5 * x * x * x - 2.5 * x * x + 1.0 }
        else { -0.5 * x * x * x + 2.5 * x * x - 4.0 * x + 2.0 }
    };
    (0..to).map(|n| {
        let at = middle + (n as f32 + 0.5 - to as f32 / 2.0) / scale - 0.5;
        let (a, b) = ((at - reach * wide).ceil() as i64, (at + reach * wide).floor() as i64);
        let all: f32 = (a..=b).map(|i| weight((i as f32 - at) / wide)).sum();
        let first = a.clamp(0, from as i64);
        (first as usize, (first..(b + 1).clamp(first, from as i64)).map(|i| weight((i as f32 - at) / wide) / all).collect())
    }).collect()
}

/// By app and size; also what could not be had, so it is asked once.
pub struct Cache<T>(HashMap<(String, u32), Option<T>>);
impl<T> Default for Cache<T> { fn default() -> Self { Self(HashMap::new()) } }
/// About 8 MB at 160 pixels.
const MOST: usize = 80;
impl<T: Clone> Cache<T> {
    pub fn get(&mut self, app: &str, size: u32, make: impl FnOnce() -> Option<T>) -> Option<T> {
        let key = (app.to_string(), size);
        if let Some(x) = self.0.get(&key) { return x.clone(); }
        if self.0.len() >= MOST { self.0.clear(); }
        let x = make();
        self.0.insert(key, x.clone());
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn picture(n: u32, on: impl Fn(u32, u32) -> u8) -> Vec<u8> { (0..n * n).flat_map(|i| { let a = on(i % n, i / n); [a, a / 2, 0, a] }).collect() }
    fn size(n: u32, p: &[u8]) -> (u32, u32) { let ([l, t, r, b], _) = seen(n, n, p).unwrap(); (r - l, b - t) }
    fn close(a: u32, b: u32) -> bool { a.abs_diff(b) <= 2 }

    #[test] fn a_square_and_a_circle_look_alike_and_padding_is_gone() {
        for n in [78, 112, 155, 224] {
            let square = even(256, 256, &picture(256, |_, _| 255), n);
            assert!(close(size(n, &square).0, (EVEN * n as f32).round() as u32), "{n}: {:?}", size(n, &square));
            let round = picture(256, |x, y| if (x as f32 - 127.5).hypot(y as f32 - 127.5) <= 80.0 { 255 } else { 0 });
            assert!(close(size(n, &even(256, 256, &round, n)).0, n), "{n}: a padded circle fills the canvas");
            // tall and narrow: stopped by its height, not stretched
            let tall = picture(256, |x, y| if (100..150).contains(&x) && (20..220).contains(&y) { 255 } else { 0 });
            let (w, h) = size(n, &even(256, 256, &tall, n));
            assert!(close(h, n) && close(w, n / 4), "{n}: {w}x{h}");
        }
    }
    #[test] fn centred_and_never_stronger_than_its_alpha() {
        let corner = picture(48, |x, y| if x < 20 && y < 20 { 255 } else { 0 });
        let out = even(48, 48, &corner, 224);
        let ([l, t, r, b], _) = seen(224, 224, &out).unwrap();
        assert!(close(l, 224 - r) && close(t, 224 - b), "{l} {t} {r} {b}");
        assert!(out.chunks_exact(4).all(|p| p[0] <= p[3] && p[1] <= p[3]));
        assert_eq!(even(48, 48, &picture(48, |_, _| 0), 8), vec![0; 256]);
    }
    #[test] fn the_faint_box_is_found_and_passed_over() {
        let boxed = picture(256, |x, y| { let d = x.min(y).min(255 - x).min(255 - y); if (2..5).contains(&d) { 60 } else if (110..146).contains(&x) && (110..146).contains(&y) { 255 } else { 0 } });
        let plain = picture(48, |_, _| 255);
        assert!(framed(256, 256, &boxed) && !framed(48, 48, &plain) && !framed(256, 256, &picture(256, |_, _| 255)));
        let got = best(|s| Some(if s == 256 { (256, 256, boxed.clone()) } else { (48, 48, plain.clone()) })).unwrap();
        assert_eq!(got.0, 48);
    }
    #[test] fn asked_once() {
        let mut c = Cache::default();
        let mut asked = 0;
        for _ in 0..3 { assert_eq!(c.get("a", 1, || { asked += 1; None::<u8> }), None); }
        c.get("a", 2, || { asked += 1; Some(1) });
        assert_eq!(asked, 2);
    }
}
