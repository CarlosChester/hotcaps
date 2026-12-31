//! The editor's state: which profile, which layer, what a key does, and how a change gets saved.
//!
//! Nothing here draws. The window asks the model what is shown and asks it to change things, and
//! the model keeps the profile file on disk in step, then tells the engine to reload.

use hotcaps_core::keyboard::{Keyboard, Shape, Size};
use hotcaps_core::keys::{Action, Key};
use hotcaps_core::mouse::MouseSettings;
use hotcaps_core::profile::{FunctionKey, Profile};
use hotcaps_core::store::{Settings, Store, clean_name};
use std::io::ErrorKind;

/// How many changes undo can walk back over.
const MAX_STEPS: usize = 100;

const SETTINGS_ERROR: &str = "Your change isn't saved: the settings could not be written.";
const EXPORT_ERROR: &str = "The file can't be saved";

/// The layer a key's action is read from. The normal keys, or the keys of one function key.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layer {
    Normal,
    Function(usize),
}

pub struct Model {
    store: Store,
    settings: Settings,
    profile: Profile,
    layer: Layer,
    selected: Option<Key>,
    error: Option<String>,
    /// Profiles as they were before each change, newest last.
    undo: Vec<Profile>,
    redo: Vec<Profile>,
    /// The profile on disk can't be read, so nothing here may be written over it.
    broken: bool,
    notify: fn(),
}

impl Model {
    /// Loads the settings and the active profile. Writes nothing and says nothing to the engine.
    pub fn open(store: Store, notify: fn()) -> Model {
        let settings = store.settings();
        let mut model = Model {
            store,
            profile: Profile::starter(),
            layer: Layer::Normal,
            selected: None,
            error: None,
            undo: Vec::new(),
            redo: Vec::new(),
            broken: false,
            notify,
            settings,
        };
        let name = model.settings.profile.clone();
        model.load(&name);
        model
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    /// The profiles that exist, in the order the window lists them.
    pub fn names(&self) -> Vec<String> {
        self.store.names()
    }

    /// The profile that is shown can't be read, so nothing that writes it may happen.
    pub fn broken(&self) -> bool {
        self.broken
    }

    /// Saves a profile that is given already, under a free name, and opens it. New profiles, copies
    /// of the one that is shown and imports all come through here, and none of them ever replaces a
    /// profile that is already there.
    fn save_as(&mut self, wanted: &str, profile: &Profile) -> bool {
        let name = self.store.free_name(wanted);
        match self.store.save(&name, profile) {
            Ok(()) => {
                self.open_profile(&name);
                true
            }
            Err(e) => {
                // Nothing is open yet, so the engine reads nothing new and the profile stays.
                self.error = Some(format!("The profile can't be saved: {e}"));
                false
            }
        }
    }

    /// Makes an empty profile with the keyboard that is shown, under a free name, and opens it.
    pub fn create(&mut self, wanted: &str) -> bool {
        let profile = Profile::empty(self.profile.keyboard);
        self.save_as(wanted, &profile)
    }

    /// Saves a copy of the profile that is shown under a free name, and opens it.
    pub fn duplicate(&mut self) -> bool {
        if self.broken {
            return false;
        }
        let name = self.settings.profile.clone();
        let profile = self.profile.clone();
        self.save_as(&name, &profile)
    }

    /// Saves an imported profile under a free name, and opens it. A profile that is there stays.
    pub fn add(&mut self, wanted: &str, profile: &Profile) -> bool {
        self.save_as(wanted, profile)
    }

    /// Gives the profile that is shown another name. Undo, the layer and the selection stay.
    pub fn rename(&mut self, wanted: &str) -> Result<(), String> {
        if wanted.trim().is_empty() {
            return Err("Type a name.".into());
        }
        let from = self.settings.profile.clone();
        let to = clean_name(wanted);
        if to == from {
            return Ok(());
        }
        if let Err(e) = self.store.rename(&from, &to) {
            if e.kind() == ErrorKind::AlreadyExists {
                return Err(format!("There already is a profile called \"{to}\"."));
            }
            // The file may have moved before the settings failed to save. Follow it, so that a
            // later change doesn't bring the old name back.
            if !self.store.names().contains(&from) {
                self.settings.profile = to;
            }
            return Err(format!("The profile can't be renamed: {e}"));
        }
        self.settings.profile = to;
        // The store only follows a name the settings file has. That file can be missing or old.
        let saved = self.store.save_settings(&self.settings);
        (self.notify)();
        saved.map_err(|e| format!("The settings can't be saved: {e}"))
    }

    /// Deletes the profile that is shown, broken or not, and opens the one that took its place.
    /// With no profile left, the first one comes back.
    pub fn delete(&mut self) -> Result<(), String> {
        let name = &self.settings.profile;
        let place = self.store.names().iter().position(|n| n == name).unwrap_or(0);
        self.store.delete(name).map_err(|e| format!("The profile can't be deleted: {e}"))?;
        let mut names = self.store.names();
        if names.is_empty() {
            let starter = "My 60%";
            let saved = self.store.save(starter, &Profile::starter());
            self.open_profile(starter);
            if let Err(e) = saved {
                self.error = Some(format!("The profile can't be saved: {e}"));
            }
        } else {
            // The one after it has moved into its place. After the last one, that's the new last.
            let next = names.swap_remove(place.min(names.len() - 1));
            self.open_profile(&next);
        }
        Ok(())
    }

    /// Writes the profile that is shown to a file, so it can be shared or imported again.
    pub fn export(&self, path: &std::path::Path) -> Result<(), String> {
        if self.broken {
            return Err("This profile can't be read, so it can't be exported.".into());
        }
        std::fs::write(path, self.profile.to_json()).map_err(|e| format!("{EXPORT_ERROR}: {e}"))
    }

    /// Exports, and if that fails says why, where the other errors are shown.
    pub fn export_and_report(&mut self, path: &std::path::Path) {
        match self.export(path) {
            Err(e) => self.error = Some(e),
            // The message of an export that failed before has nothing left to say.
            Ok(()) => {
                if self.error.as_ref().is_some_and(|error| error.starts_with(EXPORT_ERROR)) {
                    self.error = None;
                }
            }
        }
    }

    pub fn layer(&self) -> Layer {
        self.layer
    }

    pub fn selected(&self) -> Option<Key> {
        self.selected
    }

    /// Why the last save failed, or why the profile can't be read.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// What `key` does on the layer that is shown, if it is changed there.
    pub fn action(&self, key: Key) -> Option<Action> {
        match self.layer {
            Layer::Normal => self.profile.keys.get(&key).copied(),
            Layer::Function(index) => self.profile.function_keys.get(index)?.keys.get(&key).copied(),
        }
    }

    /// Shows another layer, and drops the selection, which belongs to the layer that is left.
    pub fn show(&mut self, layer: Layer) {
        if let Layer::Function(index) = layer
            && index >= self.profile.function_keys.len()
        {
            return;
        }
        self.layer = layer;
        self.selected = None;
    }

    pub fn select(&mut self, key: Option<Key>) {
        self.selected = key;
    }

    /// Changes what `key` does on the layer that is shown. `None` gives it its normal job back.
    pub fn set(&mut self, key: Key, action: Option<Action>) {
        let layer = self.layer;
        self.apply(&|profile| {
            let keys = match layer {
                Layer::Normal => &mut profile.keys,
                Layer::Function(index) => match profile.function_keys.get_mut(index) {
                    Some(function_key) => &mut function_key.keys,
                    None => return,
                },
            };
            match action {
                Some(action) => keys.insert(key, action),
                None => keys.remove(&key),
            };
        });
    }

    /// Adds `key` as a function key and shows its layer. Returns false, and changes nothing, if it
    /// already is one.
    pub fn add_function_key(&mut self, key: Key) -> bool {
        if self.broken || self.profile.function_keys.iter().any(|f| f.hold == key) {
            return false;
        }
        self.apply(&|profile| {
            profile.function_keys.push(FunctionKey::new(key));
        });
        // The layer of the key just added.
        self.show(Layer::Function(self.profile.function_keys.len() - 1));
        true
    }

    /// Forgets the function key at `index` and shows the normal keys.
    pub fn remove_function_key(&mut self, index: usize) {
        if self.broken || index >= self.profile.function_keys.len() {
            return;
        }
        self.apply(&|profile| {
            profile.function_keys.remove(index);
        });
        self.show(Layer::Normal);
    }

    /// What a quick press on the function key at `index` does, if anything.
    pub fn set_tap(&mut self, index: usize, action: Option<Action>) {
        self.apply(&|profile| {
            if let Some(function_key) = profile.function_keys.get_mut(index) {
                function_key.tap = action;
            }
        })
    }

    /// What "Add mouse keys" would put on the layer of the function key at `index`: nothing if
    /// it has a mouse key already, and never on a key that is changed there or is a function key.
    pub fn new_mouse_keys(&self, index: usize) -> Vec<(Key, Action)> {
        let function_keys = &self.profile.function_keys;
        let Some(layer) = function_keys.get(index) else { return Vec::new() };
        if layer.keys.values().any(|action| matches!(action, Action::Mouse(_))) {
            return Vec::new();
        }
        Profile::mouse_keys()
            .filter(|(key, _)| !layer.keys.contains_key(key) && !function_keys.iter().any(|f| f.hold == *key))
            .collect()
    }

    /// Adds them all as one change.
    pub fn add_mouse_keys(&mut self, index: usize) {
        let added = self.new_mouse_keys(index);
        self.apply(&|profile| {
            if let Some(function_key) = profile.function_keys.get_mut(index) {
                function_key.keys.extend(added.iter().copied());
            }
        });
    }

    /// Which keyboard the profile draws, so keys that don't exist are hidden.
    pub fn set_keyboard(&mut self, keyboard: Keyboard) {
        self.apply(&|profile| {
            profile.keyboard = keyboard;
        })
    }

    pub fn undo(&mut self) {
        if self.broken {
            return;
        }
        let Some(previous) = self.undo.pop() else {
            return;
        };
        let current = std::mem::replace(&mut self.profile, previous);
        self.push_redo(current);
        self.fix_layer();
        self.save();
    }

    pub fn redo(&mut self) {
        if self.broken {
            return;
        }
        let Some(next) = self.redo.pop() else {
            return;
        };
        let current = std::mem::replace(&mut self.profile, next);
        self.push_undo(current);
        self.fix_layer();
        self.save();
    }

    /// Turns the whole app on or off.
    pub fn set_on(&mut self, on: bool) {
        self.change_settings(|settings| settings.on = on);
    }

    /// How fast the mouse keys are, for all profiles.
    pub fn set_mouse(&mut self, mouse: MouseSettings) {
        self.change_settings(|settings| settings.mouse = mouse);
    }

    /// The engine reads these from the settings file, so if that can't be written, they stay as they
    /// were. An error about the profile stays: this doesn't solve it.
    fn change_settings(&mut self, edit: impl FnOnce(&mut Settings)) {
        let before = self.settings.clone();
        edit(&mut self.settings);
        if self.settings == before {
            return;
        }
        if self.store.save_settings(&self.settings).is_ok() {
            if self.error.as_deref() == Some(SETTINGS_ERROR) {
                self.error = None;
            }
            (self.notify)();
        } else {
            self.settings = before;
            self.error = Some(SETTINGS_ERROR.into());
        }
    }

    /// Follows what was changed in the tray menu. Returns whether another profile is shown now.
    pub fn refresh(&mut self) -> bool {
        let saved = self.store.settings();
        self.settings.on = saved.on;
        if saved.profile == self.settings.profile {
            return false;
        }
        self.load(&saved.profile);
        true
    }

    /// Makes another profile active, and forgets the changes and the error of the last one.
    pub fn open_profile(&mut self, name: &str) {
        self.load(name);
        match self.store.save_settings(&self.settings) {
            Ok(()) => {
                (self.notify)();
            }
            Err(_) if self.broken => {}
            Err(e) => {
                self.error = Some(format!("Your change isn't saved: {e}"));
            }
        }
    }

    /// Reads the profile `name` and makes it the shown one, fresh: no undo, no selection.
    fn load(&mut self, name: &str) {
        let name = name.to_owned();
        let (profile, why) = self.store.load(&name).map(|profile| (profile, None)).unwrap_or_else(|why| {
            // Nothing is known about the file, so an empty profile is shown, not the starter's keys.
            (Profile::empty(Keyboard { size: Size::P60, shape: Shape::Ansi }), Some(why))
        });
        self.profile = profile;
        self.settings.profile = name;
        self.broken = why.is_some();
        self.error = why.map(|_| {
            "This profile can't be read. Its file is damaged, or it was made by a newer version of HotCaps.".to_owned()
        });
        // The starter profile holds function keys, so its first one's layer is shown.
        self.layer = match self.profile.function_keys.is_empty() {
            true => Layer::Normal,
            false => Layer::Function(0),
        };
        self.selected = None;
        self.undo.clear();
        self.redo.clear();
    }

    /// The one way a change happens: compare, remember for undo, save, then tell the engine.
    fn apply(&mut self, edit: &dyn Fn(&mut Profile)) {
        if self.broken {
            return;
        }
        let before = self.profile.clone();
        let mut next = before.clone();
        edit(&mut next);
        if next == before {
            return;
        }
        self.push_undo(before);
        self.redo.clear();
        self.profile = next;
        self.fix_layer();
        self.save();
    }

    fn push_undo(&mut self, profile: Profile) {
        if self.undo.len() == MAX_STEPS {
            self.undo.remove(0);
        }
        self.undo.push(profile);
    }

    fn push_redo(&mut self, profile: Profile) {
        if self.redo.len() == MAX_STEPS {
            self.redo.remove(0);
        }
        self.redo.push(profile);
    }

    /// A layer whose function key is gone can't be shown any more.
    fn fix_layer(&mut self) {
        if let Layer::Function(index) = self.layer
            && index >= self.profile.function_keys.len()
        {
            self.layer = Layer::Normal;
            self.selected = None;
        }
    }

    /// Saves the profile that is in memory. A failed save keeps it in memory, and says so.
    fn save(&mut self) {
        match self.store.save(&self.settings.profile, &self.profile) {
            Ok(()) => {
                self.error = None;
                (self.notify)();
            }
            Err(e) => {
                self.error = Some(format!("Your change isn't saved: {e}"));
            }
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use hotcaps_core::keys::{Mods, key};
    use hotcaps_core::mouse::{Mouse, Speed, Step};
    use std::{cell::Cell, fs};

    // How many times a model was told to reload.
    thread_local! {
        static NOTICES: Cell<usize> = const { Cell::new(0) };
    }
    fn notify() {
        NOTICES.with(|count| count.set(count.get() + 1));
    }
    fn notices() -> usize {
        NOTICES.with(|count| count.get())
    }

    /// A temporary folder of its own, removed when the guard drops.
    pub struct TempDir(std::path::PathBuf);
    impl TempDir {
        pub fn path(&self) -> &std::path::Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    pub fn temp() -> TempDir {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("hotcaps-model-{}-{n}", std::process::id()));
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    pub fn store(temp: &TempDir) -> Store {
        Store::at(temp.path().to_path_buf()).unwrap()
    }

    fn send(to: &str) -> Action {
        Action::Send(Mods::NONE, key(to))
    }

    /// A store in a temporary folder holding the empty profile "Test", which is active. The
    /// model opens it, and the notice counter starts at zero.
    fn fixture() -> (TempDir, Model) {
        let temp = temp();
        let store = store(&temp);
        store.save("Test", &Profile::empty(Keyboard { size: Size::P60, shape: Shape::Ansi })).unwrap();
        store.save_settings(&Settings { profile: "Test".into(), on: true, mouse: Default::default() }).unwrap();
        // A new folder gets a first profile of its own.
        store.delete("My 60%").unwrap();
        NOTICES.with(|count| count.set(0));
        let model = Model::open(store, notify);
        assert_eq!(notices(), 0, "opening writes nothing and notifies nobody");
        (temp, model)
    }

    fn open(temp: &TempDir) -> Model {
        Model::open(store(temp), notify)
    }

    #[test]
    fn opening_changes_nothing() {
        let (_temp, model) = fixture();
        assert_eq!(notices(), 0);
        assert_eq!(model.layer(), Layer::Normal);
        assert_eq!(model.error(), None);
        assert!(!model.can_undo());
        assert!(!model.can_redo());
    }

    #[test]
    fn a_change_is_saved() {
        let (temp, mut model) = fixture();
        assert_eq!(model.action(key("A")), None);
        model.set(key("A"), Some(send("B")));
        assert_eq!(model.action(key("A")), Some(send("B")));
        assert_eq!(notices(), 1);
        assert_eq!(model.error(), None);

        let other = open(&temp);
        assert_eq!(other.action(key("A")), Some(send("B")));
    }

    #[test]
    fn changing_nothing_does_nothing() {
        let (_temp, mut model) = fixture();
        model.set(key("A"), Some(send("B")));
        assert_eq!(notices(), 1);
        let before = model.profile().clone();
        model.set(key("A"), Some(send("B")));
        model.set(key("Q"), None);
        model.set_on(true);
        model.set_tap(0, None);
        assert_eq!(model.profile(), &before);
        assert_eq!(notices(), 1, "a no-op notifies nobody");
        model.undo();
        assert!(!model.can_undo(), "the undo list is empty");
    }

    #[test]
    fn undo_and_redo() {
        let keyboard = Keyboard { size: Size::Full, shape: Shape::Iso };
        for round in 0..3 {
            let (temp, mut model) = fixture();
            let before = model.profile().clone();
            match round {
                0 => model.set(key("A"), Some(send("B"))),
                1 => {
                    model.add_function_key(key("CapsLock"));
                }
                _ => model.set_keyboard(keyboard),
            }
            let after = model.profile().clone();
            model.undo();
            assert_eq!(model.profile(), &before, "undo of round {round}");
            model.redo();
            assert_eq!(model.profile(), &after, "redo of round {round}");

            let saved = open(&temp);
            assert_eq!(saved.profile(), &after, "round {round} on disk");
        }
    }

    #[test]
    fn removing_a_function_key_can_be_undone() {
        let (_temp, mut model) = fixture();
        model.add_function_key(key("CapsLock"));
        assert_eq!(model.layer(), Layer::Function(0), "the new function key's layer is shown");
        model.set(key("W"), Some(send("Up")));
        let with_change = model.profile().clone();
        assert_eq!(model.action(key("W")), Some(send("Up")));
        model.remove_function_key(0);
        assert!(model.profile().function_keys.is_empty());
        model.undo();
        assert_eq!(model.profile(), &with_change, "the function key is back with its change");
        assert_eq!(model.layer(), Layer::Normal, "the removed layer was shown");
        assert_eq!(
            model.profile().function_keys[0].keys.get(&key("W")),
            Some(&send("Up")),
            "the change is back on the key"
        );
    }

    #[test]
    fn undo_keeps_100_steps() {
        let (_temp, mut model) = fixture();
        let keys: Vec<Key> = Key::all().take(101).collect();
        for key in &keys {
            model.set(*key, Some(send("F13")));
        }
        assert_eq!(model.profile().keys.len(), 101);
        for _ in 0..100 {
            model.undo();
        }
        assert_eq!(model.profile().keys.len(), 1, "one change is left");
        assert!(!model.can_undo());
    }

    #[test]
    fn undoing_the_shown_function_key_shows_the_normal_keys() {
        let (_temp, mut model) = fixture();
        model.add_function_key(key("CapsLock"));
        model.select(Some(key("W")));
        model.undo();
        assert_eq!(model.layer(), Layer::Normal, "the shown function key is gone");
        assert_eq!(model.selected(), None);
    }

    #[test]
    fn a_function_key_is_added_once() {
        let (_temp, mut model) = fixture();
        assert!(model.add_function_key(key("CapsLock")));
        let before = model.profile().clone();
        assert!(!model.add_function_key(key("CapsLock")));
        assert_eq!(model.profile(), &before, "the second add changes nothing");
    }

    #[test]
    fn a_broken_profile_is_never_overwritten() {
        let temp = temp();
        let store = store(&temp);
        store.save("Test", &Profile::empty(Keyboard { size: Size::P60, shape: Shape::Ansi })).unwrap();
        store.save_settings(&Settings { profile: "Test".into(), on: true, mouse: Default::default() }).unwrap();
        let bytes = b"not a profile";
        fs::write(temp.path().join("profiles").join("Test.json"), bytes).unwrap();
        NOTICES.with(|count| count.set(0));
        let mut model = Model::open(store, notify);
        assert!(model.error().unwrap().starts_with("This profile can't be read"));
        assert_eq!(notices(), 0, "opening notifies nobody");

        model.set(key("A"), Some(send("B")));
        model.add_function_key(key("CapsLock"));
        model.remove_function_key(0);
        model.set_tap(0, None);
        model.set_keyboard(Keyboard { size: Size::Full, shape: Shape::Iso });
        model.undo();
        model.redo();
        assert_eq!(fs::read(temp.path().join("profiles").join("Test.json")).unwrap(), bytes);
        assert_eq!(notices(), 0, "a broken profile is never written over");

        model.set_on(false);
        assert!(model.error().unwrap().starts_with("This profile can't be read"), "the switch doesn't hide the error");
    }

    #[test]
    fn a_failed_save_keeps_the_change() {
        let (temp, mut model) = fixture();
        // The profiles folder becomes a file, so nothing can be written there.
        fs::remove_dir_all(temp.path().join("profiles")).unwrap();
        fs::write(temp.path().join("profiles"), b"").unwrap();
        model.set(key("A"), Some(send("B")));
        assert!(model.error().unwrap().starts_with("Your change isn't saved"));
        assert_eq!(model.action(key("A")), Some(send("B")), "the change stays in memory");

        fs::remove_file(temp.path().join("profiles")).unwrap();
        fs::create_dir_all(temp.path().join("profiles")).unwrap();
        model.set(key("Q"), Some(send("W")));
        assert_eq!(model.error(), None);

        let other = open(&temp);
        assert_eq!(other.action(key("A")), Some(send("B")));
        assert_eq!(other.action(key("Q")), Some(send("W")));
    }

    #[test]
    fn mouse_settings_are_saved_and_not_undone() {
        let (temp, mut model) = fixture();
        model.set(key("A"), Some(send("B")));
        let fast = MouseSettings { speed: Speed::Fast, step: Step::Large };
        model.set_mouse(fast);
        model.set_mouse(fast);
        assert_eq!(notices(), 2, "the key and one change of the settings");
        assert_eq!(store(&temp).settings().mouse, fast);

        model.undo();
        assert!(!model.can_undo(), "only the key was a step");
        model.redo();
        assert_eq!(model.settings().mouse, fast);
        assert_eq!(store(&temp).settings().mouse, fast);
    }

    #[test]
    fn mouse_settings_that_cant_be_saved_stay() {
        let (temp, mut model) = fixture();
        // A folder where the settings are written first, so they can't be saved.
        fs::create_dir(temp.path().join("settings.tmp")).unwrap();
        model.set_mouse(MouseSettings { speed: Speed::Slow, step: Step::Small });
        assert_eq!(model.settings().mouse, MouseSettings::default());
        assert_eq!(model.error(), Some(SETTINGS_ERROR));
        assert_eq!(notices(), 0);

        fs::remove_dir(temp.path().join("settings.tmp")).unwrap();
        model.set_mouse(MouseSettings { speed: Speed::Slow, step: Step::Small });
        assert_eq!(model.error(), None);
        assert_eq!(notices(), 1);
    }

    #[test]
    fn added_mouse_keys_leave_other_keys_alone() {
        let (_temp, mut model) = fixture();
        model.add_function_key(key("CapsLock"));
        model.add_function_key(key("N"));
        model.show(Layer::Function(0));
        model.set(key("I"), Some(send("F13")));
        let before = model.profile().clone();

        model.add_mouse_keys(0);
        assert_eq!(model.action(key("I")), Some(send("F13")), "it was changed already");
        assert_eq!(model.action(key("N")), None, "it is a function key");
        assert_eq!(model.action(key("J")), Some(Action::Mouse(Mouse::Left)));
        assert_eq!(model.profile().function_keys[0].keys.len(), Profile::mouse_keys().count() - 1);
        assert!(model.new_mouse_keys(0).is_empty(), "the layer has mouse keys");

        model.undo();
        assert_eq!(model.profile(), &before, "it was one step");
        assert!(!model.new_mouse_keys(0).is_empty());

        model.set(key("Q"), Some(Action::Mouse(Mouse::Up)));
        assert!(model.new_mouse_keys(0).is_empty(), "one mouse key is enough");
        model.set(key("Q"), None);
        for (taken, _) in Profile::mouse_keys() {
            model.set(taken, Some(send("F13")));
        }
        assert!(model.new_mouse_keys(0).is_empty(), "no key is left");
        assert!(model.new_mouse_keys(9).is_empty());
    }

    #[test]
    fn opening_another_profile_starts_fresh() {
        let (temp, mut model) = fixture();
        store(&temp).save("Work", &Profile::empty(Keyboard { size: Size::P60, shape: Shape::Ansi })).unwrap();
        model.set(key("A"), Some(send("B")));
        model.select(Some(key("A")));
        model.open_profile("Work");
        assert_eq!(model.action(key("A")), None);
        assert!(!model.can_undo());
        assert!(!model.can_redo());
        assert_eq!(model.selected(), None);
        assert_eq!(model.error(), None);
        let settings = store(&temp).settings();
        assert_eq!(settings.profile, "Work");
    }

    #[test]
    fn a_new_profile_is_empty_and_keeps_the_keyboard() {
        let (temp, mut model) = fixture();
        let keyboard = Keyboard { size: Size::Full, shape: Shape::Iso };
        model.set_keyboard(keyboard);
        model.set(key("A"), Some(send("B")));
        let old = model.profile().clone();
        assert!(model.create("Games"));

        assert_eq!(notices(), 3, "two changes and the new profile");
        assert_eq!(model.error(), None);
        assert_eq!(model.names(), ["Games", "Test"]);
        assert_eq!(model.profile(), &Profile::empty(keyboard));
        assert!(!model.can_undo());
        assert!(!model.can_redo());
        assert_eq!(store(&temp).settings().profile, "Games");
        assert_eq!(store(&temp).load("Test"), Ok(old), "the old profile on disk is unchanged");

        assert!(model.create("Games"), "the same name again");
        assert_eq!(model.names(), ["Games", "Games 2", "Test"]);
        assert_eq!(model.settings().profile, "Games 2");
    }

    #[test]
    fn a_copy_changes_alone() {
        let (temp, mut model) = fixture();
        model.set(key("A"), Some(send("B")));
        let original = model.profile().clone();
        assert!(model.duplicate());
        assert_eq!(model.settings().profile, "Test 2");
        assert_eq!(model.profile(), &original);
        model.set(key("Q"), Some(send("W")));

        assert_eq!(store(&temp).load("Test"), Ok(original), "the first one is unchanged");
        assert_eq!(store(&temp).load("Test 2"), Ok(model.profile().clone()), "the copy got the change");
    }

    #[test]
    fn an_imported_profile_never_replaces_one() {
        let (temp, mut model) = fixture();
        let before = model.profile().clone();
        assert!(model.add("Test", &Profile::starter()));
        assert_eq!(model.settings().profile, "Test 2");
        assert_eq!(model.profile(), &Profile::starter());
        assert_eq!(store(&temp).load("Test").unwrap(), before, "the profile that was there is untouched");
    }

    #[test]
    fn a_rename_keeps_everything() {
        let (temp, mut model) = fixture();
        model.add_function_key(key("CapsLock"));
        model.set(key("A"), Some(send("B")));
        model.select(Some(key("A")));
        let before = notices();
        model.rename("Work").unwrap();
        assert_eq!(model.settings().profile, "Work");
        assert_eq!(model.layer(), Layer::Function(0));
        assert_eq!(model.selected(), Some(key("A")));
        assert!(model.can_undo(), "the undo stays");
        assert_eq!(notices() - before, 1, "the rename notifies the engine once");
        assert_eq!(store(&temp).settings().profile, "Work");

        model.undo();
        assert_eq!(model.names(), ["Work"], "the undo saves the new name only");
    }

    #[test]
    fn a_rename_is_followed_without_a_settings_file() {
        let (temp, mut model) = fixture();
        store(&temp).save("Another", &Profile::starter()).unwrap();
        fs::remove_file(temp.path().join("settings.json")).unwrap();
        model.rename("Work").unwrap();
        assert_eq!(store(&temp).settings().profile, "Work", "the engine loads the renamed one");
    }

    #[test]
    fn a_bad_rename_changes_nothing() {
        let (temp, mut model) = fixture();
        store(&temp).save("Work", &Profile::starter()).unwrap();
        assert_eq!(model.rename("   ").unwrap_err(), "Type a name.");
        assert_eq!(model.rename("work").unwrap_err(), "There already is a profile called \"work\".");
        model.rename("Test").unwrap();
        assert_eq!(model.names(), ["Test", "Work"]);
        assert_eq!(model.settings().profile, "Test");
        assert_eq!(store(&temp).load("Work"), Ok(Profile::starter()));
        assert_eq!(notices(), 0);

        // Only the case of its own name changes, which is allowed.
        model.rename("test").unwrap();
        assert_eq!(model.settings().profile, "test");
        assert_eq!(model.names(), ["test", "Work"]);
    }

    #[test]
    fn a_half_done_rename_is_followed() {
        let (temp, mut model) = fixture();
        // A folder where the settings are written first, so they can't be saved.
        fs::create_dir(temp.path().join("settings.tmp")).unwrap();
        assert!(model.rename("Work").unwrap_err().starts_with("The profile can't be renamed: "));
        assert_eq!(notices(), 0);
        model.set(key("A"), Some(send("B")));
        assert_eq!(model.names(), ["Work"], "the old name doesn't come back");
    }

    #[test]
    fn deleting_opens_the_next_one() {
        let (temp, mut model) = fixture();
        let empty = Profile::empty(Keyboard { size: Size::P60, shape: Shape::Ansi });
        store(&temp).save("A", &empty).unwrap();
        store(&temp).save("B", &empty).unwrap();
        model.open_profile("B");
        let before = notices();

        model.delete().unwrap();
        assert_eq!(model.settings().profile, "Test", "the next one");
        assert_eq!(store(&temp).settings().profile, "Test");

        model.delete().unwrap();
        assert_eq!(model.settings().profile, "A", "it was the last one");
        assert_eq!(store(&temp).settings().profile, "A");

        model.delete().unwrap();
        assert_eq!(model.settings().profile, "My 60%", "nothing was left");
        assert_eq!(model.profile(), &Profile::starter());
        assert_eq!(model.names(), ["My 60%"]);
        assert_eq!(store(&temp).settings().profile, "My 60%");
        assert_eq!(notices() - before, 3);
    }

    #[test]
    fn a_broken_profile_can_be_renamed_and_deleted() {
        let (temp, _) = fixture();
        let profiles = temp.path().join("profiles");
        store(&temp).save("Work", &Profile::starter()).unwrap();
        let bytes = b"not a profile";
        fs::write(profiles.join("Test.json"), bytes).unwrap();
        let mut model = open(&temp);
        let message = "This profile can't be read. Its file is damaged, or it was made by a newer version of HotCaps.";
        assert!(model.broken());
        assert_eq!(model.error(), Some(message));
        assert_eq!(model.profile(), &Profile::empty(Keyboard { size: Size::P60, shape: Shape::Ansi }));

        model.rename("Old").unwrap();
        assert!(model.broken(), "the rename doesn't hide that the file can't be read");
        assert_eq!(model.error(), Some(message));
        assert_eq!(fs::read(profiles.join("Old.json")).unwrap(), bytes, "the bytes stay");
        assert_eq!(model.names(), ["Old", "Work"]);

        assert!(!model.duplicate(), "a broken profile is not copied");
        assert_eq!(model.names(), ["Old", "Work"], "nothing was copied");
        let out = temp.path().join("out.json");
        assert_eq!(model.export(&out).unwrap_err(), "This profile can't be read, so it can't be exported.");
        assert!(!out.exists());

        model.delete().unwrap();
        assert_eq!(model.names(), ["Work"]);
        assert!(!model.broken());
        assert_eq!(model.error(), None);
    }

    #[test]
    fn an_export_can_be_imported() {
        let (temp, mut model) = fixture();
        model.set(key("A"), Some(send("B")));
        let path = temp.path().join("shared.json");
        model.export(&path).unwrap();
        let imported = hotcaps_core::store::read_profile(&path).unwrap();
        assert_eq!(imported, *model.profile());
    }

    #[test]
    fn a_failed_save_stays_on_the_profile() {
        let (temp, mut model) = fixture();
        // The profiles folder becomes a file, so nothing can be written there.
        fs::remove_dir_all(temp.path().join("profiles")).unwrap();
        fs::write(temp.path().join("profiles"), b"").unwrap();
        let before = model.profile().clone();
        assert!(!model.create("Games"));
        assert!(model.error().unwrap().starts_with("The profile can't be saved: "));
        assert_eq!(model.settings().profile, "Test", "the profile that is shown stays");
        assert_eq!(model.profile(), &before);
        assert_eq!(notices(), 0);

        fs::remove_file(temp.path().join("profiles")).unwrap();
        fs::create_dir_all(temp.path().join("profiles")).unwrap();
        assert!(model.create("Games"));
        assert_eq!(model.error(), None);
    }
}
