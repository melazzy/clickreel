use super::Screen;
use crate::engine::Output;
use crate::keys::Key;
use crate::model::{Button, Point};
use crate::recorder::{Event, Input};
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::sync::OnceLock;
use std::time::Instant;
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentThread, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION, PROCESS_POWER_THROTTLING_STATE, ProcessPowerThrottling,
    SetProcessInformation, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Marks events we sent, so the listener can tell them from real ones.
const TAG: usize = 0x434C_4B52;

pub struct Out;

impl Out {
    pub fn new() -> Result<Out, String> {
        Ok(Out)
    }
}

fn send(i: INPUT) {
    unsafe { SendInput(1, &i, size_of::<INPUT>() as i32) };
}
fn mouse(flags: u32, dx: i32, dy: i32, data: i32) {
    send(INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: TAG },
        },
    });
}

impl Output for Out {
    fn move_to(&mut self, p: Point, _: Option<Button>) {
        let (vx, vy, vw, vh) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1),
                GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1),
            )
        };
        // Windows turns 0..65535 back into pixels by rounding down, so round
        // up here to land on exactly the pixel asked for.
        let norm = |v: i32, origin: i32, size: i32| {
            let v = (v - origin).clamp(0, size - 1) as i64;
            ((v * 65536 + size as i64 - 1) / size as i64) as i32
        };
        mouse(
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
            norm(p.x, vx, vw),
            norm(p.y, vy, vh),
            0,
        );
    }

    fn button(&mut self, b: Button, down: bool, _: u32) {
        // SendInput presses physical buttons, so for people who have swapped
        // them, "left" has to be sent as the right one to act as a main click.
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        let b = match b {
            Button::Left if swapped => Button::Right,
            Button::Right if swapped => Button::Left,
            b => b,
        };
        let f = match (b, down) {
            (Button::Left, true) => MOUSEEVENTF_LEFTDOWN,
            (Button::Left, false) => MOUSEEVENTF_LEFTUP,
            (Button::Right, true) => MOUSEEVENTF_RIGHTDOWN,
            (Button::Right, false) => MOUSEEVENTF_RIGHTUP,
            (Button::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
            (Button::Middle, false) => MOUSEEVENTF_MIDDLEUP,
        };
        mouse(f, 0, 0, 0);
    }

    fn scroll(&mut self, notches: i32) {
        mouse(MOUSEEVENTF_WHEEL, 0, 0, -notches * WHEEL_DELTA as i32);
    }

    fn key(&mut self, k: Key, down: bool) {
        use Key::*;
        let extended = matches!(
            k,
            Delete | Insert | Home | End | PageUp | PageDown | Up | Down | Left | Right | RightCtrl | RightAlt
                | LeftMeta | RightMeta | PadDivide
        );
        let vk = k.vk();
        // Both the key code and the scan code: programs use one, many games the other.
        let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
        let flags =
            if extended { KEYEVENTF_EXTENDEDKEY } else { 0 } | if down { 0 } else { KEYEVENTF_KEYUP };
        send(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: TAG } },
        });
    }
}

pub fn cursor() -> Point {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    Point { x: p.x, y: p.y }
}

pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn each(_: HMONITOR, _: HDC, r: *mut RECT, out: LPARAM) -> i32 {
        unsafe {
            let r = &*r;
            (*(out as *mut Vec<Screen>)).push(Screen {
                x: r.left,
                y: r.top,
                w: r.right - r.left,
                h: r.bottom - r.top,
            });
        }
        1
    }
    let mut v: Vec<Screen> = vec![];
    unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(each), &mut v as *mut _ as LPARAM) };
    v
}

static EVENTS: OnceLock<Sender<Event>> = OnceLock::new();
static WHEEL: AtomicI32 = AtomicI32::new(0);

fn emit(input: Input) {
    if let Some(tx) = EVENTS.get() {
        let _ = tx.send(Event { when: Instant::now(), input });
    }
}

unsafe extern "system" fn on_mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 && w as u32 != WM_MOUSEMOVE {
        let m = unsafe { &*(l as *const MSLLHOOKSTRUCT) };
        if m.dwExtraInfo != TAG {
            let at = Point { x: m.pt.x, y: m.pt.y };
            let btn = |b, down| emit(Input::Button { b, down, at });
            match w as u32 {
                WM_LBUTTONDOWN => btn(Button::Left, true),
                WM_LBUTTONUP => btn(Button::Left, false),
                WM_RBUTTONDOWN => btn(Button::Right, true),
                WM_RBUTTONUP => btn(Button::Right, false),
                WM_MBUTTONDOWN => btn(Button::Middle, true),
                WM_MBUTTONUP => btn(Button::Middle, false),
                WM_MOUSEWHEEL => {
                    // Touchpads send fractions of a notch; add them up.
                    let total = WHEEL.load(Relaxed) + ((m.mouseData >> 16) as i16) as i32;
                    let notches = total / WHEEL_DELTA as i32;
                    WHEEL.store(total % WHEEL_DELTA as i32, Relaxed);
                    if notches != 0 {
                        emit(Input::Scroll { notches: -notches, at });
                    }
                }
                _ => {}
            }
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, w, l) }
}

unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 {
        let k = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
        if k.dwExtraInfo != TAG
            && let Some(key) = Key::from_vk(k.vkCode as u16)
        {
            emit(Input::Key { k: key, down: matches!(w as u32, WM_KEYDOWN | WM_SYSKEYDOWN) });
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, w, l) }
}

/// Reports real mouse and keyboard use, in any app, for as long as we run.
pub fn listen(tx: Sender<Event>) {
    let _ = EVENTS.set(tx);
    std::thread::spawn(|| unsafe {
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let module = GetModuleHandleW(std::ptr::null());
        SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), module, 0);
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), module, 0);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {}
    });
}

/// Asks for the calling thread to be woken on time. The engine runs on it.
pub fn steady_timing() {
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
}

/// Windows 11 makes timers coarse for minimised windows, which is exactly when
/// a clicker is working. Ask it not to.
pub fn prepare() {
    let s = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION,
        StateMask: 0,
    };
    unsafe {
        SetProcessInformation(
            GetCurrentProcess(),
            ProcessPowerThrottling,
            &s as *const _ as *const _,
            size_of_val(&s) as u32,
        )
    };
}

pub fn allowed() -> bool {
    true
}
pub fn ask_permission() {}
