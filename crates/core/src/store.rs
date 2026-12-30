//! Where profiles live: %APPDATA%\Layerkey. A profile's name is its file name.

use crate::profile::Profile;
use serde::{Deserialize, Serialize};
use std::{env, fs, io, path::PathBuf};

const MAX_FILE: u64 = 1024 * 1024;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Settings {
    pub profile: String,
    pub on: bool,
}

pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// Opens the user's folder, and adds a first profile if there is none.
    /// `LAYERKEY_DIR` points it elsewhere for tests.
    pub fn open() -> io::Result<Self> {
        let dir = match env::var_os("LAYERKEY_DIR") {
            Some(dir) => PathBuf::from(dir),
            None => PathBuf::from(env::var_os("APPDATA").ok_or(io::ErrorKind::NotFound)?).join("Layerkey"),
        };
        Store::at(dir)
    }

    pub fn at(dir: PathBuf) -> io::Result<Self> {
        let store = Store { dir };
        fs::create_dir_all(store.dir.join("profiles"))?;
        if store.names().is_empty() {
            store.save("My 60%", &Profile::starter())?;
        }
        Ok(store)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join("profiles").join(format!("{name}.json"))
    }

    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.dir.join("profiles"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|f| f.file_name().to_str()?.strip_suffix(".json").map(str::to_owned))
            .collect();
        names.sort_by_key(|n| n.to_lowercase());
        names
    }

    /// The saved settings. Falls back to the first profile if the chosen one is gone.
    pub fn settings(&self) -> Settings {
        let saved = fs::read_to_string(self.dir.join("settings.json")).ok();
        let mut settings: Settings = saved
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Settings { profile: String::new(), on: true });
        let names = self.names();
        if !names.contains(&settings.profile) {
            settings.profile = names.into_iter().next().unwrap_or_default();
        }
        settings
    }

    pub fn save_settings(&self, settings: &Settings) -> io::Result<()> {
        self.write(self.dir.join("settings.json"), &serde_json::to_string_pretty(settings)?)
    }

    pub fn load(&self, name: &str) -> Result<Profile, String> {
        read_profile(&self.path(name))
    }

    pub fn save(&self, name: &str, profile: &Profile) -> io::Result<()> {
        self.write(self.path(name), &profile.to_json())
    }

    pub fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        fs::rename(self.path(from), self.path(to))
    }

    pub fn delete(&self, name: &str) -> io::Result<()> {
        fs::remove_file(self.path(name))
    }

    /// Turns any text into a free profile name: "Games", then "Games 2", and so on.
    pub fn free_name(&self, wanted: &str) -> String {
        let base = clean_name(wanted);
        let names: Vec<String> = self.names().iter().map(|n| n.to_lowercase()).collect();
        let free = |name: &String| !names.contains(&name.to_lowercase());
        std::iter::once(base.clone()).chain((2..).map(|i| format!("{base} {i}"))).find(free).unwrap()
    }

    /// Writes to a second file first, so a crash can't leave half a profile.
    fn write(&self, path: PathBuf, text: &str) -> io::Result<()> {
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, text)?;
        fs::rename(temporary, path)
    }
}

/// Reads a profile from anywhere, such as one a friend shared.
pub fn read_profile(path: &std::path::Path) -> Result<Profile, String> {
    if fs::metadata(path).map_err(|e| e.to_string())?.len() > MAX_FILE {
        return Err("the file is too big to be a profile".into());
    }
    Profile::from_json(&fs::read_to_string(path).map_err(|e| e.to_string())?)
}

/// Removes what Windows doesn't allow in file names.
pub fn clean_name(name: &str) -> String {
    let kept: String = name.chars().filter(|c| !c.is_control() && !r#"\/:*?"<>|"#.contains(*c)).take(40).collect();
    let kept = kept.trim().trim_end_matches('.').trim();
    let device = kept.split('.').next().unwrap_or_default().trim().to_uppercase();
    let numbered = |p| device.strip_prefix(p).is_some_and(|n: &str| n.chars().count() == 1);
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&&*device) || numbered("COM") || numbered("LPT");
    if kept.is_empty() || reserved { "Profile".into() } else { kept.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_store_has_a_working_profile() {
        let dir = env::temp_dir().join(format!("layerkey-test-{}", std::process::id()));
        let store = Store::at(dir.clone()).unwrap();
        let mut settings = store.settings();
        assert_eq!((settings.profile.as_str(), settings.on), ("My 60%", true));
        assert_eq!(store.load("My 60%"), Ok(Profile::starter()));
        assert_eq!(store.free_name("my 60%"), "my 60% 2");

        store.rename("My 60%", "Work").unwrap();
        assert_eq!(store.settings().profile, "Work");
        settings.on = false;
        settings.profile = "Work".into();
        store.save_settings(&settings).unwrap();
        assert_eq!(store.settings(), settings);
        store.delete("Work").unwrap();
        assert!(store.names().is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn names_are_safe_file_names() {
        assert_eq!(clean_name(r"..\..\evil"), "....evil");
        assert_eq!(clean_name("  My: 60%?  "), "My 60%");
        for bad in ["", "...", "nul", "COM1", "con.txt", "/"] {
            assert_eq!(clean_name(bad), "Profile", "{bad}");
        }
    }
}
