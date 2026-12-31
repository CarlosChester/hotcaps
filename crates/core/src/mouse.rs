//! The mouse, moved from the keyboard. Plain arithmetic: held keys and time go in, pixels come
//! out. No Windows calls, so it can be tested on its own.

use serde::{Deserialize, Serialize};
use std::time::Duration;

/// What a key can do with the mouse.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mouse {
    Up,
    Down,
    Left,
    Right,
    LeftClick,
    RightClick,
    MiddleClick,
    ScrollUp,
    ScrollDown,
    /// Makes everything else slow while it is held.
    Slow,
}

impl Mouse {
    /// Each one with its name in profile files.
    pub const ALL: [(Mouse, &'static str); 10] = [
        (Mouse::Up, "MouseUp"),
        (Mouse::Down, "MouseDown"),
        (Mouse::Left, "MouseLeft"),
        (Mouse::Right, "MouseRight"),
        (Mouse::LeftClick, "LeftClick"),
        (Mouse::RightClick, "RightClick"),
        (Mouse::MiddleClick, "MiddleClick"),
        (Mouse::ScrollUp, "ScrollUp"),
        (Mouse::ScrollDown, "ScrollDown"),
        (Mouse::Slow, "MouseSlow"),
    ];
    pub fn id(self) -> &'static str {
        Mouse::ALL[self as usize].1
    }
    pub fn from_id(id: &str) -> Option<Mouse> {
        Mouse::ALL.into_iter().find(|(_, name)| *name == id).map(|(mouse, _)| mouse)
    }
}

/// How fast holding a key moves the cursor.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
pub enum Speed {
    Slow,
    #[default]
    Normal,
    Fast,
}

/// How far one tap moves the cursor.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
pub enum Step {
    Small,
    #[default]
    Medium,
    Large,
}

/// The user's own choice, so it is in the settings and not in profiles, which people share.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct MouseSettings {
    pub speed: Speed,
    pub step: Step,
}

/// How far to go now: pixels to the right and down, and notches of the wheel upwards.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Move {
    pub x: i32,
    pub y: i32,
    pub wheel: i32,
}

/// A held key waits this long, so a tap is exactly one step. In seconds, like all times here.
const WAIT: f64 = 0.18;
const SCROLL_WAIT: f64 = 0.25;
/// Pixels per second, on a screen at 100%, when gliding starts and when it is at full speed.
const START: f64 = 150.0;
const FULL: f64 = 1500.0;
/// How long it takes to reach full speed.
const RAMP: f64 = 0.9;
const CRAWL: f64 = 70.0;
/// Notches of the wheel per second.
const SCROLL: f64 = 18.0;
const SCROLL_SLOWLY: f64 = 5.0;
/// If the PC was busy or asleep for longer than this, the cursor doesn't make up for it.
const LONGEST: f64 = 0.1;

/// How far a glide has come this long after its key went down. It only depends on the time, so
/// a slow PC, which looks at it less often, moves the cursor just as far.
fn path(age: f64) -> f64 {
    let t = (age - WAIT).max(0.0);
    let ramp = t.min(RAMP);
    START * t + (FULL - START) * (ramp.powi(3) / (3.0 * RAMP * RAMP) + (t - ramp))
}

/// Takes the whole part out of `value`, and leaves the rest for the next time.
fn whole(value: &mut f64) -> i32 {
    let whole = value.trunc();
    *value -= whole;
    whole as i32
}

/// Where the mouse keys take the cursor.
#[derive(Default)]
pub struct Pointer {
    settings: MouseSettings,
    held: [bool; Mouse::ALL.len()],
    last: Duration,
    /// How long a direction, and a scroll key, has been held.
    moving: f64,
    scrolling: f64,
    /// Parts of a pixel and of a notch that are still to go.
    x: f64,
    y: f64,
    wheel: f64,
}

impl Pointer {
    pub fn new(settings: MouseSettings) -> Self {
        Pointer { settings, ..Default::default() }
    }

    fn has(&self, mouse: Mouse) -> bool {
        self.held[mouse as usize]
    }
    /// -1, 0 or 1: opposite keys cancel each other.
    fn between(&self, less: Mouse, more: Mouse) -> f64 {
        f64::from(self.has(more)) - f64::from(self.has(less))
    }
    fn is_moving(&self) -> bool {
        [Mouse::Up, Mouse::Down, Mouse::Left, Mouse::Right].into_iter().any(|m| self.has(m))
    }
    fn is_scrolling(&self) -> bool {
        self.has(Mouse::ScrollUp) || self.has(Mouse::ScrollDown)
    }
    /// Whether `advance` has to be called again soon.
    pub fn is_active(&self) -> bool {
        self.is_moving() || self.is_scrolling()
    }

    /// A key that does `mouse` goes down or up. Returns how far to go now. `scale` is 1.5 on a
    /// screen at 150%.
    pub fn key(&mut self, mouse: Mouse, down: bool, now: Duration, scale: f64) -> Move {
        let mut go = self.advance(now, scale);
        if self.has(mouse) == down {
            return go;
        }
        self.held[mouse as usize] = down;
        if !self.is_moving() {
            (self.moving, self.x, self.y) = (0.0, 0.0, 0.0);
        }
        if !self.is_scrolling() {
            (self.scrolling, self.wheel) = (0.0, 0.0);
        }
        if mouse == Mouse::Slow {
            // Letting go speeds up from the start again, so the cursor doesn't jump away.
            self.moving = self.moving.min(WAIT);
        }
        if down {
            let step = if self.has(Mouse::Slow) {
                1
            } else {
                let step = match self.settings.step {
                    Step::Small => 4.0,
                    Step::Medium => 10.0,
                    Step::Large => 25.0,
                };
                (step * scale).round() as i32
            };
            // While it glides already, another direction only turns it.
            let step = if self.moving < WAIT { step } else { 0 };
            match mouse {
                Mouse::Up => go.y -= step,
                Mouse::Down => go.y += step,
                Mouse::Left => go.x -= step,
                Mouse::Right => go.x += step,
                Mouse::ScrollUp => go.wheel += 1,
                Mouse::ScrollDown => go.wheel -= 1,
                _ => {}
            }
        }
        go
    }

    /// How far the held keys have moved things since the last call.
    pub fn advance(&mut self, now: Duration, scale: f64) -> Move {
        let passed = now.saturating_sub(self.last).as_secs_f64().min(LONGEST);
        self.last = now;
        let slow = self.has(Mouse::Slow);
        if self.is_moving() {
            let (from, to) = (self.moving, self.moving + passed);
            self.moving = to;
            let distance = if slow {
                CRAWL * (to.max(WAIT) - from.max(WAIT))
            } else {
                let speed = match self.settings.speed {
                    Speed::Slow => 0.5,
                    Speed::Normal => 1.0,
                    Speed::Fast => 2.0,
                };
                speed * (path(to) - path(from))
            };
            let (x, y) = (self.between(Mouse::Left, Mouse::Right), self.between(Mouse::Up, Mouse::Down));
            // Diagonally it is as fast as straight ahead.
            let distance = distance * scale / x.hypot(y).max(1.0);
            self.x += x * distance;
            self.y += y * distance;
        }
        if self.is_scrolling() {
            let (from, to) = (self.scrolling, self.scrolling + passed);
            self.scrolling = to;
            let notches = if slow { SCROLL_SLOWLY } else { SCROLL };
            self.wheel += self.between(Mouse::ScrollDown, Mouse::ScrollUp)
                * notches
                * (to.max(SCROLL_WAIT) - from.max(SCROLL_WAIT));
        }
        Move { x: whole(&mut self.x), y: whole(&mut self.y), wheel: whole(&mut self.wheel) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rng;

    /// A pointer with its own clock and the place it has moved to.
    struct Rig {
        pointer: Pointer,
        now: Duration,
        at: (i32, i32, i32),
        scale: f64,
    }
    impl Rig {
        fn new(speed: Speed, step: Step) -> Self {
            Rig {
                pointer: Pointer::new(MouseSettings { speed, step }),
                now: Duration::from_secs(1000),
                at: (0, 0, 0),
                scale: 1.0,
            }
        }
        fn go(&mut self, go: Move) {
            self.at = (self.at.0 + go.x, self.at.1 + go.y, self.at.2 + go.wheel);
        }
        fn key(&mut self, mouse: Mouse, down: bool) {
            let go = self.pointer.key(mouse, down, self.now, self.scale);
            self.go(go);
        }
        fn wait(&mut self, milliseconds: u64, tick: u64) {
            for _ in 0..milliseconds / tick {
                self.now += Duration::from_millis(tick);
                let go = self.pointer.advance(self.now, self.scale);
                self.go(go);
            }
        }
        /// Where one key gets to when it is held this long.
        fn hold(&mut self, mouse: Mouse, milliseconds: u64) -> (i32, i32, i32) {
            self.at = (0, 0, 0);
            self.key(mouse, true);
            self.wait(milliseconds, 8);
            self.key(mouse, false);
            self.at
        }
    }
    fn normal() -> Rig {
        Rig::new(Speed::Normal, Step::Medium)
    }

    #[test]
    fn names_are_in_order_and_not_names_of_keys() {
        for (i, (mouse, id)) in Mouse::ALL.into_iter().enumerate() {
            assert_eq!((mouse as usize, mouse.id(), Mouse::from_id(id)), (i, id, Some(mouse)));
            assert!(id.parse::<crate::keys::Key>().is_err(), "{id} is a key too");
        }
    }

    #[test]
    fn a_tap_is_one_step() {
        for (step, pixels) in [(Step::Small, 4), (Step::Medium, 10), (Step::Large, 25)] {
            let mut rig = Rig::new(Speed::Fast, step);
            assert_eq!(rig.hold(Mouse::Right, 0), (pixels, 0, 0));
            assert_eq!(rig.hold(Mouse::Left, 120), (-pixels, 0, 0));
            assert_eq!(rig.hold(Mouse::Up, 160), (0, -pixels, 0));
            rig.scale = 1.5;
            assert_eq!(rig.hold(Mouse::Down, 0).1, (pixels as f64 * 1.5).round() as i32);
        }
        assert_eq!(normal().hold(Mouse::ScrollUp, 100), (0, 0, 1));
        assert_eq!(normal().hold(Mouse::ScrollDown, 100), (0, 0, -1));
    }

    #[test]
    fn holding_glides_faster_and_faster() {
        let [short, middle, long] = [400, 800, 1200].map(|time| normal().hold(Mouse::Right, time).0);
        assert!(short > 10 && middle - short > short && long - middle > middle - short, "{short} {middle} {long}");
        let slow = Rig::new(Speed::Slow, Step::Medium).hold(Mouse::Right, 1000).0;
        let fast = Rig::new(Speed::Fast, Step::Medium).hold(Mouse::Right, 1000).0;
        let normal = normal().hold(Mouse::Right, 1000).0;
        assert!(slow < normal && normal < fast, "{slow} {normal} {fast}");
    }

    #[test]
    fn a_slow_pc_moves_as_far() {
        let far = |tick| {
            let mut rig = normal();
            rig.key(Mouse::Right, true);
            rig.key(Mouse::ScrollUp, true);
            rig.wait(1920, tick);
            rig.at
        };
        let exact = far(1);
        for tick in [8, 16, 64] {
            let (x, _, wheel) = far(tick);
            assert!((x - exact.0).abs() <= 1 && (wheel - exact.2).abs() <= 1, "{tick} ms: {x} {wheel}, not {exact:?}");
        }
    }

    #[test]
    fn a_long_break_is_not_made_up_for() {
        let mut rig = normal();
        rig.key(Mouse::Right, true);
        rig.wait(2000, 8);
        let before = rig.at.0;
        rig.wait(3_600_000, 3_600_000);
        assert!(rig.at.0 - before <= (FULL * LONGEST) as i32 + 1);
    }

    #[test]
    fn two_directions_are_diagonal_and_as_fast() {
        let straight = normal().hold(Mouse::Right, 1000).0 - 10;
        let mut rig = normal();
        rig.key(Mouse::Right, true);
        rig.key(Mouse::Down, true);
        assert_eq!(rig.at, (10, 10, 0));
        rig.wait(1000, 8);
        assert_eq!(rig.at.0, rig.at.1);
        let diagonal = f64::from(rig.at.0 - 10).hypot(f64::from(rig.at.1 - 10));
        assert!((diagonal - f64::from(straight)).abs() < 3.0, "{diagonal}, not {straight}");
        // Turning while it glides takes no step.
        let before = rig.at;
        rig.key(Mouse::Right, false);
        rig.key(Mouse::Left, true);
        assert_eq!(rig.at, before);
    }

    #[test]
    fn opposite_directions_stand_still() {
        let mut rig = normal();
        rig.key(Mouse::Left, true);
        rig.key(Mouse::Right, true);
        rig.wait(1000, 8);
        assert_eq!(rig.at, (0, 0, 0));
    }

    #[test]
    fn slow_crawls_and_letting_go_does_not_jump() {
        let mut rig = normal();
        rig.key(Mouse::Slow, true);
        assert_eq!(rig.hold(Mouse::Right, 0), (1, 0, 0));
        let crawl = rig.hold(Mouse::Right, 1000).0;
        assert!((50..70).contains(&crawl), "{crawl}");

        rig.key(Mouse::Right, true);
        rig.wait(3000, 8);
        rig.key(Mouse::Slow, false);
        let before = rig.at.0;
        rig.wait(80, 8);
        assert!((5..25).contains(&(rig.at.0 - before)), "{} pixels in 80 ms", rig.at.0 - before);
    }

    /// Whatever happens, letting go of everything stops everything.
    #[test]
    fn random_keys_always_end_in_standing_still() {
        let mut rng = Rng::new(0x0DD5_EED5);
        for case in 0..500 {
            let mut rig = normal();
            for _ in 0..60 {
                let (mouse, _) = *rng.pick(&Mouse::ALL);
                rig.key(mouse, rng.below(2) == 0);
                rig.wait(rng.below(60) as u64, 1 + rng.below(9) as u64);
            }
            for (mouse, _) in Mouse::ALL {
                rig.key(mouse, false);
            }
            let end = rig.at;
            assert!(!rig.pointer.is_active(), "case {case}");
            rig.wait(500, 8);
            assert_eq!(rig.at, end, "case {case}");
        }
    }
}
