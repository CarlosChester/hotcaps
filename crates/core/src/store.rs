//! Where profiles live: %APPDATA%\HotCaps. A profile's name is its file name.

use crate::mouse::MouseSettings;
use crate::profile::Profile;
use serde::{Deserialize, Serialize};
use std::{env, fs, io, path::PathBuf};

const MAX_FILE: u64 = 1024 * 1024;
/// How many letters a profile name can have.
const MAX_NAME: usize = 40;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Settings {
    pub profile: String,
    pub on: bool,
    #[serde(default)]
    pub mouse: MouseSettings,
}

pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// Opens the user's folder, and adds a first profile if there is none.
    pub fn open() -> io::Result<Self> {
        let dir = PathBuf::from(env::var_os("APPDATA").ok_or(io::ErrorKind::NotFound)?).join("HotCaps");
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
        let mut settings: Settings = saved.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or(Settings {
            profile: String::new(),
            on: true,
            mouse: Default::default(),
        });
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
        if !Store::is_clean(name) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "the name is not clean"));
        }
        self.write(self.path(name), &profile.to_json())
    }

    pub fn rename(&self, from: &str, to: &str) -> io::Result<()> {
        if !Store::is_clean(to) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "the name is not clean"));
        }
        // Refuse a name another profile already has, case-insensitive like Windows, which
        // ignores case for accented letters too. Renaming only the case of a profile's own
        // name is fine: fs::rename would silently overwrite the other.
        if self.names().iter().any(|n| n != from && n.to_lowercase() == to.to_lowercase()) {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, "a profile has this name"));
        }
        // If this is the active profile, keep it active under the new name.
        let saved: Option<Settings> =
            fs::read_to_string(self.dir.join("settings.json")).ok().and_then(|t| serde_json::from_str(&t).ok());
        let was_active = saved.as_ref().is_some_and(|s| s.profile.eq_ignore_ascii_case(from));
        fs::rename(self.path(from), self.path(to))?;
        if let Some(mut settings) = saved
            && was_active
        {
            // The on/off state stays the same; only the name follows.
            settings.profile = to.to_string();
            self.save_settings(&settings)?;
        }
        Ok(())
    }

    fn is_clean(name: &str) -> bool {
        clean_name(name) == name
    }

    pub fn delete(&self, name: &str) -> io::Result<()> {
        fs::remove_file(self.path(name))
    }

    /// Turns any text into a free profile name: "Games", then "Games 2", and so on.
    pub fn free_name(&self, wanted: &str) -> String {
        let base = clean_name(wanted);
        let names: Vec<String> = self.names().iter().map(|n| n.to_lowercase()).collect();
        let free = |name: &String| !names.contains(&name.to_lowercase());
        // A long name gets shorter, so the number still fits.
        let numbered = (2..).map(|i| {
            let number = format!(" {i}");
            let start: String = base.chars().take(MAX_NAME - number.len()).collect();
            start.trim_end().to_string() + &number
        });
        std::iter::once(base.clone()).chain(numbered).find(free).unwrap()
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

/// Removes what Windows doesn't allow in file names. Cleaning a cleaned name changes nothing.
pub fn clean_name(name: &str) -> String {
    let kept: String =
        name.chars().filter(|c| !c.is_control() && !r#"\/:*?"<>|"#.contains(*c)).take(MAX_NAME).collect();
    // Trim and drop trailing dots until stable, so "a . ." becomes "a" and stays "a".
    let mut kept = kept;
    loop {
        let next = kept.trim().trim_end_matches('.').trim().to_string();
        if next == kept {
            break;
        }
        kept = next;
    }
    // A name like "a.b" keeps its first part as the device name Windows checks.
    let device = kept.split('.').next().unwrap_or_default().trim().to_uppercase();
    let numbered = |p| device.strip_prefix(p).is_some_and(|n: &str| n.chars().count() == 1);
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&&*device) || numbered("COM") || numbered("LPT");
    if kept.is_empty() || reserved { "Profile".to_string() } else { kept }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rng;
    use crate::keys::key;

    /// A small profile with one binding, distinct from the starter.
    fn profile_with_key(from: crate::keys::Key, to: crate::keys::Key) -> Profile {
        let mut profile = Profile::empty(crate::keyboard::Keyboard {
            size: crate::keyboard::Size::P60,
            shape: crate::keyboard::Shape::Ansi,
        });
        profile.keys.insert(from, crate::keys::Action::Send(Default::default(), to));
        profile
    }

    /// A temporary folder for a test, removed when the guard drops.
    struct TempDir(std::path::PathBuf);
    impl TempDir {
        fn new(tag: &str) -> Self {
            let dir = env::temp_dir().join(format!("hotcaps-{tag}-{}", std::process::id()));
            fs::remove_dir_all(&dir).ok();
            fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    #[test]
    fn a_new_store_has_a_working_profile() {
        let dir = env::temp_dir().join(format!("hotcaps-test-{}", std::process::id()));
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

    #[test]
    fn clean_name_is_stable() {
        for bad in ["a . .", "a .", "...", "x...", "a . b ."] {
            let once = clean_name(bad);
            assert_eq!(clean_name(&once), once, "{bad} -> {once}");
        }
    }

    #[test]
    fn renaming_onto_another_profile_is_refused() {
        let dir = TempDir::new("rename-collision");
        let store = Store::at(dir.path().to_path_buf()).unwrap();
        // Different contents, so an overwrite would be noticed.
        store.save("My 60%", &Profile::starter()).unwrap();
        store.save("Work", &profile_with_key(key("A"), key("B"))).unwrap();
        assert_eq!(store.rename("My 60%", "Work").err().unwrap().kind(), io::ErrorKind::AlreadyExists);
        // Both files keep their own contents.
        assert_eq!(store.load("My 60%"), Ok(Profile::starter()));
        assert_eq!(store.load("Work"), Ok(profile_with_key(key("A"), key("B"))));
        // Case-insensitive collision too, and the error kind.
        assert_eq!(store.rename("My 60%", "work").err().unwrap().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(store.names(), ["My 60%", "Work"]);
        assert_eq!(store.load("My 60%"), Ok(Profile::starter()));
        assert_eq!(store.load("Work"), Ok(profile_with_key(key("A"), key("B"))));
    }

    #[test]
    fn renaming_ignores_case_for_accented_letters() {
        let dir = TempDir::new("rename-accent");
        let store = Store::at(dir.path().to_path_buf()).unwrap();
        // Windows ignores case for accented letters, so "AÇÃO" must not overwrite "Ação".
        store.save("Ação", &profile_with_key(key("A"), key("B"))).unwrap();
        assert_eq!(store.rename("My 60%", "AÇÃO").err().unwrap().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(store.load("Ação"), Ok(profile_with_key(key("A"), key("B"))));
        // The other direction: refusing to overwrite an accented name with plain case.
        store.rename("Ação", "ação").unwrap();
        assert_eq!(store.names(), ["ação", "My 60%"]);
    }

    #[test]
    fn renaming_only_the_case_of_a_name_works() {
        let dir = TempDir::new("rename-case");
        let store = Store::at(dir.path().to_path_buf()).unwrap();
        store.save("Work", &profile_with_key(key("A"), key("B"))).unwrap();
        store.rename("Work", "work").unwrap();
        assert_eq!(store.names(), ["My 60%", "work"]);
        assert_eq!(store.load("work"), Ok(profile_with_key(key("A"), key("B"))));
    }

    #[test]
    fn renaming_the_active_profile_keeps_it_active() {
        let dir = TempDir::new("rename-active");
        let store = Store::at(dir.path().to_path_buf()).unwrap();
        store.save("Work", &Profile::starter()).unwrap();
        store.save_settings(&Settings { profile: "Work".into(), on: false, mouse: Default::default() }).unwrap();
        store.rename("Work", "Office").unwrap();
        assert_eq!(store.settings(), Settings { profile: "Office".into(), on: false, mouse: Default::default() });
    }

    #[test]
    fn unclean_names_are_refused() {
        let dir = TempDir::new("rename-unclean");
        let store = Store::at(dir.path().to_path_buf()).unwrap();
        for bad in ["..\\evil", "nul", "a.", "CON"] {
            assert_eq!(
                store.save(bad, &Profile::starter()).err().unwrap().kind(),
                io::ErrorKind::InvalidInput,
                "{bad}"
            );
            assert_eq!(store.rename("My 60%", bad).err().unwrap().kind(), io::ErrorKind::InvalidInput, "{bad}");
        }
        // Nothing was written.
        assert_eq!(store.names(), ["My 60%"]);
    }

    #[test]
    fn random_names_survive_clean_name() {
        let mut rng = Rng::new(0xDEAD_BEEF);
        for _ in 0..500 {
            let mut text = String::new();
            for _ in 0..rng.below(20) {
                text.push(*rng.pick(&['a', ' ', '.', '\u{4E2D}', '/', ':', '_', 'A']));
            }
            let clean = clean_name(&text);
            assert_eq!(clean_name(&clean), clean, "{text:?}");
            assert!(!clean.is_empty());
            assert!(!clean.chars().any(|c| r#"\/:*?"<>|"#.contains(c)));
            assert!(!clean.trim_end_matches('.').is_empty());
        }
    }

    #[test]
    fn a_free_name_can_always_be_saved() {
        let dir = std::env::temp_dir().join(format!("hotcaps-free-name-{}", std::process::id()));
        let store = Store::at(dir.clone()).unwrap();
        for wanted in ["é".repeat(60), format!("{} b", "a".repeat(37)), "...".into()] {
            for _ in 0..12 {
                let name = store.free_name(&wanted);
                assert!(!store.names().contains(&name));
                store.save(&name, &Profile::starter()).unwrap();
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
