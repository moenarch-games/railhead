//! What the keys do. input-bindings owns the matching of keys to actions; the HUD reads the names
//! of the keys from the same bindings.
use std::collections::BTreeMap;

use input_bindings_core::{
    ActionDefinition, ActionRegistry, Binding, DeviceClass, InputRuntime, InputStroke, KeyMatch,
    KeyStroke, SemanticControlState,
};
use winit::keyboard::KeyCode;

/// Every action's id, title and keys.
const ACTIONS: &[(&str, &str, &[KeyCode])] = &[
    ("north", "Move up", &[KeyCode::KeyW, KeyCode::ArrowUp]),
    ("south", "Move down", &[KeyCode::KeyS, KeyCode::ArrowDown]),
    ("west", "Move left", &[KeyCode::KeyA, KeyCode::ArrowLeft]),
    ("east", "Move right", &[KeyCode::KeyD, KeyCode::ArrowRight]),
    ("turn_left", "Turn left", &[KeyCode::KeyQ]),
    ("turn_right", "Turn right", &[KeyCode::KeyE]),
    ("nearer", "Nearer", &[KeyCode::PageUp]),
    ("farther", "Farther", &[KeyCode::PageDown]),
    ("cancel", "Cancel", &[KeyCode::Escape]),
    ("survey", "Ask the surveyor", &[KeyCode::KeyP]),
    ("track", "Lay track", &[KeyCode::KeyT]),
    ("station", "Build a station", &[KeyCode::KeyB]),
    ("loop", "Build a passing loop", &[KeyCode::KeyL]),
    ("second", "Lay a second track", &[KeyCode::KeyN]),
    ("crossover", "Join two tracks", &[KeyCode::KeyC]),
    ("signal", "Place signals", &[KeyCode::KeyF]),
    ("traffic", "Show the traffic", &[KeyCode::KeyV]),
    ("remove", "Take up track", &[KeyCode::KeyX]),
    ("rotate", "Turn or change what is in hand", &[KeyCode::KeyR]),
    ("option", "Change how much is built", &[KeyCode::KeyO]),
    ("gradient", "Change the gradient", &[KeyCode::KeyG]),
    ("hill", "Change how a hill is passed", &[KeyCode::KeyU]),
    ("lower", "End the track lower", &[KeyCode::Comma]),
    ("raise", "End the track higher", &[KeyCode::Period]),
    ("follow", "Follow the train", &[KeyCode::KeyJ]),
    ("pause", "Pause", &[KeyCode::Space]),
    ("speed_1", "Normal speed", &[KeyCode::Digit1]),
    ("speed_2", "Fast", &[KeyCode::Digit2]),
    ("speed_3", "Fastest", &[KeyCode::Digit3]),
    ("help", "Help", &[KeyCode::KeyH, KeyCode::F1]),
];

fn stroke(code: KeyCode) -> InputStroke {
    InputStroke::Keyboard(KeyStroke {
        key: KeyMatch::Physical {
            value: format!("{code:?}"),
        },
        modifiers: Default::default(),
    })
}

fn registry() -> ActionRegistry {
    let action = |&(id, title, keys): &(&str, &str, &[KeyCode])| ActionDefinition {
        id: id.into(),
        title: title.into(),
        description: None,
        category_path: vec!["Railhead".into()],
        repeat_policy: Default::default(),
        allowed_devices: vec![DeviceClass::Keyboard],
        provenance: None,
        defaults: keys
            .iter()
            .enumerate()
            .map(|(index, key)| Binding {
                id: format!("{id}.{index}"),
                action: id.into(),
                sequence: vec![stroke(*key)],
                when: Default::default(),
                priority: 0,
            })
            .collect(),
    };
    ActionRegistry {
        actions: ACTIONS.iter().map(action).collect(),
    }
}

pub struct Controls {
    runtime: InputRuntime,
    held: SemanticControlState,
    pressed: Vec<String>,
    names: BTreeMap<&'static str, String>,
}

impl Default for Controls {
    fn default() -> Self {
        let name = |code: KeyCode| {
            let name = format!("{code:?}");
            let plain = name.strip_prefix("Key").or(name.strip_prefix("Digit"));
            match plain.unwrap_or(&name) {
                "Comma" => ",".into(),
                "Period" => ".".into(),
                plain => plain.to_string(),
            }
        };
        Self {
            runtime: InputRuntime::new(registry(), None, Default::default()),
            held: SemanticControlState::default(),
            pressed: Vec::new(),
            names: ACTIONS
                .iter()
                .map(|(id, _, keys)| (*id, name(keys[0])))
                .collect(),
        }
    }
}

impl Controls {
    /// A key went down or up at `seconds`.
    pub fn key(&mut self, code: KeyCode, down: bool, seconds: f64) {
        let now = (seconds * 1000.0) as u64;
        let decisions = if down {
            self.runtime.input_down(stroke(code), false, now)
        } else {
            self.runtime.input_up(&stroke(code), now)
        };
        self.held.apply_decisions(&decisions);
        self.pressed.extend(self.held.drain_presses());
    }

    /// The window lost the keyboard: nothing is held any more.
    pub fn release(&mut self) {
        self.runtime.reset("the window lost focus");
        self.held.clear();
    }

    /// Whether `action` was pressed since the last call of [`Controls::next_frame`].
    #[must_use]
    pub fn pressed(&self, action: &str) -> bool {
        self.pressed.iter().any(|pressed| pressed == action)
    }

    pub fn next_frame(&mut self) {
        self.pressed.clear();
    }

    /// Between -1 and 1 as `less` or `more` is held.
    #[must_use]
    pub fn axis(&self, less: &str, more: &str) -> f64 {
        f64::from(self.held.axis(less, more) as f32)
    }

    /// The key that does `action`.
    #[must_use]
    pub fn name(&self, action: &str) -> &str {
        self.names.get(action).map_or("?", String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_reach_their_actions() {
        let mut controls = Controls::default();
        controls.key(KeyCode::KeyT, true, 0.1);
        controls.key(KeyCode::KeyD, true, 0.2);
        assert!(controls.pressed("track"));
        assert_eq!(controls.axis("west", "east"), 1.0);
        controls.next_frame();
        assert!(!controls.pressed("track"));
        controls.key(KeyCode::KeyD, false, 0.3);
        assert_eq!(controls.axis("west", "east"), 0.0);
        assert_eq!(controls.name("speed_1"), "1");
    }
}
