//! Turns what someone did with the mouse and keyboard into steps.

use crate::keys::Key;
use crate::model::*;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Input {
    Button { b: Button, down: bool, at: Point },
    Scroll { notches: i32, at: Point },
    Key { k: Key, down: bool },
}

#[derive(Clone, Copy, Debug)]
pub struct Event {
    pub when: Instant,
    pub input: Input,
}

/// Moving further than this with the button down makes it a drag.
const DRAG_PX: f64 = 8.0;
/// Wheel notches closer together than this belong to one scroll.
const SCROLL_JOIN: Duration = Duration::from_millis(300);

/// `ignore` are the app's own hotkeys.
pub fn to_steps(events: &[Event], ignore: &[Key]) -> Vec<Step> {
    // (step, when it began, when it ended)
    let mut out: Vec<(Step, Instant, Instant)> = vec![];
    let ev: Vec<&Event> = events
        .iter()
        .filter(|e| !matches!(e.input, Input::Key { k, .. } if ignore.contains(&k)))
        .collect();
    // Things pressed as a separate "down" step and still waiting for their "up".
    let mut open_b: Vec<Button> = vec![];
    let mut open_k: Vec<Key> = vec![];
    let ms = |a: Instant, b: Instant| b.saturating_duration_since(a).as_millis() as u64;

    let mut i = 0;
    while i < ev.len() {
        let e = ev[i];
        // Holding a key repeats its "down"; those repeats are not presses.
        let next = ev[i + 1..].iter().position(|n| n.input != e.input).map(|n| i + 1 + n);
        match e.input {
            Input::Button { b, down: true, at } => {
                match next.map(|n| (n, ev[n])) {
                    Some((n, Event { input: Input::Button { b: b2, down: false, at: to }, when })) if *b2 == b => {
                        let far = ((to.x - at.x) as f64).hypot((to.y - at.y) as f64) > DRAG_PX;
                        let held = ms(e.when, *when).max(1);
                        let action = if far {
                            Action::Drag { from: at, to: *to, button: b, duration_ms: held }
                        } else {
                            Action::Click { at: Some(at), button: b, press: Press::Tap, hold_ms: held }
                        };
                        out.push((Step::new(action), e.when, *when));
                        i = n;
                    }
                    _ => {
                        let a = Action::Click { at: Some(at), button: b, press: Press::Down, hold_ms: 0 };
                        out.push((Step::new(a), e.when, e.when));
                        open_b.push(b);
                    }
                }
            }
            // A release whose press was never seen, such as the click that
            // started the recording, is skipped.
            Input::Button { b, down: false, at } => {
                if let Some(n) = open_b.iter().position(|o| *o == b) {
                    open_b.remove(n);
                    let a = Action::Click { at: Some(at), button: b, press: Press::Up, hold_ms: 0 };
                    out.push((Step::new(a), e.when, e.when));
                }
            }
            Input::Key { k, down: true } => {
                if open_k.contains(&k) {
                    i += 1;
                    continue;
                }
                match next.map(|n| (n, ev[n])) {
                    Some((n, Event { input: Input::Key { k: k2, down: false }, when })) if *k2 == k => {
                        let a = Action::Key { key: k, press: Press::Tap, hold_ms: ms(e.when, *when).max(1) };
                        out.push((Step::new(a), e.when, *when));
                        i = n;
                    }
                    _ => {
                        out.push((Step::new(Action::Key { key: k, press: Press::Down, hold_ms: 0 }), e.when, e.when));
                        open_k.push(k);
                    }
                }
            }
            Input::Key { k, down: false } => {
                if let Some(n) = open_k.iter().position(|o| *o == k) {
                    open_k.remove(n);
                    out.push((Step::new(Action::Key { key: k, press: Press::Up, hold_ms: 0 }), e.when, e.when));
                }
            }
            Input::Scroll { notches, at } => {
                if let Some((Step { action: Action::Scroll { amount, duration_ms, .. }, .. }, began, ended)) =
                    out.last_mut()
                    && amount.signum() == notches.signum()
                    && e.when.saturating_duration_since(*ended) < SCROLL_JOIN
                {
                    *amount += notches;
                    *ended = e.when;
                    *duration_ms = ms(*began, e.when);
                } else if notches != 0 {
                    let a = Action::Scroll { at: Some(at), amount: notches, duration_ms: 0 };
                    out.push((Step::new(a), e.when, e.when));
                }
            }
        }
        i += 1;
    }

    for n in 0..out.len() {
        let gap = out.get(n + 1).map(|next| ms(out[n].2, next.1));
        out[n].0.delay_ms = gap.unwrap_or(500);
    }
    out.into_iter().map(|o| o.0).collect()
}

/// Drops the press of the Stop button that ended the recording, and anything after it.
pub fn drop_last_press(events: &mut Vec<Event>) {
    if let Some(n) = events.iter().rposition(|e| matches!(e.input, Input::Button { b: Button::Left, down: true, .. })) {
        events.truncate(n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(list: &[(u64, Input)]) -> Vec<Event> {
        let t = Instant::now();
        list.iter().map(|(ms, input)| Event { when: t + Duration::from_millis(*ms), input: *input }).collect()
    }
    fn btn(down: bool, x: i32, y: i32) -> Input {
        Input::Button { b: Button::Left, down, at: Point { x, y } }
    }
    fn key(k: Key, down: bool) -> Input {
        Input::Key { k, down }
    }

    #[test]
    fn clicks_holds_and_drags() {
        let s = to_steps(
            &events(&[
                (0, btn(false, 5, 5)),
                (10, btn(true, 1, 1)),
                (60, btn(false, 2, 1)),
                (560, btn(true, 10, 10)),
                (3560, btn(false, 10, 10)),
                (3660, btn(true, 0, 0)),
                (4000, btn(false, 90, 0)),
            ]),
            &[],
        );
        assert_eq!(s.len(), 3);
        assert_eq!(s[0].delay_ms, 500);
        assert!(matches!(s[0].action, Action::Click { hold_ms: 50, press: Press::Tap, .. }));
        assert!(matches!(s[1].action, Action::Click { hold_ms: 3000, .. }));
        assert!(matches!(s[2].action, Action::Drag { duration_ms: 340, .. }));
    }

    #[test]
    fn key_held_while_clicking() {
        let s = to_steps(
            &events(&[
                (0, key(Key::W, true)),
                (30, key(Key::W, true)),
                (100, btn(true, 1, 1)),
                (130, btn(false, 1, 1)),
                (200, key(Key::W, true)),
                (300, key(Key::W, false)),
            ]),
            &[],
        );
        let kinds: Vec<_> = s
            .iter()
            .map(|s| match s.action {
                Action::Key { press, .. } => format!("key {press:?}"),
                Action::Click { press, .. } => format!("click {press:?}"),
                _ => "?".into(),
            })
            .collect();
        assert_eq!(kinds, ["key Down", "click Tap", "key Up"]);
        assert_eq!(s[0].delay_ms, 100);
    }

    #[test]
    fn held_key_with_auto_repeat_is_one_step() {
        let s = to_steps(
            &events(&[(0, key(Key::A, true)), (400, key(Key::A, true)), (430, key(Key::A, true)), (900, key(Key::A, false))]),
            &[],
        );
        assert_eq!(s.len(), 1);
        assert!(matches!(s[0].action, Action::Key { hold_ms: 900, press: Press::Tap, .. }));
    }

    #[test]
    fn scrolls_join_and_hotkeys_are_left_out() {
        let sc = |n| Input::Scroll { notches: n, at: Point::default() };
        let s = to_steps(
            &events(&[(0, sc(1)), (50, sc(1)), (100, sc(1)), (900, sc(-1)), (1000, key(Key::F7, true))]),
            &[Key::F7],
        );
        assert_eq!(s.len(), 2);
        assert!(matches!(s[0].action, Action::Scroll { amount: 3, duration_ms: 100, .. }));
        assert_eq!(s[0].delay_ms, 800);
    }
}
