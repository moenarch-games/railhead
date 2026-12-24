//! What is kept between visits: the options, declared and checked with settings-core, and the game
//! as its commands. In the browser both live in the page's storage, natively in
//! `$RAILHEAD_HOME`, else `$XDG_CONFIG_HOME/railhead`, else `~/.config/railhead`.
use railhead_sim::replay::Record;
use settings_core::{
    ApplyMode, PreservedEntries, SettingDefinition, SettingId, SettingKind, SettingScope,
    SettingValue, SettingsRegistry, SettingsState, export_scope_json, import_scope_json,
};

const GAME: &str = "game.json";
const OPTIONS: &str = "options.json";

const VOLUME: &str = "audio.volume";
const SHADOWS: &str = "graphics.shadows";
const HINTS: &str = "hud.hints";

#[cfg(not(target_arch = "wasm32"))]
mod place {
    use std::path::PathBuf;

    fn home() -> Option<PathBuf> {
        let from = |name: &str| std::env::var_os(name).map(PathBuf::from);
        from("RAILHEAD_HOME")
            .or_else(|| Some(from("XDG_CONFIG_HOME")?.join("railhead")))
            .or_else(|| Some(from("HOME")?.join(".config/railhead")))
    }

    pub fn read(name: &str) -> Option<String> {
        std::fs::read_to_string(home()?.join(name)).ok()
    }

    pub fn write(name: &str, text: &str) -> Result<(), String> {
        let home = home().ok_or("there is no home directory")?;
        std::fs::create_dir_all(&home).map_err(|error| error.to_string())?;
        let fresh = home.join(format!("{name}.new"));
        std::fs::write(&fresh, text).map_err(|error| error.to_string())?;
        std::fs::rename(fresh, home.join(name)).map_err(|error| error.to_string())
    }
}

#[cfg(target_arch = "wasm32")]
mod place {
    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    pub fn read(name: &str) -> Option<String> {
        storage()?.get_item(&format!("railhead/{name}")).ok()?
    }

    pub fn write(name: &str, text: &str) -> Result<(), String> {
        let storage = storage().ok_or("the browser keeps nothing for this page")?;
        storage
            .set_item(&format!("railhead/{name}"), text)
            .map_err(|_| "the page's storage is full".into())
    }
}

/// The saved game, if there is one that can be read.
#[must_use]
pub fn saved_game() -> Option<Record> {
    serde_json::from_str(&place::read(GAME)?).ok()
}

/// Saves the game.
///
/// # Errors
///
/// Why it could not be written.
pub fn save_game(record: &Record) -> Result<(), String> {
    let text = serde_json::to_string(record).map_err(|error| error.to_string())?;
    place::write(GAME, &text)
}

pub struct Options {
    registry: SettingsRegistry,
    state: SettingsState,
    preserved: PreservedEntries,
}

fn id(key: &str) -> SettingId {
    SettingId::new(key).expect("a valid setting id")
}

impl Options {
    #[must_use]
    pub fn load() -> Self {
        Self::from_json(place::read(OPTIONS).as_deref())
    }

    fn from_json(saved: Option<&str>) -> Self {
        let mut registry = SettingsRegistry::new();
        let definitions = [
            (
                VOLUME,
                SettingKind::Number { min: 0.0, max: 1.0 },
                SettingValue::Number(0.6),
            ),
            (SHADOWS, SettingKind::Bool, SettingValue::Bool(true)),
            (HINTS, SettingKind::Bool, SettingValue::Bool(true)),
        ];
        for (key, kind, default) in definitions {
            registry
                .register(SettingDefinition {
                    id: id(key),
                    kind,
                    default,
                    scope: SettingScope::User,
                    apply_mode: ApplyMode::Immediate,
                    availability: None,
                })
                .expect("the options are well formed");
        }
        let mut state = SettingsState::new();
        let mut preserved = PreservedEntries::new(SettingScope::User).expect("options are kept");
        if let Some(text) = saved {
            match import_scope_json(&registry, SettingScope::User, text) {
                Ok(report) => {
                    if let Err(error) = state.merge_from(&registry, &report.state) {
                        crate::log(&format!("the options could not be read: {error}"));
                    }
                    preserved = report.preserved_entries;
                }
                Err(error) => crate::log(&format!("the options could not be read: {error}")),
            }
        }
        Self {
            registry,
            state,
            preserved,
        }
    }

    fn value(&self, key: &str) -> &SettingValue {
        self.state
            .effective_value(&self.registry, &id(key))
            .expect("a declared option")
    }

    fn is_on(&self, key: &str) -> bool {
        matches!(self.value(key), SettingValue::Bool(true))
    }

    fn set(&mut self, key: &str, value: SettingValue) {
        if let Err(error) = self.state.set(&self.registry, &id(key), value) {
            crate::log(&format!("{key}: {error}"));
            return;
        }
        let user = SettingScope::User;
        let saved = export_scope_json(&self.registry, &self.state, user, &self.preserved)
            .map_err(|error| error.to_string())
            .and_then(|text| place::write(OPTIONS, &text));
        if let Err(error) = saved {
            crate::log(&format!("the options could not be saved: {error}"));
        }
    }

    #[must_use]
    pub fn volume(&self) -> f32 {
        match self.value(VOLUME) {
            SettingValue::Number(volume) => *volume as f32,
            _ => 0.0,
        }
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.set(VOLUME, SettingValue::Number(f64::from(volume)));
    }

    #[must_use]
    pub fn shadows(&self) -> bool {
        self.is_on(SHADOWS)
    }

    pub fn set_shadows(&mut self, on: bool) {
        self.set(SHADOWS, SettingValue::Bool(on));
    }

    /// Whether the first steps are still explained.
    #[must_use]
    pub fn hints(&self) -> bool {
        self.is_on(HINTS)
    }

    pub fn set_hints(&mut self, on: bool) {
        self.set(HINTS, SettingValue::Bool(on));
    }
}
