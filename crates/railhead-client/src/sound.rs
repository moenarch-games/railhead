//! The game's few sounds, tones made by game-audio.
use game_audio::{AudioSettings, CueEvent, Director, DirectorConfig, SoundManifest};

const MANIFEST: &str = r#"{
  "clips": [
    { "id": "whistle", "source": { "tone": { "frequency_hz": 830, "duration_ms": 420, "waveform": "sine", "amplitude": 0.3 } } },
    { "id": "coin", "source": { "tone": { "frequency_hz": 1320, "duration_ms": 110, "waveform": "sine", "amplitude": 0.28 } } },
    { "id": "thud", "source": { "tone": { "frequency_hz": 95, "duration_ms": 130, "waveform": "noise", "amplitude": 0.5 } } },
    { "id": "buzz", "source": { "tone": { "frequency_hz": 150, "duration_ms": 140, "waveform": "square", "amplitude": 0.16 } } },
    { "id": "bell", "source": { "tone": { "frequency_hz": 660, "duration_ms": 700, "waveform": "sine", "amplitude": 0.4 } } }
  ],
  "cues": [
    { "kind": "depart", "clips": ["whistle"], "max_voices": 2, "gain_db": -10, "cooldown_ms": 900, "pitch_jitter": 0.06 },
    { "kind": "paid", "clips": ["coin"], "max_voices": 2, "gain_db": -8, "cooldown_ms": 250 },
    { "kind": "built", "clips": ["thud"], "max_voices": 2, "gain_db": -4 },
    { "kind": "refused", "clips": ["buzz"], "max_voices": 1, "gain_db": -8, "cooldown_ms": 200 },
    { "kind": "news", "clips": ["bell"], "max_voices": 1, "gain_db": -6, "cooldown_ms": 500 }
  ]
}"#;

#[cfg(not(target_arch = "wasm32"))]
type Output = Option<game_audio::KiraBackend>;
#[cfg(target_arch = "wasm32")]
type Output = Option<game_audio::WebAudioBackend>;

pub struct Sound {
    director: Director,
    output: Output,
    count: u64,
}

impl Sound {
    /// Sound through the machine's output; without one the game is silent.
    #[must_use]
    pub fn new() -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let output = game_audio::KiraBackend::new()
            .inspect_err(|error| crate::log(&format!("no sound: {error}")))
            .ok();
        #[cfg(target_arch = "wasm32")]
        let output = Some(game_audio::WebAudioBackend::new(""));
        Self {
            output,
            ..Self::silent()
        }
    }

    /// No sound at all.
    #[must_use]
    pub fn silent() -> Self {
        let manifest = SoundManifest::from_json(MANIFEST).expect("the sounds are well formed");
        Self {
            director: Director::new(manifest, DirectorConfig::default()),
            output: None,
            count: 0,
        }
    }

    pub fn set_volume(&mut self, volume: f32) {
        let settings = AudioSettings {
            master: volume,
            ..self.director.settings()
        };
        self.director.apply_settings(settings);
    }

    /// The browser lets a page sound only once the player has touched it.
    pub fn unlock(&mut self) {
        #[cfg(target_arch = "wasm32")]
        if let Some(output) = &mut self.output {
            output.unlock();
        }
    }

    pub fn play(&mut self, kind: &str, seconds: f64) {
        self.count += 1;
        let event = CueEvent::new(self.count.to_string(), kind);
        self.director.trigger(&event, seconds * 1000.0);
    }

    pub fn pump(&mut self) {
        match &mut self.output {
            Some(output) => {
                self.director.pump(output);
                for error in output.take_errors() {
                    crate::log(&format!("sound: {error}"));
                }
            }
            None => drop(self.director.drain()),
        }
    }
}

impl Default for Sound {
    fn default() -> Self {
        Self::new()
    }
}
