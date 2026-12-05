#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]
mod app;
mod benchmark;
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

pub fn set_window_mode(s: &settings::Settings) {
    #[cfg(windows)]
    windows_input::window_mode(s.borderless, s.fullscreen);
    #[cfg(not(windows))]
    set_fullscreen(s.fullscreen || s.borderless);
}
fn config() -> macroquad::conf::Conf {
    let bench = std::env::args().any(|a| a == "--benchmark");
    macroquad::conf::Conf {
        miniquad_conf: Conf {
            window_title: "MINE — Воксельная песочница".into(),
            icon: Some(textures::window_icon()),
            window_width: if bench { 1920 } else { 1152 },
            window_height: if bench { 1080 } else { 720 },
            window_resizable: true,
            fullscreen: bench,
            high_dpi: false,
            platform: miniquad::conf::Platform {
                swap_interval: Some(0),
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
    if std::env::args().any(|a| a == "--benchmark") {
        benchmark::run().await;
        return;
    }
    let mut pacing = FramePacer::default();
    let mut app = app::App::new().await;
    #[cfg(windows)]
    let mut input_ready = false;
    loop {
        let start = std::time::Instant::now();
        #[cfg(windows)]
        if !input_ready {
            input_ready = windows_input::attach_to_game_window();
        }
        if app.frame(start) {
            break;
        }
        next_frame().await;
        let wait = app.profiling().then(std::time::Instant::now);
        let limit = app.fps_limit();
        pacing.wait(start, limit);
        if let Some(wait) = wait {
            app.record_limiter(if limit > 0 {
                wait.elapsed()
            } else {
                std::time::Duration::ZERO
            });
        }
    }
}

/// Carry the presentation deadline across frames to compensate for sleep rounding.
#[derive(Default)]
struct FramePacer {
    next: Option<std::time::Instant>,
    limit: u32,
}

impl FramePacer {
    fn wait(&mut self, start: std::time::Instant, fps: u32) {
        if fps == 0 {
            self.next = None;
            return;
        }
        let budget = std::time::Duration::from_secs_f64(1. / f64::from(fps));
        let planned = self.next.filter(|_| fps == self.limit).unwrap_or(start) + budget;
        let now = std::time::Instant::now();
        let deadline = if planned <= now { now } else { planned };
        std::thread::sleep(deadline - now);
        self.next = Some(deadline);
        self.limit = fps;
    }
}
