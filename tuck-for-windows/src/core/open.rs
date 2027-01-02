//! Running apps that are not pinned, without Windows: which windows count, and in which order their apps stand.

/// What Windows says of a window.
#[derive(Clone, Copy, Debug, Default)]
pub struct Facts { pub visible: bool, pub owned: bool, pub tool: bool, pub app_window: bool, pub no_activate: bool, /** not on this screen: another desktop, a closed Store app */ pub cloaked: bool, pub small: bool, pub titled: bool, /** the program asked the taskbar to leave it out */ pub dropped: bool }

/// The taskbar's own rule: a window that says it is an app's, or one of nobody's that is no tool and can be in front.
pub fn counts(f: Facts) -> bool {
    f.visible && !f.dropped && (!f.cloaked || f.small) && (f.app_window || !f.owned && !f.tool && !f.no_activate && f.titled)
}

/// Apps in the order they were opened.
#[derive(Default)]
pub struct Order(Vec<String>);
impl Order {
    /// `now`: every app with a window, and when its program started, which orders those that are first seen together.
    pub fn update(&mut self, now: &[(String, u64)]) -> &[String] {
        self.0.retain(|k| now.iter().any(|n| n.0 == *k));
        let mut new: Vec<&(String, u64)> = now.iter().filter(|n| !self.0.contains(&n.0)).collect();
        new.sort_by_key(|n| n.1);
        for n in new { if !self.0.contains(&n.0) { self.0.push(n.0.clone()); } }
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn as_the_taskbar_counts() {
        let w = Facts { visible: true, titled: true, ..Default::default() };
        assert!(counts(w));
        for no in [Facts { visible: false, ..w }, Facts { owned: true, ..w }, Facts { tool: true, ..w }, Facts { no_activate: true, ..w }, Facts { cloaked: true, ..w }, Facts { titled: false, ..w }, Facts { dropped: true, ..w }] { assert!(!counts(no), "{no:?}"); }
        for yes in [Facts { owned: true, app_window: true, ..w }, Facts { tool: true, app_window: true, ..w }, Facts { titled: false, app_window: true, ..w }, Facts { cloaked: true, small: true, ..w }] { assert!(counts(yes), "{yes:?}"); }
    }
    #[test] fn in_the_order_opened_and_gone_when_closed() {
        let l = |v: &[(&str, u64)]| v.iter().map(|x| (x.0.to_string(), x.1)).collect::<Vec<_>>();
        let mut o = Order::default();
        assert_eq!(o.update(&l(&[("b", 2), ("a", 1)])), ["a", "b"]);
        assert_eq!(o.update(&l(&[("z", 0), ("b", 2), ("a", 1)])), ["a", "b", "z"], "a late window of an old program goes last");
        assert_eq!(o.update(&l(&[("z", 0), ("a", 1)])), ["a", "z"]);
        assert_eq!(o.update(&l(&[("b", 2), ("z", 0), ("a", 1)])), ["a", "z", "b"]);
    }
}
