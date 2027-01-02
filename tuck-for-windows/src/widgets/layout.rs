//! The grid. All in DIPs from the corner of the work area.
use super::{Config, Kind};

pub const CELL: f32 = 20.0;
pub const MARGIN: f32 = 24.0;

fn overlap(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool { a.0 < b.0 + b.2 && b.0 < a.0 + a.2 && a.1 < b.1 + b.3 && b.1 < a.1 + a.3 }

/// The nearest free place on the grid, inside the screen. `taken`: the other widgets.
pub fn snap(at: (f32, f32), size: (f32, f32), screen: (f32, f32), taken: &[(f32, f32, f32, f32)]) -> (f32, f32) {
    let cells = |space: f32, own: f32| ((space - own - 2.0 * MARGIN) / CELL).floor().max(0.0) as i32;
    let (nx, ny) = (cells(screen.0, size.0), cells(screen.1, size.1));
    let near = |v: f32, n: i32| (((v - MARGIN) / CELL).round() as i32).clamp(0, n);
    let (x, y) = (near(at.0, nx), near(at.1, ny));
    let px = |i: i32| MARGIN + i as f32 * CELL;
    // the wanted cell first, then ever wider around it
    let free = (0..=ny).flat_map(|j| (0..=nx).map(move |i| (i, j)))
        .filter(|&(i, j)| !taken.iter().any(|t| overlap((px(i), px(j), size.0, size.1), *t)))
        .min_by_key(|&(i, j)| ((i - x).pow(2) + (j - y).pow(2), j, i));
    let (i, j) = free.unwrap_or((x, y));
    (px(i), px(j))
}

/// Where nothing may lie: under the notch and under the dock, which come and go there.
pub fn kept(screen: (f32, f32)) -> [(f32, f32, f32, f32); 2] { [(screen.0 / 2.0 - 200.0, 0.0, 400.0, 60.0), (screen.0 / 2.0 - 380.0, screen.1 - 150.0, 760.0, 150.0)] }

/// The columns at both sides, as wide as the wide widgets; the small ones stand in pairs. The middle stays his wallpaper's.
const LEFT: &[&[Kind]] = &[&[Kind::Clock], &[Kind::Playing], &[Kind::Habits], &[Kind::Todo], &[Kind::Note], &[Kind::Line]];
const RIGHT: &[&[Kind]] = &[&[Kind::Photos], &[Kind::Moon, Kind::Countdown], &[Kind::Water, Kind::Weather], &[Kind::Prayer], &[Kind::Reading], &[Kind::Pictures]];

/// Where those go that he never moved: one under the other, without holes for what is off.
fn homes(c: &Config, screen: (f32, f32)) -> Vec<(Kind, f32, f32)> {
    let last = MARGIN + ((screen.0 - 2.0 * MARGIN - 228.0) / CELL).floor().max(0.0) * CELL;
    let mut out = vec![];
    for (rows, x0, inward) in [(LEFT, MARGIN, 1.0), (RIGHT, last, -1.0)] {
        let (mut x, mut y) = (x0, MARGIN);
        for row in rows {
            let on: Vec<Kind> = row.iter().copied().filter(|k| c.is_on(*k) && c.place(*k).is_none()).collect();
            let Some(first) = on.first() else { continue };
            let h = first.size().1;
            // full: the next column stands beside it
            if y > MARGIN && y + h > screen.1 - MARGIN { x += inward * 12.0 * CELL; y = MARGIN; }
            for (n, k) in on.iter().enumerate() { out.push((*k, x + n as f32 * 6.0 * CELL, y)); }
            y += h + 12.0;
        }
    }
    out
}

/// Every widget that is on, with its rectangle. None lies on another.
pub fn arrange(c: &Config, screen: (f32, f32)) -> Vec<(Kind, f32, f32, f32, f32)> {
    let mut out: Vec<(Kind, f32, f32, f32, f32)> = vec![];
    let homes = homes(c, screen);
    // those he placed come first: a new one gives way to them
    let mut all: Vec<Kind> = Kind::ALL.into_iter().filter(|k| c.is_on(*k)).collect();
    all.sort_by_key(|k| c.place(*k).is_none());
    for k in all {
        let taken: Vec<_> = out.iter().map(|o| (o.1, o.2, o.3, o.4)).chain(kept(screen)).collect();
        let (x, y) = snap(c.place(k).or_else(|| homes.iter().find(|h| h.0 == k).map(|h| (h.1, h.2))).unwrap_or((MARGIN, MARGIN)), k.size(), screen, &taken);
        out.push((k, x, y, k.size().0, k.size().1));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn snaps_stays_on_the_screen_and_never_overlaps() {
        assert_eq!(snap((31.0, 49.0), (100.0, 100.0), (800.0, 600.0), &[]), (24.0, 44.0));
        let p = snap((5000.0, -50.0), (228.0, 108.0), (1280.0, 720.0), &[]);
        assert!(p.0 + 228.0 <= 1280.0 - MARGIN && p.1 == MARGIN);
        let taken = [(24.0, 24.0, 228.0, 108.0)];
        let q = snap((24.0, 24.0), (228.0, 128.0), (1280.0, 720.0), &taken);
        assert!(!overlap((q.0, q.1, 228.0, 128.0), taken[0]));
    }
    #[test] fn all_fit_apart_and_nothing_under_the_notch_or_the_dock() {
        let mut c = Config { on: Kind::ALL.to_vec(), ..Default::default() };
        // 1920 x 1080 at 100, 125 and 150 %, and with some moved to the middle, where the dock is
        for moved in [false, true] {
            if moved { c.places = vec![(Kind::Clock, 900.0, 10.0), (Kind::Todo, 900.0, 900.0), (Kind::Moon, 500.0, 500.0)]; }
            for screen in [(1920.0, 1080.0), (1920.0, 1032.0), (1536.0, 864.0), (1280.0, 720.0), (1280.0, 672.0)] {
                let a = arrange(&c, screen);
                assert_eq!(a.len(), Kind::ALL.len());
                for (n, p) in a.iter().enumerate() {
                    let r = (p.1, p.2, p.3, p.4);
                    assert!(r.0 >= MARGIN && r.1 >= MARGIN && r.0 + r.2 <= screen.0 - MARGIN && r.1 + r.3 <= screen.1 - MARGIN, "{screen:?} {p:?}");
                    for q in a[n + 1..].iter().map(|q| (q.1, q.2, q.3, q.4)).chain(kept(screen)) { assert!(!overlap(r, q), "{screen:?} {p:?} {q:?}"); }
                }
            }
        }
    }
    #[test] fn on_his_screen_they_stand_in_two_columns_and_close_up_when_one_goes() {
        let mut c = Config { on: Kind::ALL.to_vec(), ..Default::default() };
        let at = |c: &Config, k| arrange(c, (1920.0, 1080.0)).into_iter().find(|a| a.0 == k).map(|a| (a.1, a.2)).unwrap();
        for a in arrange(&c, (1920.0, 1080.0)) { assert!(a.1 + a.3 <= 252.0 || a.1 >= 1664.0, "{a:?}"); }
        let was = at(&c, Kind::Habits);
        c.set_on(Kind::Playing, false);
        assert_eq!(at(&c, Kind::Habits), (was.0, was.1 - 180.0));
        c.set_place(Kind::Habits, 404.0, 404.0);
        assert_eq!(at(&c, Kind::Habits), (404.0, 404.0));
    }
}
