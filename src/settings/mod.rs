use macroquad::prelude::KeyCode;
use serde::{Deserialize, Serialize};

pub const ACTIONS: [&str; 9] = [
    "Вперёд",
    "Назад",
    "Влево",
    "Вправо",
    "Прыжок",
    "Бег",
    "Присесть",
    "Инвентарь",
    "Выбросить",
];
pub const SHADOW_RANGE: (i32, i32) = (32, 1024);
pub const DISTANCE_RANGE: (i32, i32) = (48, 10_000);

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

#[derive(Default, Copy, Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Aa {
    #[default]
    Off,
    Taa,
    Smaa,
    Msaa,
}
#[derive(Default, Copy, Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Upscale {
    #[default]
    Native,
    Fsr,
    Fsr2,
    Fsr3,
    Dlss,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    #[serde(deserialize_with = "read_distance")]
    pub distance: i32,
    pub shadow_distance: i32,
    pub show_fps: bool,
    pub fps_limit: u32,
    pub lod_percent: i32,
    pub detailed_leaves: bool,
    pub borderless: bool,
    pub aa: Aa,
    pub upscale: Upscale,
    pub motion_blur: i32,
    pub dof: bool,
    pub anisotropy: i32,
    pub gi: bool,
    pub fov: i32,
    pub fullscreen: bool,
    pub volume: i32,
    pub sensitivity: i32,
    pub swap_mouse: bool,
    #[serde(with = "bindings")]
    pub keys: [KeyCode; 9],
}

impl Default for Settings {
    fn default() -> Self {
        use KeyCode::*;
        Self {
            distance: 104,
            shadow_distance: 512,
            show_fps: false,
            fps_limit: 120,
            lod_percent: 100,
            detailed_leaves: true,
            borderless: false,
            aa: Aa::Off,
            upscale: Upscale::Dlss,
            motion_blur: 0,
            dof: false,
            anisotropy: 4,
            gi: true,
            fov: 72,
            fullscreen: false,
            volume: 70,
            sensitivity: 50,
            swap_mouse: false,
            keys: [W, S, A, D, Space, LeftShift, LeftControl, E, Q],
        }
    }
}

impl Settings {
    pub fn near_distance(&self) -> i32 {
        (((self.distance as f32).sqrt() * 2.2).clamp(128., 224.) * self.lod_percent as f32 / 100.)
            .round()
            .clamp(96., 320.) as i32
    }
    pub fn sanitize(&mut self) {
        self.shadow_distance = self.shadow_distance.clamp(SHADOW_RANGE.0, SHADOW_RANGE.1);
        self.distance = self.distance.clamp(DISTANCE_RANGE.0, DISTANCE_RANGE.1);
        if self.fps_limit != 0 {
            self.fps_limit = self.fps_limit.clamp(30, 360);
        }
        self.lod_percent = self.lod_percent.clamp(60, 150);
        self.anisotropy = self.anisotropy.clamp(2, 16);
        self.motion_blur = self.motion_blur.clamp(0, 100);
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
    pub fn serialize<S: Serializer>(keys: &[KeyCode; 9], serializer: S) -> Result<S::Ok, S::Error> {
        keys.map(|key| KEYS.iter().find(|(k, _)| *k == key).unwrap().1)
            .serialize(serializer)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[KeyCode; 9], D::Error> {
        let names = Vec::<String>::deserialize(d)?;
        if !matches!(names.len(), 6 | 7 | 9) {
            return Err(serde::de::Error::custom("invalid bindings"));
        }
        let mut keys = Settings::default().keys;
        for (i, name) in names.iter().enumerate() {
            keys[i] = KEYS
                .iter()
                .find(|(_, s)| *s == name)
                .ok_or_else(|| serde::de::Error::custom("unknown key"))?
                .0;
        }
        for i in names.len()..keys.len() {
            if !keys[..i].contains(&keys[i]) {
                continue;
            }
            keys[i] = KEYS.iter().find(|(key, _)| !keys.contains(key)).unwrap().0;
        }
        Ok(keys)
    }
}
