use super::Screen;
use crate::engine::Output;
use crate::keys::Key;
use crate::model::{Button, Point};
use crate::recorder::{Event, Input};
use core_foundation::base::TCFType;
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::runloop::{CFRunLoop, kCFRunLoopCommonModes, kCFRunLoopDefaultMode};
use core_foundation::string::{CFString, CFStringRef};
use core_graphics::display::CGDisplay;
use core_graphics::event::*;
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::geometry::CGPoint;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

/// Marks events we sent, so the listener can tell them from real ones.
const TAG: i64 = 0x434C_4B52;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
    static kAXTrustedCheckOptionPrompt: CFStringRef;
}

pub struct Out {
    source: CGEventSource,
    at: CGPoint,
    moved: Option<Instant>,
    /// Modifiers held by the running profile, so letters pressed with them combine.
    flags: CGEventFlags,
}

impl Out {
    pub fn new() -> Result<Out, String> {
        if !allowed() {
            return Err("macOS hasn't given Clickreel permission to click yet.".into());
        }
        let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
            .map_err(|_| "macOS refused to let Clickreel send clicks.".to_string())?;
        let c = cursor();
        Ok(Out { source, at: CGPoint::new(c.x as f64, c.y as f64), moved: None, flags: CGEventFlags::CGEventFlagNull })
    }
    fn post(&self, e: CGEvent) {
        e.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, TAG);
        e.set_flags(e.get_flags() | self.flags);
        e.post(CGEventTapLocation::HID);
    }
}

fn modifier(k: Key) -> Option<CGEventFlags> {
    Some(match k {
        Key::LeftShift | Key::RightShift => CGEventFlags::CGEventFlagShift,
        Key::LeftCtrl | Key::RightCtrl => CGEventFlags::CGEventFlagControl,
        Key::LeftAlt | Key::RightAlt => CGEventFlags::CGEventFlagAlternate,
        Key::LeftMeta | Key::RightMeta => CGEventFlags::CGEventFlagCommand,
        _ => return None,
    })
}

impl Output for Out {
    fn move_to(&mut self, p: Point, dragging: Option<Button>) {
        self.at = CGPoint::new(p.x as f64, p.y as f64);
        self.moved = Some(Instant::now());
        let (t, b) = match dragging {
            None => (CGEventType::MouseMoved, CGMouseButton::Left),
            Some(Button::Left) => (CGEventType::LeftMouseDragged, CGMouseButton::Left),
            Some(Button::Right) => (CGEventType::RightMouseDragged, CGMouseButton::Right),
            Some(Button::Middle) => (CGEventType::OtherMouseDragged, CGMouseButton::Center),
        };
        if let Ok(e) = CGEvent::new_mouse_event(self.source.clone(), t, self.at, b) {
            self.post(e);
        }
    }

    fn button(&mut self, b: Button, down: bool, count: u32) {
        let (t, b) = match (b, down) {
            (Button::Left, true) => (CGEventType::LeftMouseDown, CGMouseButton::Left),
            (Button::Left, false) => (CGEventType::LeftMouseUp, CGMouseButton::Left),
            (Button::Right, true) => (CGEventType::RightMouseDown, CGMouseButton::Right),
            (Button::Right, false) => (CGEventType::RightMouseUp, CGMouseButton::Right),
            (Button::Middle, true) => (CGEventType::OtherMouseDown, CGMouseButton::Center),
            (Button::Middle, false) => (CGEventType::OtherMouseUp, CGMouseButton::Center),
        };
        // Press where the pointer is now, since the person may have moved it.
        // Right after our own move, though, the system may not have caught up.
        if self.moved.is_none_or(|t| t.elapsed() > Duration::from_millis(50)) {
            let c = cursor();
            self.at = CGPoint::new(c.x as f64, c.y as f64);
        }
        if let Ok(e) = CGEvent::new_mouse_event(self.source.clone(), t, self.at, b) {
            e.set_integer_value_field(EventField::MOUSE_EVENT_CLICK_STATE, count as i64);
            self.post(e);
        }
    }

    fn scroll(&mut self, notches: i32) {
        if let Ok(e) = CGEvent::new_scroll_event(self.source.clone(), ScrollEventUnit::LINE, 1, -notches, 0, 0) {
            self.post(e);
        }
    }

    fn key(&mut self, k: Key, down: bool) {
        let Some(code) = k.mac() else { return };
        if let Some(f) = modifier(k) {
            self.flags.set(f, down);
        }
        if let Ok(e) = CGEvent::new_keyboard_event(self.source.clone(), code, down) {
            self.post(e);
        }
    }
}

pub fn cursor() -> Point {
    CGEventSource::new(CGEventSourceStateID::CombinedSessionState)
        .and_then(CGEvent::new)
        .map(|e| e.location())
        .map_or(Point::default(), |p| Point { x: p.x.round() as i32, y: p.y.round() as i32 })
}

pub fn screens() -> Vec<Screen> {
    CGDisplay::active_displays()
        .unwrap_or_default()
        .into_iter()
        .map(|id| {
            let b = CGDisplay::new(id).bounds();
            Screen { x: b.origin.x as i32, y: b.origin.y as i32, w: b.size.width as i32, h: b.size.height as i32 }
        })
        .collect()
}

fn translate(kind: CGEventType, e: &CGEvent) -> Option<Input> {
    if e.get_integer_value_field(EventField::EVENT_SOURCE_USER_DATA) == TAG {
        return None;
    }
    let l = e.location();
    let at = Point { x: l.x.round() as i32, y: l.y.round() as i32 };
    let btn = |b, down| Some(Input::Button { b, down, at });
    let key = || Key::from_mac(e.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE) as u16);
    let middle = || e.get_integer_value_field(EventField::MOUSE_EVENT_BUTTON_NUMBER) == 2;
    match kind {
        CGEventType::LeftMouseDown => btn(Button::Left, true),
        CGEventType::LeftMouseUp => btn(Button::Left, false),
        CGEventType::RightMouseDown => btn(Button::Right, true),
        CGEventType::RightMouseUp => btn(Button::Right, false),
        CGEventType::OtherMouseDown if middle() => btn(Button::Middle, true),
        CGEventType::OtherMouseUp if middle() => btn(Button::Middle, false),
        CGEventType::ScrollWheel => {
            let n = -e.get_integer_value_field(EventField::SCROLL_WHEEL_EVENT_DELTA_AXIS_1) as i32;
            (n != 0).then_some(Input::Scroll { notches: n, at })
        }
        CGEventType::KeyDown => key().map(|k| Input::Key { k, down: true }),
        CGEventType::KeyUp => key().map(|k| Input::Key { k, down: false }),
        // Modifiers only report that something changed. The low bits of the
        // flags say which of the left and right keys are down now.
        CGEventType::FlagsChanged => {
            let k = key()?;
            let bit = match k {
                Key::LeftCtrl => 0x1,
                Key::LeftShift => 0x2,
                Key::RightShift => 0x4,
                Key::LeftMeta => 0x8,
                Key::RightMeta => 0x10,
                Key::LeftAlt => 0x20,
                Key::RightAlt => 0x40,
                Key::RightCtrl => 0x2000,
                _ => return None,
            };
            Some(Input::Key { k, down: e.get_flags().bits() & bit != 0 })
        }
        _ => None,
    }
}

/// Reports real mouse and keyboard use, in any app, once permission is given.
pub fn listen(tx: Sender<Event>) {
    std::thread::spawn(move || {
        loop {
            if !allowed() {
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }
            let tx = tx.clone();
            let tap = CGEventTap::new(
                CGEventTapLocation::Session,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::Default,
                vec![
                    CGEventType::LeftMouseDown,
                    CGEventType::LeftMouseUp,
                    CGEventType::RightMouseDown,
                    CGEventType::RightMouseUp,
                    CGEventType::OtherMouseDown,
                    CGEventType::OtherMouseUp,
                    CGEventType::ScrollWheel,
                    CGEventType::KeyDown,
                    CGEventType::KeyUp,
                    CGEventType::FlagsChanged,
                ],
                move |_, kind, e| {
                    if let Some(input) = translate(kind, e) {
                        let _ = tx.send(Event { when: Instant::now(), input });
                    }
                    CallbackResult::Keep
                },
            );
            if let Ok(tap) = tap
                && let Ok(src) = tap.mach_port().create_runloop_source(0)
            {
                let rl = CFRunLoop::get_current();
                unsafe { rl.add_source(&src, kCFRunLoopCommonModes) };
                // macOS switches a tap off if it is ever slow, so switch it back
                // on each second. Let go of it if permission is taken away:
                // keeping it then would block the person's own clicks.
                while allowed() {
                    tap.enable();
                    unsafe { CFRunLoop::run_in_mode(kCFRunLoopDefaultMode, Duration::from_secs(1), false) };
                }
                unsafe { rl.remove_source(&src, kCFRunLoopCommonModes) };
            }
            std::thread::sleep(Duration::from_secs(1));
        }
    });
}

unsafe extern "C" {
    fn pthread_self() -> *mut std::ffi::c_void;
    fn pthread_mach_thread_np(thread: *mut std::ffi::c_void) -> u32;
    fn thread_policy_set(thread: u32, flavor: u32, info: *const u32, count: u32) -> i32;
    fn mach_timebase_info(info: *mut [u32; 2]) -> i32;
}

/// Asks for the calling thread to be woken on time. The engine runs on it.
/// macOS delays the timers of ordinary threads to save power; the threads that
/// play sound use this same setting to avoid that.
pub fn steady_timing() {
    const THREAD_TIME_CONSTRAINT_POLICY: u32 = 2;
    let mut base = [0u32; 2];
    unsafe {
        if mach_timebase_info(&mut base) != 0 || base[0] == 0 {
            return;
        }
        let ticks = |us: u64| (us * 1000 * base[1] as u64 / base[0] as u64) as u32;
        // No fixed rhythm; up to 1 ms of work, done within 3 ms; may be interrupted.
        let policy = [0, ticks(1000), ticks(3000), 1];
        thread_policy_set(pthread_mach_thread_np(pthread_self()), THREAD_TIME_CONSTRAINT_POLICY, policy.as_ptr(), 4);
    }
}

/// Keeps macOS from slowing the app down while its window is hidden.
pub fn prepare() {
    use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
    let a = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiatedAllowingIdleSystemSleep | NSActivityOptions::LatencyCritical,
        &NSString::from_str("Clicking on time"),
    );
    std::mem::forget(a);
}

pub fn allowed() -> bool {
    unsafe { AXIsProcessTrusted() }
}

/// Shows the macOS dialog that leads to Privacy & Security > Accessibility.
pub fn ask_permission() {
    unsafe {
        let k = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
        let d = CFDictionary::from_CFType_pairs(&[(k.as_CFType(), CFBoolean::true_value().as_CFType())]);
        AXIsProcessTrustedWithOptions(d.as_concrete_TypeRef());
    }
}
