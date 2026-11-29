#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]
mod app;
mod blocks;
mod game;
mod player;
mod render;
mod settings;
mod sounds;
mod storage;
#[cfg(test)]
mod tests;
mod textures;
mod ui;
#[cfg(windows)]
#[path = "input/windows.rs"]
mod windows_input;
mod world;

use macroquad::prelude::*;

fn config() -> macroquad::conf::Conf {
    macroquad::conf::Conf {
        miniquad_conf: Conf {
            window_title: "MINE — Воксельная песочница".into(),
            icon: Some(textures::window_icon()),
            window_width: 1152,
            window_height: 720,
            window_resizable: true,
            high_dpi: false,
            platform: miniquad::conf::Platform {
                swap_interval: Some(1),
                ..Default::default()
            },
            ..Default::default()
        },
        draw_call_vertex_capacity: 10000,
        draw_call_index_capacity: 15000,
        ..Default::default()
    }
}

#[macroquad::main(config)]
async fn main() {
    let mut app = app::App::new().await;
    #[cfg(windows)]
    let mut input_ready = false;
    loop {
        #[cfg(windows)]
        if !input_ready {
            input_ready = windows_input::attach_to_game_window();
        }
        if app.frame() {
            break;
        }
        next_frame().await;
    }
}
