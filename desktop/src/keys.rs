//! One table of keyboard keys with the code each system uses for them.
//! Codes describe physical keys, so games that read scan codes respond too.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

macro_rules! keys {
    ($($id:ident $label:literal $vk:literal $mac:literal $evdev:literal;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum Key { $($id),* }
        impl Key {
            pub const ALL: &'static [Key] = &[$(Key::$id),*];
            /// Name used in saved files.
            pub fn id(self) -> &'static str { match self { $(Key::$id => stringify!($id)),* } }
            /// Name shown to people.
            pub fn label(self) -> &'static str { match self { $(Key::$id => $label),* } }
            #[allow(dead_code)]
            pub fn vk(self) -> u16 { match self { $(Key::$id => $vk),* } }
            /// `None` when Mac keyboards have no such key.
            #[allow(dead_code)]
            pub fn mac(self) -> Option<u16> {
                let c: u16 = match self { $(Key::$id => $mac),* };
                (c != 0xFFFF).then_some(c)
            }
            #[allow(dead_code)]
            pub fn evdev(self) -> u8 { match self { $(Key::$id => $evdev),* } }
        }
    };
}

keys! {
    A "A" 0x41 0x00 30; B "B" 0x42 0x0B 48; C "C" 0x43 0x08 46; D "D" 0x44 0x02 32;
    E "E" 0x45 0x0E 18; F "F" 0x46 0x03 33; G "G" 0x47 0x05 34; H "H" 0x48 0x04 35;
    I "I" 0x49 0x22 23; J "J" 0x4A 0x26 36; K "K" 0x4B 0x28 37; L "L" 0x4C 0x25 38;
    M "M" 0x4D 0x2E 50; N "N" 0x4E 0x2D 49; O "O" 0x4F 0x1F 24; P "P" 0x50 0x23 25;
    Q "Q" 0x51 0x0C 16; R "R" 0x52 0x0F 19; S "S" 0x53 0x01 31; T "T" 0x54 0x11 20;
    U "U" 0x55 0x20 22; V "V" 0x56 0x09 47; W "W" 0x57 0x0D 17; X "X" 0x58 0x07 45;
    Y "Y" 0x59 0x10 21; Z "Z" 0x5A 0x06 44;
    Num0 "0" 0x30 0x1D 11; Num1 "1" 0x31 0x12 2; Num2 "2" 0x32 0x13 3; Num3 "3" 0x33 0x14 4;
    Num4 "4" 0x34 0x15 5; Num5 "5" 0x35 0x17 6; Num6 "6" 0x36 0x16 7; Num7 "7" 0x37 0x1A 8;
    Num8 "8" 0x38 0x1C 9; Num9 "9" 0x39 0x19 10;
    Space "Space" 0x20 0x31 57; Enter "Enter" 0x0D 0x24 28; Tab "Tab" 0x09 0x30 15;
    Escape "Esc" 0x1B 0x35 1; Backspace "Backspace" 0x08 0x33 14; Delete "Delete" 0x2E 0x75 111;
    Insert "Insert" 0x2D 0x72 110; Home "Home" 0x24 0x73 102; End "End" 0x23 0x77 107;
    PageUp "Page Up" 0x21 0x74 104; PageDown "Page Down" 0x22 0x79 109;
    Up "Up arrow" 0x26 0x7E 103; Down "Down arrow" 0x28 0x7D 108;
    Left "Left arrow" 0x25 0x7B 105; Right "Right arrow" 0x27 0x7C 106;
    LeftShift "Left Shift" 0xA0 0x38 42; RightShift "Right Shift" 0xA1 0x3C 54;
    LeftCtrl "Left Ctrl" 0xA2 0x3B 29; RightCtrl "Right Ctrl" 0xA3 0x3E 97;
    LeftAlt "Left Alt" 0xA4 0x3A 56; RightAlt "Right Alt" 0xA5 0x3D 100;
    LeftMeta "Left Win/Cmd" 0x5B 0x37 125; RightMeta "Right Win/Cmd" 0x5C 0x36 126;
    CapsLock "Caps Lock" 0x14 0x39 58;
    F1 "F1" 0x70 0x7A 59; F2 "F2" 0x71 0x78 60; F3 "F3" 0x72 0x63 61; F4 "F4" 0x73 0x76 62;
    F5 "F5" 0x74 0x60 63; F6 "F6" 0x75 0x61 64; F7 "F7" 0x76 0x62 65; F8 "F8" 0x77 0x64 66;
    F9 "F9" 0x78 0x65 67; F10 "F10" 0x79 0x6D 68; F11 "F11" 0x7A 0x67 87; F12 "F12" 0x7B 0x6F 88;
    Minus "-" 0xBD 0x1B 12; Equal "=" 0xBB 0x18 13; LeftBracket "[" 0xDB 0x21 26;
    RightBracket "]" 0xDD 0x1E 27; Backslash "\\" 0xDC 0x2A 43; Semicolon ";" 0xBA 0x29 39;
    Quote "'" 0xDE 0x27 40; Backquote "`" 0xC0 0x32 41; Comma "," 0xBC 0x2B 51;
    Period "." 0xBE 0x2F 52; Slash "/" 0xBF 0x2C 53;
    Pad0 "Numpad 0" 0x60 0x52 82; Pad1 "Numpad 1" 0x61 0x53 79; Pad2 "Numpad 2" 0x62 0x54 80;
    Pad3 "Numpad 3" 0x63 0x55 81; Pad4 "Numpad 4" 0x64 0x56 75; Pad5 "Numpad 5" 0x65 0x57 76;
    Pad6 "Numpad 6" 0x66 0x58 77; Pad7 "Numpad 7" 0x67 0x59 71; Pad8 "Numpad 8" 0x68 0x5B 72;
    Pad9 "Numpad 9" 0x69 0x5C 73; PadAdd "Numpad +" 0x6B 0x45 78; PadSubtract "Numpad -" 0x6D 0x4E 74;
    PadMultiply "Numpad *" 0x6A 0x43 55; PadDivide "Numpad /" 0x6F 0x4B 98; PadDecimal "Numpad ." 0x6E 0x41 83;
    ScrollLock "Scroll Lock" 0x91 0xFFFF 70; Pause "Pause" 0x13 0xFFFF 119;
}

impl Key {
    pub fn from_id(id: &str) -> Option<Key> {
        Key::ALL.iter().copied().find(|k| k.id() == id)
    }
    #[cfg(windows)]
    pub fn from_vk(vk: u16) -> Option<Key> {
        Key::ALL.iter().copied().find(|k| k.vk() == vk)
    }
    #[cfg(target_os = "macos")]
    pub fn from_mac(code: u16) -> Option<Key> {
        Key::ALL.iter().copied().find(|k| k.mac() == Some(code))
    }
    #[cfg(target_os = "linux")]
    pub fn from_evdev(code: u8) -> Option<Key> {
        Key::ALL.iter().copied().find(|k| k.evdev() == code)
    }
}

impl Serialize for Key {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.id())
    }
}
impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let id = String::deserialize(d)?;
        Key::from_id(&id).ok_or_else(|| serde::de::Error::custom(format!("unknown key \"{id}\"")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn codes_are_unique() {
        let n = Key::ALL.len();
        assert_eq!(Key::ALL.iter().map(|k| k.vk()).collect::<HashSet<_>>().len(), n);
        assert_eq!(Key::ALL.iter().map(|k| k.evdev()).collect::<HashSet<_>>().len(), n);
        let mac: Vec<_> = Key::ALL.iter().filter_map(|k| k.mac()).collect();
        assert_eq!(mac.iter().collect::<HashSet<_>>().len(), mac.len());
    }
}
