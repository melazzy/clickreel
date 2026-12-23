//! Sits between the shortcuts, the engine and the window. Shortcuts are handled
//! here, on their own thread, so they work while the window is hidden or busy.

use crate::engine::{self, Control};
use crate::keys::Key;
use crate::model::*;
use crate::platform;
use crate::recorder::{self, Event, Input};
use crate::store::Settings;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// News for the window.
pub enum Msg {
    Recorded(Vec<Step>),
    /// The position key was pressed with the pointer here.
    Spot(Point),
    KeyChosen(Key),
    Escape,
    Problem(String),
    Started,
    Finished,
}

pub struct Hub {
    pub profile: Mutex<Profile>,
    pub settings: Mutex<Settings>,
    run: Mutex<Option<Arc<Control>>>,
    recording: Mutex<Option<Vec<Event>>>,
    /// The window is asking for a key: report the next one instead of acting on it.
    pub choosing_key: AtomicBool,
    tx: Sender<Msg>,
    ctx: egui::Context,
}

/// Time to get the pointer into place after pressing the Start button.
const BUTTON_DELAY_MS: u64 = 3000;

impl Hub {
    pub fn start(ctx: egui::Context, profile: Profile, settings: Settings) -> (Arc<Hub>, Receiver<Msg>) {
        let (tx, rx) = channel();
        let hub = Arc::new(Hub {
            profile: Mutex::new(profile),
            settings: Mutex::new(settings),
            run: Mutex::new(None),
            recording: Mutex::new(None),
            choosing_key: AtomicBool::new(false),
            tx,
            ctx,
        });
        let (etx, erx) = channel();
        platform::listen(etx);
        let h = hub.clone();
        std::thread::spawn(move || h.watch(erx));
        (hub, rx)
    }

    fn tell(&self, m: Msg) {
        let _ = self.tx.send(m);
        self.ctx.request_repaint();
    }

    fn watch(self: Arc<Self>, events: Receiver<Event>) {
        let mut down: HashSet<Key> = HashSet::new();
        for e in events {
            if let Some(r) = self.recording.lock().unwrap().as_mut() {
                r.push(e);
            }
            let Input::Key { k, down: pressed } = e.input else { continue };
            if !pressed {
                down.remove(&k);
            } else if !down.insert(k) {
                continue; // auto-repeat
            }
            if pressed && self.choosing_key.swap(false, SeqCst) {
                self.tell(Msg::KeyChosen(k));
                continue;
            }
            let s = self.settings.lock().unwrap().clone();
            if k == s.run_key && !self.is_recording() {
                match (s.hold_to_run, pressed) {
                    (true, true) => self.run(false),
                    (true, false) => self.stop(),
                    (false, true) if self.running().is_some() => self.stop(),
                    (false, true) => self.run(false),
                    _ => {}
                }
            } else if pressed && k == s.record_key && self.running().is_none() {
                if self.is_recording() { self.record_stop(false) } else { self.record_start() }
            } else if pressed && k == s.spot_key && self.running().is_none() && !self.is_recording() {
                self.tell(Msg::Spot(platform::cursor()));
            } else if pressed && k == Key::Escape {
                self.tell(Msg::Escape);
            }
        }
    }

    pub fn running(&self) -> Option<Arc<Control>> {
        self.run.lock().unwrap().clone()
    }
    pub fn is_recording(&self) -> bool {
        self.recording.lock().unwrap().is_some()
    }
    pub fn recorded_so_far(&self) -> usize {
        self.recording.lock().unwrap().as_ref().map_or(0, |r| {
            r.iter()
                .filter(|e| matches!(e.input, Input::Button { down: true, .. } | Input::Key { down: true, .. }))
                .count()
        })
    }

    /// `by_button`: started in the window rather than with the shortcut, so the
    /// pointer and keyboard are still on Clickreel itself.
    pub fn run(self: &Arc<Self>, by_button: bool) {
        let mut slot = self.run.lock().unwrap();
        if slot.is_some() {
            return;
        }
        let mut p = self.profile.lock().unwrap().clone();
        let s = self.settings.lock().unwrap().clone();
        if let Some(m) = p.problem(&s.reserved()) {
            return self.tell(Msg::Problem(m));
        }
        if !platform::allowed() {
            return self.tell(Msg::Problem("macOS hasn't given Clickreel permission to click yet.".into()));
        }
        if by_button && p.start.at_time.is_none() && acts_where_you_are(&p) {
            p.start.delay_ms = p.start.delay_ms.max(BUTTON_DELAY_MS);
        }
        let ctl = Arc::new(Control::default());
        *slot = Some(ctl.clone());
        drop(slot);
        let hub = self.clone();
        std::thread::spawn(move || {
            hub.tell(Msg::Started);
            if s.minimise {
                hub.ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            match platform::Out::new() {
                Ok(mut out) => engine::run(&p, &mut out, &ctl),
                Err(m) => hub.tell(Msg::Problem(m)),
            }
            *hub.run.lock().unwrap() = None;
            if s.minimise {
                hub.ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            }
            hub.tell(Msg::Finished);
        });
    }

    pub fn stop(&self) {
        if let Some(c) = self.running() {
            c.stop();
        }
    }

    /// For closing the app: stop, and wait until everything held is let go.
    pub fn shut_down(&self) {
        self.stop();
        for _ in 0..100 {
            if self.running().is_none() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn record_start(&self) {
        if !platform::allowed() {
            return self.tell(Msg::Problem("macOS hasn't given Clickreel permission to record yet.".into()));
        }
        *self.recording.lock().unwrap() = Some(vec![]);
        self.ctx.request_repaint();
    }

    pub fn record_stop(&self, by_button: bool) {
        let Some(mut events) = self.recording.lock().unwrap().take() else { return };
        if by_button {
            recorder::drop_last_press(&mut events);
        }
        let keys = self.settings.lock().unwrap().reserved();
        self.tell(Msg::Recorded(recorder::to_steps(&events, &keys)));
    }
}

/// Whether anything in the profile happens at the pointer or in the active window.
fn acts_where_you_are(p: &Profile) -> bool {
    match p.mode {
        Mode::Quick => p.quick.at.is_none(),
        Mode::Sequence => p.steps.iter().filter(|s| s.enabled).any(|s| {
            matches!(s.action, Action::Click { at: None, .. } | Action::Scroll { at: None, .. } | Action::Key { .. })
        }),
    }
}
