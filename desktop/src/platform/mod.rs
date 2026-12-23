//! Everything that differs between systems: sending input, watching input,
//! and asking where the pointer and screens are.

#[cfg_attr(windows, path = "windows.rs")]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(target_os = "linux", path = "linux.rs")]
mod imp;
pub use imp::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Screen {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Output;
    use crate::keys::Key;
    use crate::model::{Button, Point};
    use crate::recorder::Input;
    use std::time::Duration;

    /// Moves the pointer and presses keys for real, so it only runs when asked:
    /// `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn real_pointer_and_listener() {
        assert!(!screens().is_empty());
        if !allowed() {
            println!("SKIPPED: this Mac hasn't given the terminal Accessibility permission");
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        listen(tx);
        std::thread::sleep(Duration::from_millis(1500));
        let mut out = Out::new().unwrap();
        let s = screens()[0];
        let pause = || std::thread::sleep(Duration::from_millis(100));
        for (dx, dy) in [(301, 303), (407, 211), (s.w - 3, s.h / 2 + 1)] {
            let p = Point { x: s.x + dx, y: s.y + dy };
            out.move_to(p, None);
            pause();
            assert_eq!(cursor(), p);
        }
        out.key(Key::F9, true);
        out.key(Key::F9, false);
        out.scroll(1);
        out.button(Button::Middle, true, 1);
        out.button(Button::Middle, false, 1);
        pause();
        let ours = rx.try_iter().filter(|e| !matches!(e.input, Input::Scroll { .. })).count();
        assert_eq!(ours, 0, "the listener must not hear what we send");
    }
}
