use macroquad::audio::{load_sound_from_bytes, play_sound, PlaySoundParams, Sound};

pub struct Sounds {
    pub step: Sound,
    pub mine: Sound,
    pub place: Sound,
    pub click: Sound,
}

impl Sounds {
    pub async fn load() -> Self {
        macro_rules! sound {
            ($name:literal) => {
                load_sound_from_bytes(include_bytes!(concat!(
                    "../../assets/sounds/",
                    $name,
                    ".wav"
                )))
                .await
                .expect("embedded WAV")
            };
        }
        Self {
            step: sound!("step"),
            mine: sound!("break"),
            place: sound!("place"),
            click: sound!("click"),
        }
    }
    pub fn play(&self, sound: &Sound, volume: i32, gain: f32) {
        if volume > 0 {
            play_sound(
                sound,
                PlaySoundParams {
                    looped: false,
                    volume: volume as f32 / 100.0 * gain,
                },
            );
        }
    }
}
