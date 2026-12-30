//! The editor's state: which profile, which layer, what a key does, and how a change gets saved.
//!
//! Nothing here draws. The window asks the model what is shown and asks it to change things, and
//! the model keeps the profile file on disk in step, then tells the engine to reload.

// Until the window uses all of it.
#![allow(dead_code)]

use layerkey_core::keyboard::Keyboard;
use layerkey_core::keys::{Action, Key};
use layerkey_core::profile::{FunctionKey, Profile};
use layerkey_core::store::{Settings, Store};

/// How many changes undo can walk back over.
const MAX_STEPS: usize = 100;

const SETTINGS_ERROR: &str = "Your change isn't saved: the settings could not be written.";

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

    /// Turns the whole app on or off. The engine reads it from the settings file, so if that can't be
    /// written, the switch stays where it was. An error about the profile stays: this doesn't solve it.
    pub fn set_on(&mut self, on: bool) {
        if self.settings.on == on {
            return;
        }
        self.settings.on = on;
        if self.store.save_settings(&self.settings).is_ok() {
            if self.error.as_deref() == Some(SETTINGS_ERROR) {
                self.error = None;
            }
            (self.notify)();
        } else {
            self.settings.on = !on;
            self.error = Some(SETTINGS_ERROR.into());
        }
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
        let (profile, why) =
            self.store.load(&name).map(|profile| (profile, None)).unwrap_or_else(|why| (Profile::starter(), Some(why)));
        self.profile = profile;
        self.settings.profile = name;
        self.broken = why.is_some();
        self.error = why.map(|why| format!("This profile can't be read: {why}"));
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
    use layerkey_core::keyboard::{Shape, Size};
    use layerkey_core::keys::{Mods, key};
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
        let dir = std::env::temp_dir().join(format!("layerkey-model-{}-{n}", std::process::id()));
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
        store.save_settings(&Settings { profile: "Test".into(), on: true }).unwrap();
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
        store.save_settings(&Settings { profile: "Test".into(), on: true }).unwrap();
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
}
