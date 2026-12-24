//! Carries out a profile: presses, holds, drags, waits and stops on time.

use crate::keys::Key;
use crate::model::*;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

/// What the engine needs from the operating system.
pub trait Output {
    /// `dragging` is the button held during the move, which macOS wants to know.
    fn move_to(&mut self, p: Point, dragging: Option<Button>);
    /// `count` is 2 for the second press of a double click.
    fn button(&mut self, b: Button, down: bool, count: u32);
    fn scroll(&mut self, notches: i32);
    fn key(&mut self, k: Key, down: bool);
}

/// Shared between a run and whoever watches or stops it.
#[derive(Default)]
pub struct Control {
    stop: AtomicBool,
    lock: Mutex<()>,
    wake: Condvar,
    pub clicks: AtomicU64,
    pub loops: AtomicU64,
    /// Index of the step running now, or `usize::MAX`.
    pub step: AtomicUsize,
    /// When the first action happens. Until then the run is counting down.
    pub begins: Mutex<Option<Instant>>,
    pub finished: AtomicBool,
}

impl Control {
    pub fn stop(&self) {
        self.stop.store(true, SeqCst);
        let _g = self.lock.lock().unwrap();
        self.wake.notify_all();
    }
    fn stopped(&self) -> bool {
        self.stop.load(SeqCst)
    }

    /// Waits until `t`. Returns false if stopped first. Long waits sleep on a
    /// condition so stopping is instant; the last stretch is short sleeps and
    /// then spinning, because ordinary sleeps overshoot by milliseconds.
    fn wait_until(&self, t: Instant) -> bool {
        const COARSE: Duration = Duration::from_millis(30);
        const SPIN: Duration = Duration::from_micros(700);
        loop {
            if self.stopped() {
                return false;
            }
            let left = t.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            if left > COARSE {
                let g = self.lock.lock().unwrap();
                if !self.stopped() {
                    let _ = self.wake.wait_timeout(g, left - COARSE).unwrap();
                }
            } else if left > SPIN {
                std::thread::sleep((left - SPIN).min(Duration::from_millis(5)));
            } else {
                std::hint::spin_loop();
            }
        }
    }
}

/// Small xorshift generator; variation needs no more than this.
struct Rng(u64);
impl Rng {
    fn new() -> Self {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        Rng(t | 1)
    }
    /// Evenly spread over -1.0..=1.0.
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}

/// The run is over: stopped by hand or by a limit.
struct Done;
type Flow = Result<(), Done>;

struct Run<'a, O: Output> {
    out: &'a mut O,
    ctl: &'a Control,
    p: &'a Profile,
    rng: Rng,
    deadline: Option<Instant>,
    /// Pressed and not yet released, so stopping never leaves anything stuck.
    buttons: HashSet<Button>,
    keys: HashSet<Key>,
}

/// Runs the profile on this thread until it finishes or is stopped.
pub fn run<O: Output>(p: &Profile, out: &mut O, ctl: &Control) {
    crate::platform::steady_timing();
    ctl.step.store(usize::MAX, SeqCst);
    let begins = Instant::now() + start_in(&p.start, chrono::Local::now().naive_local());
    *ctl.begins.lock().unwrap() = Some(begins);
    if ctl.wait_until(begins) {
        let deadline = p.stop.after_ms.and_then(|ms| begins.checked_add(Duration::from_millis(ms)));
        let mut r =
            Run { out, ctl, p, rng: Rng::new(), deadline, buttons: HashSet::new(), keys: HashSet::new() };
        let _ = match p.mode {
            Mode::Quick => r.quick(),
            Mode::Sequence => r.sequence(),
        };
        r.release_all();
    }
    ctl.step.store(usize::MAX, SeqCst);
    ctl.finished.store(true, SeqCst);
}

/// How long until the run should begin: the clock time if set, then the delay.
fn start_in(s: &Start, now: chrono::NaiveDateTime) -> Duration {
    let until = s.at_time.as_deref().and_then(parse_time).map_or(Duration::ZERO, |t| {
        let mut at = now.date().and_time(t);
        if at <= now {
            at += chrono::Duration::days(1);
        }
        (at - now).to_std().unwrap_or_default()
    });
    until + Duration::from_millis(s.delay_ms)
}

impl<O: Output> Run<'_, O> {
    fn until(&mut self, t: Instant) -> Flow {
        match self.deadline {
            Some(d) if d <= t => {
                self.ctl.wait_until(d);
                Err(Done)
            }
            _ if self.ctl.wait_until(t) => Ok(()),
            _ => Err(Done),
        }
    }
    fn wait(&mut self, ms: u64) -> Flow {
        self.until(Instant::now() + Duration::from_millis(ms))
    }

    fn vary(&mut self, ms: u64, pct: u32) -> Duration {
        let k = 1.0 + self.rng.unit() * pct as f64 / 100.0;
        Duration::from_micros((ms as f64 * 1000.0 * k).max(0.0) as u64)
    }
    fn timing(&mut self, ms: u64) -> Duration {
        self.vary(ms, self.p.vary.timing_pct)
    }
    fn hold(&mut self, ms: u64) -> Duration {
        self.vary(ms, self.p.vary.hold_pct)
    }
    fn spot(&mut self, p: Point) -> Point {
        let r = self.p.vary.position_px as f64;
        if r == 0.0 {
            return p;
        }
        // Even over the circle, not bunched at its centre.
        let a = self.rng.unit() * std::f64::consts::PI;
        let d = self.rng.unit().abs().sqrt() * r;
        Point { x: p.x + (a.cos() * d).round() as i32, y: p.y + (a.sin() * d).round() as i32 }
    }

    fn go(&mut self, at: Option<Point>) {
        if let Some(p) = at {
            let p = self.spot(p);
            let held = self.buttons.iter().next().copied();
            self.out.move_to(p, held);
        }
    }
    fn button(&mut self, b: Button, down: bool, count: u32) {
        if down {
            self.buttons.insert(b);
        } else if !self.buttons.remove(&b) {
            return;
        }
        self.out.button(b, down, count);
    }
    fn key(&mut self, k: Key, down: bool) {
        if down {
            self.keys.insert(k);
        } else if !self.keys.remove(&k) {
            return;
        }
        self.out.key(k, down);
    }
    fn release_all(&mut self) {
        for b in std::mem::take(&mut self.buttons) {
            self.out.button(b, false, 1);
        }
        for k in std::mem::take(&mut self.keys) {
            self.out.key(k, false);
        }
    }

    /// Counts a finished click and ends the run when the limit is reached.
    fn clicked(&mut self) -> Flow {
        let n = self.ctl.clicks.fetch_add(1, SeqCst) + 1;
        if self.p.stop.clicks.is_some_and(|max| n >= max) { Err(Done) } else { Ok(()) }
    }
    fn looped(&mut self) -> Flow {
        let n = self.ctl.loops.fetch_add(1, SeqCst) + 1;
        if self.p.stop.loops.is_some_and(|max| n >= max) { Err(Done) } else { Ok(()) }
    }

    fn quick(&mut self) -> Flow {
        let q = self.p.quick.clone();
        // Games read input once a frame and can miss an instant press, so stay
        // down for a while whenever the interval leaves room for it.
        let presses = if q.kind == QuickKind::Double { 2 } else { 1 };
        let press = Duration::from_micros((q.interval_ms * 1000 / (2 * presses)).min(20_000));
        let mut next = Instant::now();
        loop {
            self.go(q.at);
            match q.kind {
                QuickKind::Hold => {
                    self.button(q.button, true, 1);
                    if q.hold_forever {
                        while self.wait(3_600_000).is_ok() {}
                        self.button(q.button, false, 1);
                        let _ = self.clicked();
                        return Err(Done);
                    }
                    let h = self.hold(q.hold_ms);
                    self.until(Instant::now() + h)?;
                    self.button(q.button, false, 1);
                    self.clicked()?;
                    self.looped()?;
                    let g = self.timing(q.hold_gap_ms);
                    self.until(Instant::now() + g)?;
                }
                _ => {
                    for i in 1..=presses as u32 {
                        self.button(q.button, true, i);
                        self.until(Instant::now() + press)?;
                        self.button(q.button, false, i);
                        if i < presses as u32 {
                            self.until(Instant::now() + press)?;
                        }
                    }
                    self.clicked()?;
                    self.looped()?;
                    // Count from the planned time, not from now, so the rate
                    // doesn't drift. After a real stall, carry on instead of bursting.
                    let gap = self.timing(q.interval_ms);
                    next += gap;
                    let now = Instant::now();
                    if now.saturating_duration_since(next) > gap.max(Duration::from_millis(20)) {
                        next = now;
                    }
                    self.until(next)?;
                }
            }
        }
    }

    fn sequence(&mut self) -> Flow {
        let steps: Vec<_> = self.p.steps.iter().enumerate().filter(|(_, s)| s.enabled).collect();
        if steps.is_empty() {
            return Err(Done);
        }
        loop {
            let began = Instant::now();
            for &(i, s) in &steps {
                self.ctl.step.store(i, SeqCst);
                for n in 0..s.repeat.max(1) {
                    if n > 0 {
                        let g = self.timing(s.gap_ms);
                        self.until(Instant::now() + g)?;
                    }
                    self.act(&s.action)?;
                }
                let d = self.timing(s.delay_ms);
                self.until(Instant::now() + d)?;
            }
            self.release_all();
            self.looped()?;
            // A sequence with no waits at all must not lock up the computer.
            self.until(began + Duration::from_millis(1))?;
        }
    }

    fn act(&mut self, a: &Action) -> Flow {
        match *a {
            Action::Click { at, button, press, hold_ms } => {
                self.go(at);
                if press != Press::Up {
                    self.button(button, true, 1);
                }
                if press == Press::Tap {
                    let h = self.hold(hold_ms);
                    self.until(Instant::now() + h)?;
                }
                if press != Press::Down {
                    self.button(button, false, 1);
                    self.clicked()?;
                }
            }
            Action::Drag { from, to, button, duration_ms } => {
                let (from, to) = (self.spot(from), self.spot(to));
                self.out.move_to(from, None);
                self.button(button, true, 1);
                let began = Instant::now();
                // A short pause at each end, so apps notice the grab and don't
                // read the release as a flick.
                let total = self.hold(duration_ms).max(Duration::from_millis(10));
                let pause = (total / 5).min(Duration::from_millis(40));
                let moving = total - pause * 2;
                self.until(began + pause)?;
                let frames = (moving.as_millis() / 8).max(2) as u32;
                for f in 1..=frames {
                    let k = f as f64 / frames as f64;
                    let lerp = |a: i32, b: i32| (a as f64 + (b - a) as f64 * k).round() as i32;
                    self.out.move_to(Point { x: lerp(from.x, to.x), y: lerp(from.y, to.y) }, Some(button));
                    self.until(began + pause + moving * f / frames)?;
                }
                self.until(began + total)?;
                self.button(button, false, 1);
                self.clicked()?;
            }
            Action::Scroll { at, amount, duration_ms } => {
                self.go(at);
                let n = amount.unsigned_abs();
                let began = Instant::now();
                let total = self.hold(duration_ms);
                for i in 1..=n {
                    self.out.scroll(amount.signum());
                    self.until(began + total * i / n)?;
                }
            }
            Action::Key { key, press, hold_ms } => {
                if press != Press::Up {
                    self.key(key, true);
                }
                if press == Press::Tap {
                    let h = self.hold(hold_ms);
                    self.until(Instant::now() + h)?;
                }
                if press != Press::Down {
                    self.key(key, false);
                }
            }
            Action::Wait => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[derive(Default)]
    struct Fake {
        log: Vec<(Instant, String)>,
    }
    impl Fake {
        fn say(&mut self, s: String) {
            self.log.push((Instant::now(), s));
        }
        fn words(&self) -> Vec<&str> {
            self.log.iter().map(|l| l.1.as_str()).collect()
        }
    }
    impl Output for Fake {
        fn move_to(&mut self, p: Point, d: Option<Button>) {
            self.say(format!("{} {},{}", if d.is_some() { "drag" } else { "move" }, p.x, p.y));
        }
        fn button(&mut self, b: Button, down: bool, n: u32) {
            self.say(format!("{b:?} {} {n}", if down { "down" } else { "up" }));
        }
        fn scroll(&mut self, n: i32) {
            self.say(format!("scroll {n}"));
        }
        fn key(&mut self, k: Key, down: bool) {
            self.say(format!("{} {}", k.id(), if down { "down" } else { "up" }));
        }
    }

    /// The app only ever has one run at a time, so timed tests take turns too.
    static TURN: Mutex<()> = Mutex::new(());
    fn turn() -> std::sync::MutexGuard<'static, ()> {
        TURN.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn go(p: &Profile) -> (Fake, Control, Duration) {
        let _turn = turn();
        let (mut f, c, t) = (Fake::default(), Control::default(), Instant::now());
        run(p, &mut f, &c);
        assert!(c.finished.load(SeqCst));
        (f, c, t.elapsed())
    }
    fn seq(steps: Vec<Step>, loops: u64) -> Profile {
        let mut p = Profile { mode: Mode::Sequence, steps, ..Default::default() };
        p.stop.loops = Some(loops);
        p
    }
    fn about(d: Duration, ms: u64) {
        let got = d.as_secs_f64() * 1000.0;
        assert!(got >= ms as f64 - 1.0 && got < ms as f64 + 25.0, "wanted about {ms} ms, took {got:.1}");
    }

    #[test]
    fn quick_stops_at_exact_count_and_keeps_its_rate() {
        let mut p = Profile::default();
        p.quick.interval_ms = 10;
        p.stop.clicks = Some(51);
        let (f, c, took) = go(&p);
        assert_eq!(c.clicks.load(SeqCst), 51);
        assert_eq!(f.log.len(), 102);
        about(took, 505);
    }

    /// Shows how late waits end, for judging a new system or machine:
    /// `cargo test timing_report -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn timing_report() {
        let _turn = turn();
        for steady in [false, true] {
            let late = std::thread::spawn(move || {
                if steady {
                    crate::platform::steady_timing();
                }
                let c = Control::default();
                let mut late: Vec<f64> = (0..200)
                    .map(|i| {
                        let t = Instant::now() + Duration::from_millis([2, 10, 45][i % 3]);
                        c.wait_until(t);
                        t.elapsed().as_secs_f64() * 1000.0
                    })
                    .collect();
                late.sort_by(f64::total_cmp);
                late
            })
            .join()
            .unwrap();
            println!("steady {steady}: late by {:.3} ms typically, {:.3} at the 95th percentile, {:.3} at worst", late[100], late[190], late[199]);
        }
    }

    #[test]
    fn hold_lasts_as_long_as_asked() {
        let mut p = Profile::default();
        p.quick.kind = QuickKind::Hold;
        p.quick.hold_ms = 150;
        p.stop.clicks = Some(1);
        let (f, ..) = go(&p);
        assert_eq!(f.words(), ["Left down 1", "Left up 1"]);
        about(f.log[1].0 - f.log[0].0, 150);
    }

    #[test]
    fn stopping_a_hold_releases_at_once() {
        let _turn = turn();
        let mut p = Profile::default();
        p.quick.kind = QuickKind::Hold;
        p.quick.hold_forever = true;
        let c = Arc::new(Control::default());
        let c2 = c.clone();
        let h = std::thread::spawn(move || {
            let mut f = Fake::default();
            run(&p, &mut f, &c2);
            f
        });
        std::thread::sleep(Duration::from_millis(100));
        let t = Instant::now();
        c.stop();
        let f = h.join().unwrap();
        assert!(t.elapsed() < Duration::from_millis(20));
        assert_eq!(f.words(), ["Left down 1", "Left up 1"]);
    }

    #[test]
    fn positions_run_in_order_with_their_own_repeats() {
        let mut a = Step::click(Some(Point { x: 1, y: 1 }));
        a.delay_ms = 20;
        let mut b = Step::click(Some(Point { x: 2, y: 2 }));
        b.repeat = 2;
        b.gap_ms = 5;
        b.delay_ms = 5;
        let mut off = Step::click(Some(Point { x: 9, y: 9 }));
        off.enabled = false;
        let (f, c, _) = go(&seq(vec![a, off, b], 2));
        let moves: Vec<_> = f.words().into_iter().filter(|w| w.starts_with("move")).collect();
        assert_eq!(moves, ["move 1,1", "move 2,2", "move 2,2", "move 1,1", "move 2,2", "move 2,2"]);
        assert_eq!((c.clicks.load(SeqCst), c.loops.load(SeqCst)), (6, 2));
    }

    #[test]
    fn a_key_can_stay_down_across_steps_and_is_always_released() {
        let mut w = Step::key(Key::W);
        w.action = Action::Key { key: Key::W, press: Press::Down, hold_ms: 0 };
        w.delay_ms = 0;
        let mut c = Step::click(None);
        c.delay_ms = 0;
        let (f, ..) = go(&seq(vec![w, c], 1));
        assert_eq!(f.words(), ["W down", "Left down 1", "Left up 1", "W up"]);
    }

    #[test]
    fn drag_ends_on_target_with_button_held_throughout() {
        let mut d = Step::drag(Point { x: 0, y: 0 }, Point { x: 100, y: 50 });
        d.delay_ms = 0;
        let (f, ..) = go(&seq(vec![d], 1));
        let w = f.words();
        assert_eq!(&w[..2], ["move 0,0", "Left down 1"]);
        assert_eq!(&w[w.len() - 2..], ["drag 100,50", "Left up 1"]);
        about(f.log.last().unwrap().0 - f.log[1].0, 400);
    }

    #[test]
    fn time_limit_cuts_a_long_hold_short() {
        let mut p = Profile::default();
        p.quick.kind = QuickKind::Hold;
        p.quick.hold_ms = 60_000;
        p.stop.after_ms = Some(120);
        let (f, _, took) = go(&p);
        about(took, 120);
        assert_eq!(f.words().last(), Some(&"Left up 1"));
    }

    #[test]
    fn variation_stays_in_range() {
        let mut p = seq(vec![Step::click(Some(Point { x: 500, y: 500 }))], 60);
        p.steps[0].delay_ms = 1;
        p.steps[0].action =
            Action::Click { at: Some(Point { x: 500, y: 500 }), button: Button::Left, press: Press::Tap, hold_ms: 1 };
        p.vary.position_px = 10;
        let (f, ..) = go(&p);
        let mut seen = HashSet::new();
        for w in f.words().iter().filter_map(|w| w.strip_prefix("move ")) {
            let (x, y) = w.split_once(',').unwrap();
            let (x, y): (i32, i32) = (x.parse().unwrap(), y.parse().unwrap());
            assert!(((x - 500) as f64).hypot((y - 500) as f64) <= 11.0);
            seen.insert((x, y));
        }
        assert!(seen.len() > 20);
    }

    #[test]
    fn clock_start_rolls_over_to_tomorrow() {
        let now = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap().and_hms_opt(12, 0, 0).unwrap();
        let s = |t: &str| Start { delay_ms: 0, at_time: Some(t.into()) };
        assert_eq!(start_in(&s("12:00:10"), now).as_secs(), 10);
        assert_eq!(start_in(&s("11:00"), now).as_secs(), 23 * 3600);
    }
}
