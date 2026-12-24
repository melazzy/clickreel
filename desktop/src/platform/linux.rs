//! Linux with X11. Not one of the released versions, but it lets the whole app
//! be run and tested on an ordinary build server.

use super::Screen;
use crate::engine::Output;
use crate::keys::Key;
use crate::model::{Button, Point};
use crate::recorder::{Event, Input};
use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::mpsc::Sender;
use std::time::Instant;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ConnectionExt as _, KEY_PRESS_EVENT, KEY_RELEASE_EVENT,
    MOTION_NOTIFY_EVENT,
};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::protocol::{Event as XEvent, xinput};
use x11rb::rust_connection::RustConnection;

/// Events we sent and haven't seen come back, so the listener can skip them.
static SENT: Mutex<VecDeque<(u8, u8)>> = Mutex::new(VecDeque::new());

pub struct Out {
    c: RustConnection,
    root: u32,
}

impl Out {
    pub fn new() -> Result<Out, String> {
        let (c, n) = x11rb::connect(None).map_err(|e| format!("Couldn't reach the X server: {e}."))?;
        let root = c.setup().roots[n].root;
        Ok(Out { c, root })
    }
    fn fake(&self, kind: u8, detail: u8, p: Point) {
        if kind != MOTION_NOTIFY_EVENT {
            let mut s = SENT.lock().unwrap();
            s.push_back((kind, detail));
            if s.len() > 256 {
                s.pop_front();
            }
        }
        let _ = self.c.xtest_fake_input(kind, detail, 0, self.root, p.x as i16, p.y as i16, 0);
        let _ = self.c.flush();
    }
}

impl Drop for Out {
    /// Closing the connection can throw away requests the server hasn't read,
    /// such as the last button release. Any reply means it has read them all.
    fn drop(&mut self) {
        let _ = self.c.get_input_focus().map(|r| r.reply());
    }
}

impl Output for Out {
    fn move_to(&mut self, p: Point, _: Option<Button>) {
        self.fake(MOTION_NOTIFY_EVENT, 0, p);
    }
    fn button(&mut self, b: Button, down: bool, _: u32) {
        let n = match b {
            Button::Left => 1,
            Button::Middle => 2,
            Button::Right => 3,
        };
        self.fake(if down { BUTTON_PRESS_EVENT } else { BUTTON_RELEASE_EVENT }, n, Point::default());
    }
    fn scroll(&mut self, notches: i32) {
        let n = if notches > 0 { 5 } else { 4 };
        for _ in 0..notches.abs() {
            self.fake(BUTTON_PRESS_EVENT, n, Point::default());
            self.fake(BUTTON_RELEASE_EVENT, n, Point::default());
        }
    }
    fn key(&mut self, k: Key, down: bool) {
        self.fake(if down { KEY_PRESS_EVENT } else { KEY_RELEASE_EVENT }, k.evdev() + 8, Point::default());
    }
}

fn pointer(c: &RustConnection, root: u32) -> Option<Point> {
    let r = c.query_pointer(root).ok()?.reply().ok()?;
    Some(Point { x: r.root_x as i32, y: r.root_y as i32 })
}

pub fn cursor() -> Point {
    Out::new().ok().and_then(|o| pointer(&o.c, o.root)).unwrap_or_default()
}

pub fn screens() -> Vec<Screen> {
    let Ok((c, n)) = x11rb::connect(None) else { return vec![] };
    let s = &c.setup().roots[n];
    vec![Screen { x: 0, y: 0, w: s.width_in_pixels as i32, h: s.height_in_pixels as i32 }]
}

pub fn listen(tx: Sender<Event>) {
    std::thread::spawn(move || {
        if let Err(e) = watch(tx) {
            eprintln!("Shortcuts and recording are off: {e}");
        }
    });
}

fn watch(tx: Sender<Event>) -> Result<(), Box<dyn std::error::Error>> {
    use xinput::{ConnectionExt as _, XIEventMask as M};
    let (c, n) = x11rb::connect(None)?;
    let root = c.setup().roots[n].root;
    c.xinput_xi_query_version(2, 2)?.reply()?;
    let mask = M::RAW_BUTTON_PRESS | M::RAW_BUTTON_RELEASE | M::RAW_KEY_PRESS | M::RAW_KEY_RELEASE;
    // Device 1 is "all master devices".
    c.xinput_xi_select_events(root, &[xinput::EventMask { deviceid: 1, mask: vec![mask] }])?.check()?;
    loop {
        let (kind, e) = match c.wait_for_event()? {
            XEvent::XinputRawButtonPress(e) => (BUTTON_PRESS_EVENT, e.detail as u8),
            XEvent::XinputRawButtonRelease(e) => (BUTTON_RELEASE_EVENT, e.detail as u8),
            XEvent::XinputRawKeyPress(e) => (KEY_PRESS_EVENT, e.detail as u8),
            XEvent::XinputRawKeyRelease(e) => (KEY_RELEASE_EVENT, e.detail as u8),
            _ => continue,
        };
        let mut sent = SENT.lock().unwrap();
        if let Some(i) = sent.iter().position(|s| *s == (kind, e)) {
            sent.remove(i);
            continue;
        }
        drop(sent);
        let down = kind == BUTTON_PRESS_EVENT || kind == KEY_PRESS_EVENT;
        let input = if kind == KEY_PRESS_EVENT || kind == KEY_RELEASE_EVENT {
            match Key::from_evdev(e.wrapping_sub(8)) {
                Some(k) => Input::Key { k, down },
                None => continue,
            }
        } else {
            let at = pointer(&c, root).unwrap_or_default();
            match e {
                1 => Input::Button { b: Button::Left, down, at },
                2 => Input::Button { b: Button::Middle, down, at },
                3 => Input::Button { b: Button::Right, down, at },
                4 | 5 if down => Input::Scroll { notches: if e == 5 { 1 } else { -1 }, at },
                _ => continue,
            }
        };
        if tx.send(Event { when: Instant::now(), input }).is_err() {
            return Ok(());
        }
    }
}

pub fn prepare() {}
pub fn steady_timing() {}
pub fn allowed() -> bool {
    true
}
pub fn ask_permission() {}
