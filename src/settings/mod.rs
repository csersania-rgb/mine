use macroquad::prelude::KeyCode;
use serde::{Deserialize, Serialize};

pub const ACTIONS: [&str; 6] = ["Вперёд", "Назад", "Влево", "Вправо", "Прыжок", "Бег"];
pub const DISTANCE_RANGE: (i32, i32) = (48, 168);

fn read_distance<'de, D: serde::Deserializer<'de>>(d: D) -> Result<i32, D::Error> {
    let value = i32::deserialize(d)?;
    // Earlier settings stored the index of one of four buttons.
    Ok(match value {
        0 => 48,
        1 => 72,
        2 => 104,
        3 => 168,
        blocks => blocks.clamp(DISTANCE_RANGE.0, DISTANCE_RANGE.1),
    })
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    #[serde(deserialize_with = "read_distance")]
    pub distance: i32,
    pub show_fps: bool,
    pub fov: i32,
    pub fullscreen: bool,
    pub volume: i32,
    pub sensitivity: i32,
    pub swap_mouse: bool,
    #[serde(with = "bindings")]
    pub keys: [KeyCode; 6],
}

impl Default for Settings {
    fn default() -> Self {
        use KeyCode::*;
        Self {
            distance: 104,
            show_fps: false,
            fov: 72,
            fullscreen: false,
            volume: 70,
            sensitivity: 50,
            swap_mouse: false,
            keys: [W, S, A, D, Space, LeftShift],
        }
    }
}

impl Settings {
    pub fn sanitize(&mut self) {
        self.distance = self.distance.clamp(DISTANCE_RANGE.0, DISTANCE_RANGE.1);
        self.fov = self.fov.clamp(55, 95);
        self.volume = self.volume.clamp(0, 100);
        self.sensitivity = self.sensitivity.clamp(10, 100);
    }

    pub fn bind(&mut self, action: usize, key: KeyCode) {
        if let Some(other) = self.keys.iter().position(|k| *k == key) {
            self.keys.swap(action, other);
        } else {
            self.keys[action] = key;
        }
    }
}

macro_rules! keys {
    ($($key:ident),*) => { &[$((KeyCode::$key, stringify!($key))),*] }
}

pub const KEYS: &[(KeyCode, &str)] = keys![
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    Up,
    Down,
    Left,
    Right,
    Space,
    LeftShift,
    RightShift,
    LeftControl,
    RightControl,
    Tab
];

pub fn key_name(key: KeyCode) -> &'static str {
    match key {
        KeyCode::Space => "Пробел",
        KeyCode::LeftShift => "Лев. Shift",
        KeyCode::RightShift => "Пр. Shift",
        KeyCode::LeftControl => "Лев. Ctrl",
        KeyCode::RightControl => "Пр. Ctrl",
        _ => KEYS
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, s)| *s)
            .unwrap_or("?"),
    }
}

mod bindings {
    use super::*;
    use serde::{Deserializer, Serializer};
    pub fn serialize<S: Serializer>(keys: &[KeyCode; 6], serializer: S) -> Result<S::Ok, S::Error> {
        keys.map(|key| KEYS.iter().find(|(k, _)| *k == key).unwrap().1)
            .serialize(serializer)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[KeyCode; 6], D::Error> {
        let names = <[String; 6]>::deserialize(d)?;
        let mut keys = Settings::default().keys;
        for (i, name) in names.iter().enumerate() {
            keys[i] = KEYS
                .iter()
                .find(|(_, s)| *s == name)
                .ok_or_else(|| serde::de::Error::custom("unknown key"))?
                .0;
        }
        Ok(keys)
    }
}
