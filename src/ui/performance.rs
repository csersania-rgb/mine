use super::{Ui, CREAM, GOLD, INK, MUTED, TILE};
use macroquad::prelude::*;
use std::{collections::VecDeque, time::Instant};

const HISTORY_SECONDS: f32 = 4.;
const GRAPH_COLUMNS: usize = 180;

#[derive(Default)]
pub struct FrameHistory {
    previous: Option<Instant>,
    frames: VecDeque<(Instant, f32)>,
}

impl FrameHistory {
    pub fn record(&mut self, now: Instant) {
        if let Some(previous) = self.previous.replace(now) {
            let ms = (now - previous).as_secs_f32() * 1000.;
            self.frames.push_back((now, ms));
            while self.frames.front().is_some_and(|(time, _)| {
                self.frames.len() > 4096 || (now - *time).as_secs_f32() >= HISTORY_SECONDS
            }) {
                self.frames.pop_front();
            }
        }
    }

    fn columns(&self) -> [f32; GRAPH_COLUMNS] {
        let mut peaks = [0f32; GRAPH_COLUMNS];
        if let Some(now) = self.previous {
            for &(time, ms) in &self.frames {
                let age = (now - time).as_secs_f32() / HISTORY_SECONDS;
                let offset = (age * GRAPH_COLUMNS as f32) as usize;
                let i = GRAPH_COLUMNS - 1 - offset.min(GRAPH_COLUMNS - 1);
                // Keep the slowest frame when several frames share a column.
                peaks[i] = peaks[i].max(ms);
            }
        }
        peaks
    }
}

#[derive(Default)]
pub struct CpuFrame {
    pub streaming: f32,
    pub simulation: f32,
    pub models: f32,
    pub render: f32,
    pub interface: f32,
    pub actions: f32,
    pub limiter: f32,
    pub upscale: Option<f32>,
}

pub fn panel(
    ui: &Ui,
    fps: &str,
    rows: &[String],
    history: &FrameHistory,
    cpu: &CpuFrame,
    gpu: Option<&[(&str, f32)]>,
) {
    let width = 400.;
    let x = ui.w - width - 12.;
    let cpu_rows = [
        ("Чанки и LOD · главный поток", cpu.streaming),
        ("Игрок, физика и правки", cpu.simulation),
        ("Подготовка моделей", cpu.models),
        ("Вызовы рендера", cpu.render),
        ("Интерфейс", cpu.interface),
        ("Команды и сохранение", cpu.actions),
    ];
    let gpu_rows = gpu.map_or(1, <[_]>::len);
    let sections_height = 2. * 22.
        + (cpu_rows.len() + gpu_rows + 1 + usize::from(cpu.upscale.is_some())) as f32 * 15.;
    let info_y = 164. + sections_height;
    ui.rect(x, 8., width, info_y + rows.len() as f32 * 16. + 4., INK);
    ui.text("F3 · Производительность", x + 12., 29., 16., CREAM);
    ui.right(fps, x + width - 12., 29., 16., GOLD);
    graph(ui, x + 12., width - 24., history);

    let mut y = 164.;
    ui.text("CPU · время этапов, мс", x + 12., y, 14., CREAM);
    y += 18.;
    let peak = cpu_rows.iter().map(|&(_, ms)| ms).fold(0., f32::max);
    for (label, ms) in cpu_rows {
        metric(ui, x, width, y, label, ms, peak);
        y += 15.;
    }
    if let Some(ms) = cpu.upscale {
        metric(
            ui,
            x,
            width,
            y,
            "   В т. ч. FSR / DLSS и синхронизация",
            ms,
            f32::INFINITY,
        );
        y += 15.;
    }
    metric(
        ui,
        x,
        width,
        y,
        "Ожидание лимита FPS",
        cpu.limiter,
        f32::INFINITY,
    );
    y += 23.;

    ui.text("GPU · проходы OpenGL, мс", x + 12., y, 14., CREAM);
    y += 18.;
    if let Some(passes) = gpu {
        let peak = passes.iter().map(|&(_, ms)| ms).fold(0., f32::max);
        for &(label, ms) in passes {
            metric(ui, x, width, y, label, ms, peak);
            y += 15.;
        }
    } else {
        ui.text("Ожидание GPU-замеров / нет данных", x + 12., y, 13., MUTED);
    }
    for (i, row) in rows.iter().enumerate() {
        ui.text(row, x + 12., info_y + i as f32 * 16., 12., MUTED);
    }
}

fn metric(ui: &Ui, x: f32, width: f32, y: f32, label: &str, ms: f32, peak: f32) {
    let color = if ms > 0. && ms == peak { GOLD } else { MUTED };
    ui.text(label, x + 12., y, 13., color);
    ui.right(&format!("{ms:.2}"), x + width - 12., y, 13., color);
}

fn graph(ui: &Ui, x: f32, width: f32, history: &FrameHistory) {
    let peaks = history.columns();
    let peak = peaks.iter().copied().fold(0., f32::max);
    // Keep the normal frame budget readable after a multi-second stall.
    // Bars can reach the ceiling, while the peak label retains the full value.
    let limit = 50.;
    ui.text("Время кадра · последние 4 с", x, 51., 14., CREAM);
    if let Some(&(_, last)) = history.frames.back() {
        ui.right(
            &format!("{last:.1} мс   пик {peak:.1}"),
            x + width,
            51.,
            13.,
            MUTED,
        );
    }
    let width = width - 64.;
    let y = 59.;
    let height = 84.;
    ui.rect(x, y, width, height, TILE);
    let step = width / GRAPH_COLUMNS as f32;
    for (i, ms) in peaks.into_iter().enumerate().filter(|&(_, ms)| ms > 0.) {
        let bar = (height * (ms / limit).min(1.)).max(1.);
        let color = match ms {
            ms if ms > 33.33 => color_u8!(239, 127, 98, 255),
            ms if ms > 16.67 => GOLD,
            _ => color_u8!(134, 195, 146, 255),
        };
        ui.rect(x + i as f32 * step, y + height - bar, step, bar, color);
    }
    ui.text("50+ мс", x + width + 7., y + 9., 11., MUTED);
    for (fps, label) in [(30., "30 FPS"), (60., "60 FPS"), (120., "120 FPS")] {
        let guide = y + height * (1. - 1000. / fps / limit);
        ui.line(vec2(x, guide), vec2(x + width, guide), 1., MUTED);
        ui.text(label, x + width + 7., guide + 4., 11., CREAM);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn graph_keeps_a_short_spike_and_expires_old_frames() {
        let mut history = FrameHistory::default();
        let origin = Instant::now();
        for ms in [0, 8, 48, 53] {
            history.record(origin + Duration::from_millis(ms));
        }
        assert_eq!(history.columns()[GRAPH_COLUMNS - 1], 40.);
        for ms in (61..=4301).step_by(8) {
            history.record(origin + Duration::from_millis(ms));
        }
        assert!(history.columns().iter().all(|&ms| ms < 9.));
    }
}
