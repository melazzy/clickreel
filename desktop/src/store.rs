//! Keeps profiles and settings on disk between launches.

use crate::keys::Key;
use crate::model::{FORMAT, Profile};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Look {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub run_key: Key,
    pub record_key: Key,
    pub spot_key: Key,
    /// Run only while the start key is held, instead of switching on and off.
    pub hold_to_run: bool,
    pub on_top: bool,
    pub minimise: bool,
    pub look: Look,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            run_key: Key::F6,
            record_key: Key::F7,
            spot_key: Key::F8,
            hold_to_run: false,
            on_top: false,
            minimise: false,
            look: Look::System,
        }
    }
}
impl Settings {
    pub fn reserved(&self) -> [Key; 3] {
        [self.run_key, self.record_key, self.spot_key]
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub settings: Settings,
    pub current: usize,
    pub profiles: Vec<Profile>,
}
impl Default for Library {
    fn default() -> Self {
        Library { settings: Settings::default(), current: 0, profiles: vec![Profile::default()] }
    }
}

fn file() -> Option<PathBuf> {
    let var = |n: &str| std::env::var_os(n).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dir = if cfg!(windows) {
        var("APPDATA")?.join("Clickreel")
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Application Support/Clickreel")
    } else {
        var("XDG_CONFIG_HOME").or_else(|| Some(var("HOME")?.join(".config")))?.join(FORMAT)
    };
    Some(dir.join("library.json"))
}

/// Loads the library, and a message if something was wrong with it.
pub fn load() -> (Library, Option<String>) {
    let Some(path) = file() else { return (Library::default(), None) };
    let Ok(text) = std::fs::read_to_string(&path) else { return (Library::default(), None) };
    match serde_json::from_str::<Library>(&text) {
        Ok(mut l) => {
            if l.profiles.is_empty() {
                l.profiles.push(Profile::default());
            }
            l.profiles.iter_mut().for_each(Profile::tidy);
            l.current = l.current.min(l.profiles.len() - 1);
            (l, None)
        }
        Err(_) => {
            let kept = path.with_extension("damaged.json");
            let _ = std::fs::rename(&path, &kept);
            let m = format!("Your saved profiles couldn't be read. The old file was kept as {}.", kept.display());
            (Library::default(), Some(m))
        }
    }
}

pub fn save(l: &Library) -> Result<(), String> {
    let go = || -> std::io::Result<()> {
        let path = file().ok_or(std::io::ErrorKind::NotFound)?;
        std::fs::create_dir_all(path.parent().expect("always in a folder"))?;
        // Write beside it and swap, so a crash can't leave half a file.
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(l)?)?;
        std::fs::rename(tmp, path)
    };
    go().map_err(|e| format!("Couldn't save your profiles: {e}."))
}
