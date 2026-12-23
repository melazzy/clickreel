//! Profiles: everything that is saved, and the file format shared with the Android app.

use crate::keys::Key;
use serde::{Deserialize, Serialize};

pub const FORMAT: &str = "clickreel";
pub const VERSION: u32 = 1;
/// Longest single wait or hold: a week.
pub const MAX_MS: u64 = 7 * 24 * 3600 * 1000;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Button {
    #[default]
    Left,
    Right,
    Middle,
}

/// Press and let go, or only one half of it. The halves let a sequence keep
/// something held down while other steps run.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Press {
    #[default]
    Tap,
    Down,
    Up,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Action {
    /// `at: None` means wherever the pointer is.
    Click {
        #[serde(default)]
        at: Option<Point>,
        #[serde(default)]
        button: Button,
        #[serde(default)]
        press: Press,
        #[serde(default = "d_click_hold")]
        hold_ms: u64,
    },
    Drag {
        from: Point,
        to: Point,
        #[serde(default)]
        button: Button,
        #[serde(default = "d_drag")]
        duration_ms: u64,
    },
    /// Positive `amount` scrolls down, in wheel notches.
    Scroll {
        #[serde(default)]
        at: Option<Point>,
        amount: i32,
        #[serde(default = "d_scroll")]
        duration_ms: u64,
    },
    Key {
        key: Key,
        #[serde(default)]
        press: Press,
        #[serde(default = "d_click_hold")]
        hold_ms: u64,
    },
    Wait,
}

fn d_click_hold() -> u64 {
    30
}
fn d_drag() -> u64 {
    400
}
fn d_scroll() -> u64 {
    200
}
fn d_true() -> bool {
    true
}
fn d_one() -> u32 {
    1
}
fn d_gap() -> u64 {
    100
}
fn d_delay() -> u64 {
    200
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Step {
    #[serde(flatten)]
    pub action: Action,
    #[serde(default)]
    pub name: String,
    #[serde(default = "d_true")]
    pub enabled: bool,
    #[serde(default = "d_one")]
    pub repeat: u32,
    /// Pause between repeats of this step.
    #[serde(default = "d_gap")]
    pub gap_ms: u64,
    /// Pause after this step, before the next one.
    #[serde(default = "d_delay")]
    pub delay_ms: u64,
}

impl Step {
    pub fn new(action: Action) -> Self {
        Step { action, name: String::new(), enabled: true, repeat: 1, gap_ms: d_gap(), delay_ms: d_delay() }
    }
    pub fn click(at: Option<Point>) -> Self {
        Step::new(Action::Click { at, button: Button::Left, press: Press::Tap, hold_ms: d_click_hold() })
    }
    pub fn key(key: Key) -> Self {
        Step::new(Action::Key { key, press: Press::Tap, hold_ms: d_click_hold() })
    }
    pub fn drag(from: Point, to: Point) -> Self {
        Step::new(Action::Drag { from, to, button: Button::Left, duration_ms: d_drag() })
    }
    pub fn scroll(at: Option<Point>) -> Self {
        Step::new(Action::Scroll { at, amount: 3, duration_ms: d_scroll() })
    }
    pub fn wait() -> Self {
        Step { delay_ms: 1000, ..Step::new(Action::Wait) }
    }
    pub fn point(&self) -> Option<Point> {
        match self.action {
            Action::Click { at, .. } | Action::Scroll { at, .. } => at,
            Action::Drag { from, .. } => Some(from),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum QuickKind {
    #[default]
    Single,
    Double,
    Hold,
}

/// The classic auto clicker: one place, one kind of click, over and over.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Quick {
    pub kind: QuickKind,
    pub button: Button,
    /// Start of one click to the start of the next.
    pub interval_ms: u64,
    pub at: Option<Point>,
    pub hold_ms: u64,
    /// Hold until stopped instead of for `hold_ms`.
    pub hold_forever: bool,
    /// Pause between one hold and the next.
    pub hold_gap_ms: u64,
}
impl Default for Quick {
    fn default() -> Self {
        Quick {
            kind: QuickKind::Single,
            button: Button::Left,
            interval_ms: 100,
            at: None,
            hold_ms: 2000,
            hold_forever: false,
            hold_gap_ms: 200,
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Start {
    pub delay_ms: u64,
    /// Local time as "HH:MM:SS". If it has passed today, tomorrow.
    pub at_time: Option<String>,
}

/// Each limit is off when `None`. The first one reached stops the run.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stop {
    pub clicks: Option<u64>,
    pub loops: Option<u64>,
    pub after_ms: Option<u64>,
}

/// Random variation. Percentages are plus or minus.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Vary {
    pub timing_pct: u32,
    pub hold_pct: u32,
    pub position_px: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Quick,
    Sequence,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub format: String,
    pub version: u32,
    pub name: String,
    /// Which system the positions were made on; they rarely carry over.
    pub made_on: String,
    pub mode: Mode,
    pub quick: Quick,
    pub steps: Vec<Step>,
    pub start: Start,
    pub stop: Stop,
    pub vary: Vary,
}
impl Default for Profile {
    fn default() -> Self {
        Profile {
            format: FORMAT.into(),
            version: VERSION,
            name: "My clicker".into(),
            made_on: std::env::consts::OS.into(),
            mode: Mode::Quick,
            quick: Quick::default(),
            steps: vec![],
            start: Start::default(),
            stop: Stop::default(),
            vary: Vary::default(),
        }
    }
}

impl Profile {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("profiles always serialize")
    }

    /// Reads a profile file, with messages meant for the person importing it.
    pub fn from_json(text: &str) -> Result<Profile, String> {
        let v: serde_json::Value =
            serde_json::from_str(text).map_err(|_| "This file isn't a Clickreel profile.".to_string())?;
        if v.get("format").and_then(|f| f.as_str()) != Some(FORMAT) {
            return Err("This file isn't a Clickreel profile.".into());
        }
        if v.get("version").and_then(|f| f.as_u64()).unwrap_or(0) > VERSION as u64 {
            return Err("This profile was made by a newer version of Clickreel. Update the app to open it.".into());
        }
        let mut p: Profile =
            serde_json::from_value(v).map_err(|e| format!("Part of this profile couldn't be read: {e}."))?;
        p.tidy();
        Ok(p)
    }

    /// Brings hand-edited values back into the range the app allows.
    pub fn tidy(&mut self) {
        let ms = |v: &mut u64, least: u64| *v = (*v).clamp(least, MAX_MS);
        ms(&mut self.quick.interval_ms, 1);
        ms(&mut self.quick.hold_ms, 1);
        ms(&mut self.quick.hold_gap_ms, 0);
        ms(&mut self.start.delay_ms, 0);
        self.vary.timing_pct = self.vary.timing_pct.min(90);
        self.vary.hold_pct = self.vary.hold_pct.min(90);
        self.vary.position_px = self.vary.position_px.min(500);
        for s in &mut self.steps {
            s.repeat = s.repeat.max(1);
            ms(&mut s.gap_ms, 0);
            ms(&mut s.delay_ms, 0);
            match &mut s.action {
                Action::Click { hold_ms, .. } | Action::Key { hold_ms, .. } => ms(hold_ms, 0),
                Action::Drag { duration_ms, .. } => ms(duration_ms, 0),
                Action::Scroll { duration_ms, amount, .. } => {
                    ms(duration_ms, 0);
                    *amount = (*amount).clamp(-1000, 1000);
                }
                Action::Wait => {}
            }
        }
        if self.name.trim().is_empty() {
            self.name = "Untitled".into();
        }
    }

    /// Why this can't run, if it can't. `reserved` are the app's hotkeys: a step
    /// that pressed one would stop its own run.
    pub fn problem(&self, reserved: &[Key]) -> Option<String> {
        if let Some(t) = &self.start.at_time
            && parse_time(t).is_none()
        {
            return Some("The start time needs to look like 18:30:00.".into());
        }
        if self.mode == Mode::Quick {
            return None;
        }
        if !self.steps.iter().any(|s| s.enabled) {
            return Some("Add at least one step first.".into());
        }
        for s in self.steps.iter().filter(|s| s.enabled) {
            if let Action::Key { key, .. } = s.action
                && reserved.contains(&key)
            {
                return Some(format!(
                    "A step presses {}, which is also a Clickreel shortcut. Change one of them.",
                    key.label()
                ));
            }
        }
        None
    }
}

pub fn parse_time(s: &str) -> Option<chrono::NaiveTime> {
    ["%H:%M:%S", "%H:%M"].iter().find_map(|f| chrono::NaiveTime::parse_from_str(s.trim(), f).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mut p = Profile { mode: Mode::Sequence, ..Default::default() };
        p.steps = vec![
            Step::click(Some(Point { x: -5, y: 9 })),
            Step::drag(Point { x: 1, y: 2 }, Point { x: 3, y: 4 }),
            Step::scroll(None),
            Step::key(Key::W),
            Step::wait(),
        ];
        assert_eq!(Profile::from_json(&p.to_json()).unwrap(), p);
    }

    #[test]
    fn short_file_gets_defaults() {
        let p = Profile::from_json(
            r#"{"format":"clickreel","version":1,"mode":"sequence","steps":[{"type":"click","at":{"x":1,"y":2}},{"type":"wait","repeat":0}]}"#,
        )
        .unwrap();
        assert!(p.steps[0].enabled);
        assert_eq!(p.steps[1].repeat, 1);
    }

    #[test]
    fn refuses_other_files() {
        assert!(Profile::from_json("{}").is_err());
        assert!(Profile::from_json("nonsense").is_err());
        assert!(Profile::from_json(r#"{"format":"clickreel","version":99}"#).unwrap_err().contains("newer"));
    }

    #[test]
    fn hotkey_in_a_step_is_a_problem() {
        let mut p = Profile { mode: Mode::Sequence, ..Default::default() };
        assert!(p.problem(&[]).is_some());
        p.steps = vec![Step::key(Key::F6)];
        assert!(p.problem(&[Key::F6]).is_some());
        assert!(p.problem(&[Key::F7]).is_none());
    }
}
