// SPDX-License-Identifier: GPL-3.0-or-later
//! Fallback when the expanded item does not fit: macOS hides a status item that has no
//! room in the menu bar (measured: the visible bit of the item window's occlusion state
//! clears; SPEC "Menu bar display"). battbar then switches the **setting** to Collapsed
//! and says so. It never expands by itself — only the user's Expand does.
//!
//! A full-screen app (a video, a game) or "automatically hide the menu bar" hides the
//! **whole** menu bar: the item is not visible then either, but that says nothing about
//! space. The item's window then lies above the top edge of its screen (measured:
//! y = screen top while hidden, in the menu bar band when shown or hidden for lack of
//! space; DISCOVERY "Full-screen apps"), so the app reports [`Seen::MenuBarHidden`] and
//! the guard waits until the menu bar is back.
//!
//! Event-driven, no polling: the app feeds in occlusion notifications of the item's
//! window and content/screen changes, and keeps at most **one one-shot timer**, as each
//! call tells it ([`Timer`]). When the item is shown and settled there is no timer.
//! Plain logic over times, so it is tested without AppKit.

use std::time::{Duration, Instant};

/// After the island's content, the screens or the mode change, a hidden state does not
/// count for this long (macOS places a new or resized item within ~0.5 s and reports it
/// hidden until then).
pub const SETTLE: Duration = Duration::from_secs(1);
/// How long the item must stay hidden (continuously, after settling) to collapse.
pub const HIDDEN_FOR: Duration = Duration::from_secs(1);

/// What the app sees of the item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    /// Visible in the menu bar.
    Shown,
    /// Not visible while the menu bar is shown: no room for it.
    Hidden,
    /// The whole menu bar is hidden (full-screen app, auto-hide): nothing to judge.
    MenuBarHidden,
}

/// A rectangle in screen coordinates (points, origin bottom left, like AppKit).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The menu bar is at most this tall (37–38 pt with a notch, 24–30 pt without).
const MENU_BAR_MAX: f64 = 60.0;

/// Whether the item's window sits in the menu bar band at the top of a screen — i.e.
/// the menu bar is shown. When macOS hides the menu bar, the window moves above the
/// screen's top edge (or gets zero height). The screens it overlaps horizontally count;
/// if it overlaps none (an item without room can be pushed sideways off every screen),
/// any screen does.
pub fn in_menu_bar(item: Rect, screens: &[Rect]) -> bool {
    if item.h <= 0.0 {
        return false;
    }
    let top = item.y + item.h;
    let in_band = |s: &&Rect| {
        let screen_top = s.y + s.h;
        top <= screen_top + 0.5 && top >= screen_top - MENU_BAR_MAX
    };
    let overlapping: Vec<&Rect> = screens.iter().filter(|s| item.x < s.x + s.w && item.x + item.w > s.x).collect();
    if overlapping.is_empty() {
        screens.iter().any(|s| in_band(&s))
    } else {
        overlapping.iter().any(in_band)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Hidden for long enough: switch to Collapsed and notify.
    Collapse,
    /// Shown after settling: the last Expand worked.
    Fits,
}

/// What to do with the one-shot timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// Leave it as it is (none, or the one already set).
    Keep,
    /// Remove it.
    Cancel,
    /// (Re)set it to fire once at this time; then call [`OverflowGuard::fire`].
    At(Instant),
}

#[derive(Debug, Default)]
pub struct OverflowGuard {
    /// Watching: set by `changed`, cleared by a collapse or `disarm`.
    armed: bool,
    settled_at: Option<Instant>,
    hidden_since: Option<Instant>,
}

impl OverflowGuard {
    /// The island's content (its size), the screens or the mode changed to Expanded:
    /// start over, and check once when it has settled.
    pub fn changed(&mut self, now: Instant) -> Timer {
        self.armed = true;
        self.settled_at = Some(now + SETTLE);
        self.hidden_since = None;
        Timer::At(now + SETTLE)
    }

    /// Collapsed (by the user or the fallback): nothing to watch.
    pub fn disarm(&mut self) -> Timer {
        self.armed = false;
        self.hidden_since = None;
        Timer::Cancel
    }

    fn due(&self, hidden_since: Instant) -> Instant {
        hidden_since.max(self.settled_at.unwrap_or(hidden_since)) + HIDDEN_FOR
    }

    /// The item window's occlusion state changed, or it moved, or the active space
    /// changed (the menu bar may be back while the item stays hidden).
    pub fn occlusion(&mut self, now: Instant, seen: Seen) -> (Option<Outcome>, Timer) {
        if !self.armed {
            return (None, Timer::Keep);
        }
        let settled = self.settled_at.is_none_or(|s| now >= s);
        if seen == Seen::MenuBarHidden {
            // Hidden with the whole menu bar: not "no room". Start over when it is back.
            self.hidden_since = None;
            return (None, if settled { Timer::Cancel } else { Timer::Keep });
        }
        if seen == Seen::Shown {
            self.hidden_since = None;
            if settled {
                return (Some(Outcome::Fits), Timer::Cancel);
            }
            // The settle check is still set (from `changed`).
            return (None, Timer::Keep);
        }
        let since = *self.hidden_since.get_or_insert(now);
        (None, Timer::At(self.due(since)))
    }

    /// The one-shot timer fired; `seen` is the item's state now.
    pub fn fire(&mut self, now: Instant, seen: Seen) -> (Option<Outcome>, Timer) {
        if !self.armed {
            return (None, Timer::Cancel);
        }
        if let Some(s) = self.settled_at.filter(|s| now < *s) {
            return (None, Timer::At(s));
        }
        if seen == Seen::MenuBarHidden {
            self.hidden_since = None;
            return (None, Timer::Cancel);
        }
        if seen == Seen::Shown {
            self.hidden_since = None;
            return (Some(Outcome::Fits), Timer::Cancel);
        }
        let since = *self.hidden_since.get_or_insert(now);
        let due = self.due(since);
        if now >= due {
            // Nothing more until the user expands again (a new `changed`).
            self.armed = false;
            self.hidden_since = None;
            return (Some(Outcome::Collapse), Timer::Cancel);
        }
        (None, Timer::At(due))
    }
}

/// How battbar tells that macOS hid the expanded item for lack of room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detection {
    /// macOS 26 and older: the occlusion visible bit clears (with [`OverflowGuard`]).
    Occlusion,
    /// macOS 27 and later: the occlusion bit stays set; a 1-pt change of the item's
    /// width shows it instead ([`judge_nudge`]; DISCOVERY "macOS 27: can an app tell").
    Geometry,
}

pub fn detection(macos_major: isize) -> Detection {
    if macos_major <= 26 {
        Detection::Occlusion
    } else {
        Detection::Geometry
    }
}

/// What a width change of battbar's own item says (macOS 27).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edges {
    /// The right edge stayed (at the neighbouring item): it fits.
    Fits,
    /// The left edge stayed while the width changed: macOS hid it, the window grows
    /// over the neighbours instead of to the left.
    Hidden,
    /// Neither (something else moved at the same time) or no width change: no verdict.
    Unknown,
}

/// Compare the item window's frame before and after battbar changed the item's width.
/// Measured on macOS 27.2.1: fitting 400 → 401 pt keeps the right edge (1714), hidden
/// 1500 → 1501 pt keeps the left edge (898), both within 0.1 s.
pub fn judge_nudge(before: Rect, after: Rect) -> Edges {
    const EPS: f64 = 0.5;
    if (after.w - before.w).abs() < EPS {
        return Edges::Unknown;
    }
    let right_kept = ((after.x + after.w) - (before.x + before.w)).abs() < EPS;
    let left_kept = (after.x - before.x).abs() < EPS;
    match (right_kept, left_kept) {
        (true, false) => Edges::Fits,
        (false, true) => Edges::Hidden,
        _ => Edges::Unknown,
    }
}

/// What re-opening the running battbar (Spotlight, Applications, `open -a battbar`) did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reopen {
    /// It was Expanded (and perhaps hidden by macOS for lack of room): now Collapsed.
    Collapsed,
    /// Already Collapsed: nothing to change.
    AlreadyCollapsed,
}

/// Re-opening battbar while it runs is the way out when its expanded item does not fit
/// and macOS hides it: switch to Collapsed (one icon), with the same note in the menu
/// as the automatic fallback.
pub fn reopen(settings: &mut battbar_core::Settings) -> Reopen {
    if settings.display_mode() == battbar_core::DisplayMode::Collapsed {
        return Reopen::AlreadyCollapsed;
    }
    settings.display_mode = Some(battbar_core::DisplayMode::Collapsed);
    settings.collapsed_for_space = true;
    Reopen::Collapsed
}

/// A nudge there and back: the item drawn 1 pt wider (`grown`), then back (`restored`).
/// Each step must change the width by 1 pt and both must agree; anything else (another
/// item resizing next to battbar at the same moment, e.g. a menu bar meter, or battbar's
/// own content changing) gives no verdict. A neighbour shrinking by 1 pt exactly while
/// battbar grows would look like "left edge kept" once, not on the way back too.
pub fn judge_round_trip(before: Rect, grown: Rect, restored: Rect) -> Edges {
    let one = |a: Rect, b: Rect| ((b.w - a.w).abs() - 1.0).abs() < 0.5;
    if !one(before, grown) || !one(grown, restored) {
        return Edges::Unknown;
    }
    match (judge_nudge(before, grown), judge_nudge(grown, restored)) {
        (a, b) if a == b => a,
        _ => Edges::Unknown,
    }
}

/// "Hidden" collapses only when this many checks in a row (2 s apart) say so.
pub const HIDDEN_CHECKS: u32 = 2;

#[cfg(test)]
mod tests {
    use super::*;
    use battbar_core::{DisplayMode, Settings};

    /// The app around the guard (mirrors `App::overflow_*`): one one-shot timer,
    /// occlusion events, the setting and notifications. Time in ms from `t0`.
    struct Sim {
        settings: Settings,
        guard: OverflowGuard,
        timer: Option<Instant>,
        /// Timers set (each one fires at most once).
        timers_set: u32,
        fired: u32,
        seen: Seen,
        notifications: u32,
        t0: Instant,
    }

    impl Sim {
        /// Expanded, the item just created (macOS reports it hidden until placed).
        fn new() -> Self {
            let t0 = Instant::now();
            let mut s = Sim {
                settings: Settings {
                    display_mode: Some(DisplayMode::Expanded),
                    ..Default::default()
                },
                guard: OverflowGuard::default(),
                timer: None,
                timers_set: 0,
                fired: 0,
                seen: Seen::Hidden,
                notifications: 0,
                t0,
            };
            let t = s.guard.changed(t0);
            s.apply(None, t);
            s
        }
        fn at(&self, ms: u64) -> Instant {
            self.t0 + Duration::from_millis(ms)
        }
        fn apply(&mut self, outcome: Option<Outcome>, timer: Timer) {
            match timer {
                Timer::Keep => {}
                Timer::Cancel => self.timer = None,
                Timer::At(t) => {
                    self.timer = Some(t);
                    self.timers_set += 1;
                }
            }
            match outcome {
                Some(Outcome::Collapse) => {
                    self.settings.display_mode = Some(DisplayMode::Collapsed);
                    self.settings.collapsed_for_space = true;
                    self.notifications += 1;
                    let t = self.guard.disarm();
                    self.apply(None, t);
                }
                Some(Outcome::Fits) => self.settings.collapsed_for_space = false,
                None => {}
            }
        }
        /// Let time pass to `ms`, firing the timer when it is due.
        fn advance(&mut self, ms: u64) {
            while let Some(t) = self.timer.filter(|t| *t <= self.at(ms)) {
                self.timer = None;
                self.fired += 1;
                let (o, timer) = self.guard.fire(t, self.seen);
                self.apply(o, timer);
            }
        }
        /// macOS shows or hides the item at `ms` (occlusion notification), with the
        /// menu bar shown.
        fn occlusion(&mut self, ms: u64, visible: bool) {
            self.seen_at(ms, if visible { Seen::Shown } else { Seen::Hidden });
        }
        /// What the app sees at `ms` (occlusion, move or space-change notification).
        fn seen_at(&mut self, ms: u64, seen: Seen) {
            self.advance(ms);
            self.seen = seen;
            if self.settings.display_mode() == DisplayMode::Expanded {
                let (o, t) = self.guard.occlusion(self.at(ms), seen);
                self.apply(o, t);
            }
        }
        fn user_expands(&mut self, ms: u64) {
            self.advance(ms);
            self.settings.display_mode = Some(DisplayMode::Expanded);
            let t = self.guard.changed(self.at(ms));
            self.apply(None, t);
        }
        fn mode(&self) -> DisplayMode {
            self.settings.display_mode()
        }
    }

    #[test]
    fn hidden_for_a_second_collapses_and_notifies() {
        let mut s = Sim::new();
        s.occlusion(400, true); // placed
        s.advance(1000); // settle check: shown -> Fits, no timer left
        assert_eq!(s.timer, None);
        // Chrome comes to the front: hidden from 5000 ms on.
        s.occlusion(5000, false);
        s.advance(5900);
        assert_eq!(s.mode(), DisplayMode::Expanded, "0.9 s hidden is not enough");
        s.advance(6000);
        assert_eq!(s.mode(), DisplayMode::Collapsed);
        assert!(s.settings.collapsed_for_space);
        assert_eq!(s.notifications, 1);
        assert_eq!(s.timer, None);
    }

    #[test]
    fn shown_again_before_a_second_cancels() {
        let mut s = Sim::new();
        s.occlusion(400, true);
        s.occlusion(5000, false);
        s.occlusion(5600, true); // Finder in front again
        assert_eq!(s.timer, None, "the one-shot timer is cancelled");
        s.advance(60_000);
        assert_eq!(s.mode(), DisplayMode::Expanded);
        assert_eq!(s.notifications, 0);
    }

    #[test]
    fn initial_placement_does_not_collapse() {
        // macOS reports a new item hidden until it is placed (~0.5 s).
        let mut s = Sim::new();
        s.occlusion(0, false);
        s.occlusion(500, true);
        s.advance(10_000);
        assert_eq!(s.mode(), DisplayMode::Expanded);
        // The same after a content change (a device appears, the item grows).
        let t = s.guard.changed(s.at(20_000));
        s.apply(None, t);
        s.occlusion(20_100, false);
        s.occlusion(20_600, true);
        s.advance(30_000);
        assert_eq!(s.mode(), DisplayMode::Expanded);
        assert_eq!(s.notifications, 0);
    }

    #[test]
    fn hidden_from_the_start_collapses_after_settling() {
        // No occlusion notification at all (hidden from creation): the settle check
        // finds it hidden and checks again one second later.
        let mut s = Sim::new();
        s.advance(1900);
        assert_eq!(s.mode(), DisplayMode::Expanded, "settle 1 s + hidden 1 s");
        s.advance(2000);
        assert_eq!(s.mode(), DisplayMode::Collapsed);
        assert_eq!(s.notifications, 1);
        // Hidden before settling counts only from the end of settling.
        let mut s = Sim::new();
        s.occlusion(100, false);
        s.advance(1900);
        assert_eq!(s.mode(), DisplayMode::Expanded);
        s.advance(2000);
        assert_eq!(s.mode(), DisplayMode::Collapsed);
    }

    #[test]
    fn no_repeating_timers_when_calm_or_collapsed() {
        // Calm Expanded: shown and settled -> no timer, nothing fires for a minute.
        let mut s = Sim::new();
        s.occlusion(300, true);
        s.advance(1000);
        let (set, fired) = (s.timers_set, s.fired);
        assert_eq!(s.timer, None);
        s.advance(60_000);
        assert_eq!((s.timers_set, s.fired), (set, fired), "calm Expanded: no timers");
        // Collapsed by the fallback: events and time change nothing.
        s.occlusion(61_000, false);
        s.advance(63_000);
        assert_eq!(s.mode(), DisplayMode::Collapsed);
        let (set, fired) = (s.timers_set, s.fired);
        for ms in (64_000..120_000).step_by(700) {
            s.occlusion(ms, ms % 1400 == 0);
        }
        s.advance(180_000);
        assert_eq!(s.timer, None);
        assert_eq!((s.timers_set, s.fired), (set, fired), "Collapsed: no timers");
        // A disarmed guard asks for no timer, whatever happens.
        let mut g = OverflowGuard::default();
        let t = Instant::now();
        assert_eq!(g.occlusion(t, Seen::Hidden), (None, Timer::Keep));
        assert_eq!(g.fire(t, Seen::Hidden), (None, Timer::Cancel));
    }

    #[test]
    fn a_hidden_spell_sets_one_timer_and_it_fires_once() {
        let mut s = Sim::new();
        s.occlusion(300, true);
        s.advance(1000);
        let (set, fired) = (s.timers_set, s.fired);
        s.occlusion(5000, false);
        s.advance(6000);
        assert_eq!((s.timers_set - set, s.fired - fired), (1, 1));
    }

    #[test]
    fn nothing_expands_by_itself_after_the_fallback() {
        let mut s = Sim::new();
        s.advance(2000);
        assert_eq!(s.mode(), DisplayMode::Collapsed);
        // Room again (Finder in front), shown/hidden many times, a long time passes.
        for ms in (2500..=60_000).step_by(500) {
            s.occlusion(ms, ms % 1000 == 0);
        }
        s.advance(600_000);
        assert_eq!(s.mode(), DisplayMode::Collapsed);
        assert!(s.settings.collapsed_for_space, "the note stays until an Expand that fits");
        assert_eq!(s.notifications, 1);
    }

    #[test]
    fn expanding_again_without_room_collapses_again() {
        let mut s = Sim::new();
        s.advance(2000);
        assert_eq!(s.notifications, 1);
        s.user_expands(10_000);
        s.occlusion(10_300, false);
        s.advance(12_000);
        assert_eq!(s.mode(), DisplayMode::Collapsed);
        assert_eq!(s.notifications, 2, "a new notification every time");
        // Expand once there is room: the note goes away.
        s.user_expands(20_000);
        s.occlusion(20_400, true);
        s.advance(21_000);
        assert_eq!(s.mode(), DisplayMode::Expanded);
        assert!(!s.settings.collapsed_for_space);
        assert_eq!(s.timer, None);
        // Still watching: a later overflow collapses again.
        s.occlusion(30_000, false);
        s.advance(31_000);
        assert_eq!(s.mode(), DisplayMode::Collapsed);
        assert_eq!(s.notifications, 3);
    }

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    /// Frames measured with `--probe-menu-bar` on the reference Mac (two displays:
    /// 2560×1440 at the origin, 1920×1080 to its right at y = 229).
    #[test]
    fn menu_bar_band_from_measured_frames() {
        let screens = [rect(0.0, 0.0, 2560.0, 1440.0), rect(2560.0, 229.0, 1920.0, 1080.0)];
        // Shown (or hidden for lack of space) in the menu bar of either display.
        assert!(in_menu_bar(rect(1539.0, 1410.0, 136.0, 30.0), &screens));
        assert!(in_menu_bar(rect(3459.0, 1279.0, 136.0, 30.0), &screens));
        // Too wide to fit (2416 pt): hidden in the menu bar band, partly off its display.
        assert!(in_menu_bar(rect(1179.0, 1279.0, 2416.0, 30.0), &screens));
        // Full-screen video: the menu bar slid up, the window lies above the top edge.
        assert!(!in_menu_bar(rect(1539.0, 1440.0, 136.0, 30.0), &screens));
        assert!(
            !in_menu_bar(rect(1539.0, 1440.0, 136.0, 0.0), &screens),
            "zero height while sliding"
        );
        // A display placed above the main one: still above the main one's menu bar, and
        // nowhere near the top of the upper display.
        let stacked = [rect(0.0, 0.0, 2560.0, 1440.0), rect(0.0, 1440.0, 2560.0, 1440.0)];
        assert!(!in_menu_bar(rect(1539.0, 1440.0, 136.0, 30.0), &stacked));
        assert!(in_menu_bar(rect(1539.0, 2850.0, 136.0, 30.0), &stacked));
        // Side by side with different tops (the right one 30 pt higher): full screen on
        // the left puts the window at the right one's menu bar height, but not above it.
        let uneven = [rect(0.0, 0.0, 2560.0, 1440.0), rect(2560.0, 0.0, 2560.0, 1470.0)];
        assert!(!in_menu_bar(rect(1539.0, 1440.0, 136.0, 30.0), &uneven));
        // Without room, pushed sideways off every screen but still at menu bar height.
        assert!(in_menu_bar(rect(-400.0, 1410.0, 136.0, 30.0), &screens));
    }

    /// A full-screen app hides the whole menu bar for minutes: no collapse, no
    /// notification; back on the desktop with the item shown, nothing happened.
    #[test]
    fn full_screen_app_does_not_collapse() {
        let mut s = Sim::new();
        s.occlusion(400, true);
        s.advance(5_000);
        // A video goes full screen: the item is hidden first while the menu bar slides
        // up (still in the band), then the window is above the screen.
        s.occlusion(10_000, false);
        s.seen_at(10_400, Seen::MenuBarHidden);
        s.advance(600_000);
        assert_eq!(s.mode(), DisplayMode::Expanded);
        assert_eq!(s.notifications, 0);
        assert_eq!(s.timer, None, "no timer while the menu bar is hidden");
        // Back: the item is shown again.
        s.occlusion(600_500, true);
        s.advance(700_000);
        assert_eq!(s.mode(), DisplayMode::Expanded);
        assert_eq!(s.notifications, 0);
    }

    /// Even when the timer fires during the slide (no move notification in time), the
    /// state at that moment decides.
    #[test]
    fn timer_during_full_screen_does_not_collapse() {
        let mut s = Sim::new();
        s.occlusion(400, true);
        s.occlusion(10_000, false);
        s.seen = Seen::MenuBarHidden; // moved, without a notification
        s.advance(20_000);
        assert_eq!(s.mode(), DisplayMode::Expanded);
        assert_eq!(s.notifications, 0);
    }

    /// Leaving a full-screen app to a desktop where the item really has no room: the
    /// item was hidden all along (no occlusion change), but the move or space change
    /// says the menu bar is back, and the usual 1 s rule applies.
    #[test]
    fn no_room_after_leaving_full_screen_still_collapses() {
        let mut s = Sim::new();
        s.occlusion(400, true);
        s.occlusion(10_000, false);
        s.seen_at(10_400, Seen::MenuBarHidden);
        s.advance(60_000);
        s.seen_at(60_000, Seen::Hidden); // back in the band, still hidden
        s.advance(60_900);
        assert_eq!(s.mode(), DisplayMode::Expanded, "not before 1 s");
        s.advance(61_100);
        assert_eq!(s.mode(), DisplayMode::Collapsed);
        assert_eq!(s.notifications, 1);
    }

    #[test]
    fn occlusion_up_to_macos_26_geometry_from_27() {
        assert_eq!(detection(14), Detection::Occlusion);
        assert_eq!(detection(26), Detection::Occlusion);
        assert_eq!(detection(27), Detection::Geometry);
        assert_eq!(detection(28), Detection::Geometry);
    }

    /// Frames measured with `--probe-menu-bar --nudge` on macOS 27.2.1 (Claude in front,
    /// the item fits up to 1200 pt).
    #[test]
    fn a_one_point_nudge_tells_fits_from_hidden() {
        let fits_before = rect(1298.0, 1410.0, 416.0, 30.0);
        let fits_after = rect(1297.0, 1410.0, 417.0, 30.0);
        assert_eq!(judge_nudge(fits_before, fits_after), Edges::Fits);
        let wide_before = rect(898.0, 1410.0, 816.0, 30.0);
        let wide_after = rect(897.0, 1410.0, 817.0, 30.0);
        assert_eq!(judge_nudge(wide_before, wide_after), Edges::Fits);
        let hidden_before = rect(898.0, 1410.0, 1516.0, 30.0);
        let hidden_after = rect(898.0, 1410.0, 1517.0, 30.0);
        assert_eq!(judge_nudge(hidden_before, hidden_after), Edges::Hidden);
        // Expanding from the collapsed icon (34 pt) into no room: the window keeps the
        // icon's left edge and runs off to the right (the 2588-pt development build).
        assert_eq!(
            judge_nudge(rect(1720.0, 1410.0, 34.0, 30.0), rect(1720.0, 1410.0, 2588.0, 30.0)),
            Edges::Hidden
        );
        // Expanding into room: the right edge stays (rc.2: 34 → 190 pt at 2172).
        assert_eq!(
            judge_nudge(rect(2138.0, 1410.0, 34.0, 30.0), rect(1982.0, 1410.0, 190.0, 30.0)),
            Edges::Fits
        );
        // Something else moved at the same time, or no width change: no verdict.
        assert_eq!(judge_nudge(fits_before, rect(1300.0, 1410.0, 417.0, 30.0)), Edges::Unknown);
        assert_eq!(judge_nudge(fits_before, fits_before), Edges::Unknown);
    }

    /// Re-opening the running app collapses an expanded island (the way out when macOS
    /// hides it), once; a collapsed one stays as it is.
    #[test]
    fn reopening_collapses_once() {
        let mut s = Settings {
            display_mode: Some(DisplayMode::Expanded),
            ..Default::default()
        };
        assert_eq!(reopen(&mut s), Reopen::Collapsed);
        assert_eq!(s.display_mode(), DisplayMode::Collapsed);
        assert!(s.collapsed_for_space, "the menu says why");
        assert_eq!(reopen(&mut s), Reopen::AlreadyCollapsed);
        assert_eq!(s.display_mode(), DisplayMode::Collapsed);
        // A new installation starts collapsed: re-opening changes nothing.
        let mut fresh = Settings::default();
        assert_eq!(reopen(&mut fresh), Reopen::AlreadyCollapsed);
        assert!(!fresh.collapsed_for_space);
    }

    /// The round trip ignores a neighbour resizing during one step (meters such as CPU
    /// or network speed change their width all the time, more so after waking).
    #[test]
    fn round_trip_needs_both_steps_to_agree() {
        // Fits: right edge kept both ways.
        let fits = [
            rect(1298.0, 1410.0, 416.0, 30.0),
            rect(1297.0, 1410.0, 417.0, 30.0),
            rect(1298.0, 1410.0, 416.0, 30.0),
        ];
        assert_eq!(judge_round_trip(fits[0], fits[1], fits[2]), Edges::Fits);
        // Hidden: left edge kept both ways.
        let hidden = [
            rect(898.0, 1410.0, 1516.0, 30.0),
            rect(898.0, 1410.0, 1517.0, 30.0),
            rect(898.0, 1410.0, 1516.0, 30.0),
        ];
        assert_eq!(judge_round_trip(hidden[0], hidden[1], hidden[2]), Edges::Hidden);
        // An item that fits; the neighbour on the right shrinks by 1 pt exactly while
        // battbar grows: the left edge stays on the way there ("hidden" for a single
        // nudge), the right edge on the way back. No verdict.
        let before = rect(1597.0, 1410.0, 186.0, 30.0);
        let grown = rect(1597.0, 1410.0, 187.0, 30.0);
        let restored = rect(1598.0, 1410.0, 186.0, 30.0);
        assert_eq!(judge_nudge(before, grown), Edges::Hidden, "a single nudge is fooled");
        assert_eq!(judge_round_trip(before, grown, restored), Edges::Unknown);
        // battbar's own content changed during the check (measured after waking:
        // 189 -> 187 pt instead of +1): no verdict.
        assert_eq!(
            judge_round_trip(
                rect(1578.0, 1410.0, 189.0, 30.0),
                rect(1580.0, 1410.0, 187.0, 30.0),
                rect(1581.0, 1410.0, 186.0, 30.0)
            ),
            Edges::Unknown
        );
    }
}
