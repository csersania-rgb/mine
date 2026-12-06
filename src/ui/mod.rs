pub mod performance;
mod widgets;
use crate::{
    blocks::{Block, PALETTE},
    settings::{key_name, Settings, ACTIONS, KEYS},
    storage::Entry,
};
use macroquad::prelude::*;
pub use widgets::{warm_font, Ui, CREAM, GOLD, INK, MUTED, TILE};

#[derive(PartialEq, Clone, Copy)]
pub enum Page {
    Home,
    Create,
    Inventory,
    Worlds,
    Settings,
    Loading,
    Play,
    Command,
    Pause,
}

pub enum Action {
    None,
    Go(Page),
    Create,
    Load(String),
    Delete(String),
    Leave,
    Exit,
    SaveSettings,
    RunCommand,
    Sound,
}

#[derive(Default)]
pub struct Menu {
    pub delete: Option<(String, String)>,
    pub selected: Option<usize>,
    pub creative_tab: bool,
    tab: SettingsTab,
    pub binding: Option<usize>,
    pub name: String,
    pub seed: String,
    pub seed_focus: bool,
    pub page: usize,
    pub dragging: bool,
    pub dragging_distance: bool,
    pub dragging_shadows: bool,
    pub dragging_lod: bool,
    pub dragging_cap: bool,
    dragging_blur: bool,
    pub command: String,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum SettingsTab {
    #[default]
    Graphics,
    Sound,
    Controls,
}

impl Menu {
    pub fn reset_settings_input(&mut self) {
        self.binding = None;
        self.dragging = false;
        self.dragging_distance = false;
        self.dragging_shadows = false;
        self.dragging_lod = false;
        self.dragging_cap = false;
        self.dragging_blur = false;
    }
}

pub fn background(texture: &Texture2D) {
    let screen = vec2(screen_width(), screen_height());
    let image = texture.size();
    let size = image * (screen / image).max_element();
    let offset = (screen - size) * 0.5;
    draw_texture_ex(
        texture,
        offset.x,
        offset.y,
        WHITE,
        DrawTextureParams {
            dest_size: Some(size),
            ..Default::default()
        },
    );
}

pub fn home(ui: &Ui, atlas: &Texture2D) -> Action {
    ui.panorama_shade();
    let x = 58.;
    ui.cube(x + 11., 35., 11., Block::Grass, atlas);
    ui.text("Главное меню", x + 36., 52., 17., CREAM);
    ui.right(
        concat!("v", env!("CARGO_PKG_VERSION")),
        ui.w - 42.,
        60.,
        15.,
        INK,
    );
    let y = (ui.h - 336.) * 0.48;
    ui.wordmark(x, y, 10.);
    ui.text("Воксельная песочница", x + 2., y + 113., 22., CREAM);
    let y = y + 153.;
    if ui.button(x, y, 285., "Создать мир", true) {
        return Action::Go(Page::Create);
    }
    if ui.button(x, y + 56., 285., "Мои миры", false) {
        return Action::Go(Page::Worlds);
    }
    if ui.button(x, y + 112., 285., "Настройки", false) {
        return Action::Go(Page::Settings);
    }
    let y = ui.h - 48.;
    let hot = ui.hover(x, y - 16., 100., 28.);
    ui.line(vec2(x, y - 9.), vec2(x + 12., y - 9.), 1.7, MUTED);
    ui.line(vec2(x, y - 9.), vec2(x + 4., y - 13.), 1.7, MUTED);
    ui.line(vec2(x, y - 9.), vec2(x + 4., y - 5.), 1.7, MUTED);
    ui.text(
        "Выход",
        x + 22.,
        y - 3.,
        16.,
        if hot { GOLD } else { CREAM },
    );
    if ui.pressed(x, y - 16., 100., 28.) {
        Action::Exit
    } else {
        Action::None
    }
}

fn field(ui: &Ui, x: f32, y: f32, w: f32, text: &str, hint: &str, focus: bool) {
    ui.rect(x, y, w, 43., TILE);
    if focus {
        ui.rect(x, y + 41., w, 2., GOLD);
    }
    ui.text(
        if text.is_empty() { hint } else { text },
        x + 12.,
        y + 28.,
        18.,
        if text.is_empty() { MUTED } else { CREAM },
    );
    if focus && (get_time() * 2.) as i32 % 2 == 0 {
        ui.rect(x + 12. + ui.width(text, 18.), y + 10., 2., 22., GOLD);
    }
}

pub fn command_shortcut(line: &mut String) -> bool {
    // Drain normal gameplay text so earlier keystrokes cannot enter the command.
    while let Some(c) = get_char_pressed() {
        if c == '/' {
            line.clear();
            line.push('/');
            return true;
        }
    }
    if is_key_pressed(KeyCode::Enter) {
        line.clear();
        return true;
    }
    false
}

pub fn command_line(ui: &Ui, line: &mut String) -> Action {
    if is_key_pressed(KeyCode::Backspace) {
        line.pop();
    }
    while let Some(c) = get_char_pressed() {
        if !c.is_control()
            && line.len() < 96
            && ui.width(line, 18.) + ui.width(&c.to_string(), 18.) < ui.w - 72.
        {
            line.push(c);
        }
    }
    let y = ui.h - 62.;
    field(ui, 18., y, ui.w - 36., line, "/help", true);
    if is_key_pressed(KeyCode::Enter) {
        if line.trim().is_empty() {
            Action::Go(Page::Play)
        } else {
            Action::RunCommand
        }
    } else {
        Action::None
    }
}

pub fn create(ui: &Ui, menu: &mut Menu) -> Action {
    let (x, y) = ui.panel(500., 388., "Новый мир");
    ui.text("Название мира", x, y + 92., 16., MUTED);
    ui.text("Зерно генерации", x, y + 185., 16., MUTED);
    if ui.pressed(x, y + 103., 440., 43.) {
        menu.seed_focus = false;
    }
    if ui.pressed(x, y + 196., 440., 43.) {
        menu.seed_focus = true;
    }
    if is_key_pressed(KeyCode::Tab) {
        menu.seed_focus = !menu.seed_focus;
    }
    let field_text = if menu.seed_focus {
        &mut menu.seed
    } else {
        &mut menu.name
    };
    if is_key_pressed(KeyCode::Backspace) {
        field_text.pop();
    }
    while let Some(c) = get_char_pressed() {
        if c.is_control() {
            continue;
        }
        if menu.seed_focus {
            if c.is_ascii_digit() && field_text.len() < 10 {
                let mut next = field_text.clone();
                next.push(c);
                if next.parse::<u32>().is_ok() {
                    *field_text = next;
                }
            }
        } else if field_text.chars().count() < 28
            && ui.width(field_text, 18.) + ui.width(&c.to_string(), 18.) < 410.
        {
            field_text.push(c);
        }
    }
    field(
        ui,
        x,
        y + 103.,
        440.,
        &menu.name,
        "Новый мир",
        !menu.seed_focus,
    );
    field(
        ui,
        x,
        y + 196.,
        440.,
        &menu.seed,
        "Случайное",
        menu.seed_focus,
    );
    ui.text(
        "Одинаковое зерно создаёт одинаковый мир.",
        x,
        y + 263.,
        15.,
        MUTED,
    );
    if ui.button(x, y + 308., 132., "Назад", false) {
        return Action::Go(Page::Home);
    }
    if ui.button(x + 147., y + 308., 293., "Создать и играть", true)
        || is_key_pressed(KeyCode::Enter)
    {
        return Action::Create;
    }
    Action::None
}

pub fn worlds(ui: &Ui, menu: &mut Menu, list: &[Entry]) -> Action {
    if let Some((id, name)) = menu.delete.clone() {
        let (x, y) = ui.panel(540., 254., "Удалить мир?");
        ui.text(&name, x, y + 95., 19., GOLD);
        ui.text(
            "Постройки и изменения этого мира будут потеряны.",
            x,
            y + 132.,
            16.,
            CREAM,
        );
        if ui.button(x, y + 168., 225., "Отмена", false) {
            menu.delete = None;
        }
        if ui.button(x + 250., y + 168., 225., "Удалить мир", true) {
            menu.delete = None;
            return Action::Delete(id);
        }
        return Action::None;
    }
    let (x, y) = ui.panel(540., 462., "Мои миры");
    if list.is_empty() {
        ui.text(
            "Здесь появятся ваши сохранённые миры.",
            x,
            y + 123.,
            19.,
            MUTED,
        );
        if ui.button(x, y + 154., 245., "Создать первый мир", true) {
            return Action::Go(Page::Create);
        }
    }
    for (row, item) in list.iter().skip(menu.page * 4).take(4).enumerate() {
        let top = y + 82. + row as f32 * 67.;
        ui.rect(
            x,
            top,
            480.,
            58.,
            if ui.hover(x, top, 480., 58.) {
                color_u8!(76, 89, 75, 255)
            } else {
                TILE
            },
        );
        ui.text(&item.name, x + 14., top + 23., 19., CREAM);
        ui.text(
            &format!("Зерно  {}", item.seed),
            x + 14.,
            top + 45.,
            14.,
            MUTED,
        );
        if ui.small(x + 387., top + 11., 89., "Удалить", false) {
            menu.delete = Some((item.id.clone(), item.name.clone()));
            return Action::None;
        }
        ui.right("Играть", x + 373., top + 34., 16., GOLD);
        if ui.pressed(x, top, 380., 58.) {
            return Action::Load(item.id.clone());
        }
    }
    if ui.button(x, y + 388., 135., "Назад", false) {
        return Action::Go(Page::Home);
    }
    if list.len() > 4 {
        if menu.page > 0 && ui.small(x + 272., y + 394., 58., "‹", false) {
            menu.page -= 1;
        }
        ui.center(
            &format!("{} / {}", menu.page + 1, list.len().div_ceil(4)),
            x + 370.,
            y + 416.,
            14.,
            MUTED,
        );
        if (menu.page + 1) * 4 < list.len() && ui.small(x + 420., y + 394., 58., "›", false) {
            menu.page += 1;
        }
    }
    Action::None
}

pub fn settings(ui: &Ui, menu: &mut Menu, s: &mut Settings) -> Action {
    let (x, y) = ui.panel(860., 605., "Настройки");
    for (i, (tab, title)) in [
        (SettingsTab::Graphics, "Графика"),
        (SettingsTab::Sound, "Звук"),
        (SettingsTab::Controls, "Управление"),
    ]
    .into_iter()
    .enumerate()
    {
        if ui.small(x + i as f32 * 269., y + 75., 262., title, menu.tab == tab) {
            menu.tab = tab;
            menu.reset_settings_input();
        }
    }
    let mut result = Action::None;
    match menu.tab {
        SettingsTab::Graphics => {
            ui.text("Дальность прорисовки", x, y + 150., 18., CREAM);
            ui.right(
                &format!("{} блоков", s.distance),
                x + 382.,
                y + 150.,
                18.,
                GOLD,
            );
            // A logarithmic scale retains precision at normal walking distances.
            let mut t =
                (1000.0 * (s.distance as f32 / 48.).ln() / (10000_f32 / 48.).ln()).round() as i32;
            let previous = t;
            ui.slider(
                x,
                y + 182.,
                382.,
                &mut t,
                (0, 1000),
                &mut menu.dragging_distance,
            );
            if t != previous {
                s.distance = (48. * (10000_f32 / 48.).powf(t as f32 / 1000.)).round() as i32;
            }
            ui.text("Дальность ближних деталей", x, y + 212., 16., CREAM);
            ui.right(
                &format!(
                    "{} % · {} блоков",
                    s.lod_percent,
                    s.near_distance().min(s.distance)
                ),
                x + 382.,
                y + 212.,
                16.,
                GOLD,
            );
            ui.slider(
                x,
                y + 232.,
                382.,
                &mut s.lod_percent,
                (60, 150),
                &mut menu.dragging_lod,
            );
            ui.text("Поле зрения", x, y + 266., 16., CREAM);
            ui.right(&format!("{}°", s.fov), x + 382., y + 266., 16., GOLD);
            ui.slider(x, y + 282., 382., &mut s.fov, (55, 95), &mut menu.dragging);
            ui.text("Режим окна", x, y + 312., 16., CREAM);
            for (i, label) in ["В окне", "Без рамки", "Полный экран"]
                .into_iter()
                .enumerate()
            {
                if ui.small(
                    x + i as f32 * 129.,
                    y + 320.,
                    124.,
                    label,
                    i == if s.borderless {
                        1
                    } else if s.fullscreen {
                        2
                    } else {
                        0
                    },
                ) {
                    s.fullscreen = i == 2;
                    s.borderless = i == 1;
                    crate::set_window_mode(s);
                }
            }
            let mut cap = if s.fps_limit == 0 {
                361
            } else {
                s.fps_limit as i32
            };
            ui.text("Лимит кадров", x, y + 375., 16., CREAM);
            ui.right(
                &if cap == 361 {
                    "Без лимита".into()
                } else {
                    format!("{cap} FPS")
                },
                x + 382.,
                y + 375.,
                16.,
                GOLD,
            );
            ui.slider(
                x,
                y + 393.,
                382.,
                &mut cap,
                (30, 361),
                &mut menu.dragging_cap,
            );
            s.fps_limit = if cap == 361 { 0 } else { cap as u32 };
            ui.text("Счётчик FPS", x, y + 431., 16., CREAM);
            if ui.small(
                x + 256.,
                y + 409.,
                126.,
                if s.show_fps { "Вкл" } else { "Выкл" },
                s.show_fps,
            ) {
                s.show_fps = !s.show_fps;
            }
            ui.text("Листва", x, y + 468., 17., CREAM);
            if ui.small(
                x + 125.,
                y + 446.,
                257.,
                if s.detailed_leaves {
                    "Детальная / прозрачная"
                } else {
                    "Быстрая / сплошная"
                },
                s.detailed_leaves,
            ) {
                s.detailed_leaves = !s.detailed_leaves;
            }
            ui.text("Дальность теней", x, y + 501., 16., CREAM);
            ui.right(
                &format!("{} блоков", s.shadow_distance),
                x + 382.,
                y + 501.,
                16.,
                GOLD,
            );
            ui.slider(
                x,
                y + 522.,
                382.,
                &mut s.shadow_distance,
                crate::settings::SHADOW_RANGE,
                &mut menu.dragging_shadows,
            );
            graphics_effects(ui, x + 418., y, s, &mut menu.dragging_blur);
        }
        SettingsTab::Sound => {
            ui.text("Громкость эффектов", x, y + 158., 20., CREAM);
            ui.right(&format!("{} %", s.volume), x + 526., y + 158., 19., GOLD);
            ui.slider(
                x,
                y + 193.,
                526.,
                &mut s.volume,
                (0, 100),
                &mut menu.dragging,
            );
            if ui.button(x, y + 245., 253., "Проверить звук", false) {
                result = Action::Sound;
            }
        }
        SettingsTab::Controls => {
            ui.text("Чувствительность мыши", x, y + 143., 18., CREAM);
            ui.right(
                &format!("{} %", s.sensitivity),
                x + 526.,
                y + 143.,
                17.,
                GOLD,
            );
            ui.slider(
                x,
                y + 162.,
                526.,
                &mut s.sensitivity,
                (10, 100),
                &mut menu.dragging,
            );
            for (i, action) in ACTIONS.iter().enumerate() {
                let left = x + (i % 2) as f32 * 271.;
                let top = y + 185. + (i / 2) as f32 * 37.;
                ui.text(action, left, top + 22., 16., CREAM);
                let waiting = menu.binding == Some(i);
                if ui.small(
                    left + 92.,
                    top,
                    158.,
                    if waiting {
                        "Нажмите клавишу"
                    } else {
                        key_name(s.keys[i])
                    },
                    waiting,
                ) {
                    menu.binding = Some(i);
                }
            }
            if let Some(action) = menu.binding {
                if let Some(k) =
                    get_last_key_pressed().filter(|k| KEYS.iter().any(|(code, _)| code == k))
                {
                    s.bind(action, k);
                    menu.binding = None;
                }
            }
            ui.text("Ломать / ставить", x, y + 394., 17., CREAM);
            if ui.small(
                x + 301.,
                y + 373.,
                225.,
                if s.swap_mouse {
                    "ПКМ / ЛКМ"
                } else {
                    "ЛКМ / ПКМ"
                },
                false,
            ) {
                s.swap_mouse = !s.swap_mouse;
            }
            ui.text("1–9 — хотбар, F5 — камера.", x, y + 439., 15., MUTED);
        }
    }
    if ui.button(x, y + 543., 800., "Сохранить и вернуться", true) {
        return Action::SaveSettings;
    }
    result
}

fn graphics_effects(ui: &Ui, x: f32, y: f32, s: &mut Settings, dragging: &mut bool) {
    use crate::settings::{Aa, Upscale};
    if !crate::render::gpu::active() {
        ui.text(
            "Для эффектов требуется OpenGL 4.3.",
            x,
            y + 150.,
            17.,
            MUTED,
        );
        return;
    }

    ui.text("Размытие в движении", x, y + 459., 16., CREAM);
    ui.right(
        &format!("{} %", s.motion_blur),
        x + 382.,
        y + 459.,
        16.,
        GOLD,
    );
    ui.slider(x, y + 474., 382., &mut s.motion_blur, (0, 100), dragging);
    let dlss_available = crate::render::gpu::dlss_available();
    ui.text("Сглаживание", x, y + 150., 17., CREAM);
    let active = crate::render::gpu::effective_upscale(s.upscale);
    if matches!(active, Upscale::Dlss | Upscale::Fsr2 | Upscale::Fsr3) {
        ui.text("Встроено в масштабирование", x, y + 184., 16., GOLD);
    } else {
        for (i, (mode, label)) in [
            (Aa::Off, "Выкл"),
            (Aa::Taa, "TAA"),
            (Aa::Smaa, "SMAA"),
            (Aa::Msaa, "MSAA 4×"),
        ]
        .into_iter()
        .enumerate()
        {
            if ui.small(x + i as f32 * 97., y + 162., 91., label, s.aa == mode) {
                s.aa = mode;
            }
        }
    }

    ui.text("Масштабирование", x, y + 226., 17., CREAM);
    for (i, (mode, label)) in [
        (Upscale::Native, "100 %"),
        (Upscale::Fsr, "FSR 1"),
        (Upscale::Fsr2, "FSR 2"),
        (Upscale::Fsr3, "FSR 3"),
        (Upscale::Dlss, "DLSS"),
    ]
    .into_iter()
    .enumerate()
    {
        let left = x + i as f32 * 77.;
        if matches!(mode, Upscale::Fsr2 | Upscale::Fsr3) && !crate::render::gpu::fsr_available(mode)
        {
            ui.center(label, left + 36., y + 260., 15., MUTED);
        } else if mode == Upscale::Dlss && !dlss_available {
            ui.center("DLSS", left + 36., y + 260., 15., MUTED);
        } else if ui.small(left, y + 238., 72., label, active == mode) {
            s.upscale = mode;
        }
    }

    ui.text("Анизотропия", x, y + 302., 17., CREAM);
    for (i, value) in [2, 4, 8, 16].into_iter().enumerate() {
        if ui.small(
            x + i as f32 * 97.,
            y + 314.,
            91.,
            &format!("{value}×"),
            s.anisotropy == value,
        ) {
            s.anisotropy = value;
        }
    }

    for (i, (title, value)) in [
        ("Глубина резкости", &mut s.dof),
        ("Непрямое освещение", &mut s.gi),
    ]
    .into_iter()
    .enumerate()
    {
        let top = y + 365. + i as f32 * 44.;
        ui.text(title, x, top + 22., 17., CREAM);
        if ui.small(
            x + 256.,
            top,
            126.,
            if *value { "Вкл" } else { "Выкл" },
            *value,
        ) {
            *value = !*value;
        }
    }
}

pub fn pause(ui: &Ui) -> Action {
    let (x, y) = ui.panel(390., 307., "Пауза");
    for (i, (title, act)) in [
        ("Продолжить", Action::Go(Page::Play)),
        ("Настройки", Action::Go(Page::Settings)),
        ("Сохранить и выйти", Action::Leave),
    ]
    .into_iter()
    .enumerate()
    {
        if ui.button(x, y + 80. + i as f32 * 62., 330., title, i == 0) {
            return act;
        }
    }
    Action::None
}

pub fn hud(ui: &Ui, atlas: &Texture2D, slot: usize, slots: &[crate::game::inventory::Stack]) {
    let (cx, cy) = (ui.w / 2., ui.h / 2.);
    ui.rect(cx - 6., cy - 1.5, 12., 3., INK);
    ui.rect(cx - 1.5, cy - 6., 3., 12., INK);
    ui.rect(cx - 5., cy - 0.65, 10., 1.3, CREAM);
    ui.rect(cx - 0.65, cy - 5., 1.3, 10., CREAM);
    let cell = 49.;
    let x = cx - cell * 4.5;
    let y = ui.h - 65.;
    ui.rect(
        x - 4.,
        y - 4.,
        cell * 9. + 8.,
        56.,
        color_u8!(22, 32, 29, 209),
    );
    for (i, b) in slots.iter().take(9).enumerate() {
        let left = x + i as f32 * cell;
        ui.rect(
            left,
            y,
            cell - 1.,
            48.,
            if slot % 9 == i {
                color_u8!(106, 111, 78, 255)
            } else {
                TILE
            },
        );
        if slot % 9 == i {
            ui.rect(left, y + 45., cell - 1., 3., GOLD);
        }
        ui.text(&(i + 1).to_string(), left + 4., y + 13., 11., MUTED);
        if b.count > 0 {
            ui.cube(left + cell / 2., y + 9., 14., b.block, atlas);
            ui.right(&b.count.to_string(), left + 45., y + 44., 12., CREAM);
        }
    }
}

pub fn inventory(
    ui: &Ui,
    atlas: &Texture2D,
    menu: &mut Menu,
    s: &mut crate::game::Session,
    toss: KeyCode,
) -> Action {
    let (x, y) = ui.panel(640., 530., "Инвентарь");
    if s.player.creative {
        if ui.small(x + 280., y + 20., 135., "Рюкзак", !menu.creative_tab) {
            menu.creative_tab = false;
            menu.selected = None;
        }
        if ui.small(x + 420., y + 20., 156., "Все блоки", menu.creative_tab) {
            menu.creative_tab = true;
            menu.selected = None;
        }
    }
    let cell = 48.;
    let draw = |px: f32, py: f32, b: crate::game::inventory::Stack, selected: bool| {
        ui.rect(px, py, 44., 44., if selected { GOLD } else { TILE });
        if b.count > 0 {
            ui.cube(px + 22., py + 5., 12., b.block, atlas);
            ui.right(&b.count.to_string(), px + 42., py + 41., 12., CREAM);
        }
        ui.pressed(px, py, 44., 44.)
    };
    let mut hover_slot = None;
    if menu.creative_tab && s.player.creative {
        for (i, &block) in PALETTE.iter().enumerate() {
            let left = x + (i % 12) as f32 * cell;
            let top = y + 85. + (i / 12) as f32 * cell;
            let stack = crate::game::inventory::Stack { block, count: 64 };
            if draw(left, top, stack, false) {
                s.progress.slots[s.slot] = stack;
            }
            if ui.hover(left, top, 44., 44.) {
                ui.text(block.name(), x, y + 392., 17., GOLD);
            }
        }
    } else {
        ui.text("Броня", x, y + 87., 15., CREAM);
        ui.text("Вторая рука", x + 258., y + 87., 15., CREAM);
        // Project the same dressed character mesh used in the world into the portrait.
        let avatar = crate::player::avatar::Avatar::new(&s.player, 0., 0., true);
        let yaw = Quat::from_rotation_y(s.player.yaw + 0.36);
        let mut triangles = Vec::new();
        for m in [&avatar.head, &avatar.body, &avatar.legs] {
            for t in m.indices.as_chunks::<3>().0 {
                let a = &m.vertices[t[0] as usize];
                let points = [t[0], t[1], t[2]]
                    .map(|i| yaw * (m.vertices[i as usize].position - s.player.feet));
                triangles.push((
                    points.iter().map(|v| v.z).sum::<f32>(),
                    points,
                    Color::from_rgba(a.color[0], a.color[1], a.color[2], 255),
                ));
            }
        }
        triangles.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, p, c) in triangles {
            let [a, b, d] = p.map(|v| vec2(x + 500. + v.x * 88., y + 221. - v.y * 88.) * ui.s);
            draw_triangle(a, b, d, c);
        }
        for i in (9..41).chain(0..9) {
            let (left, top) = match i {
                0..=8 => (x + i as f32 * cell, y + 402.),
                9..=35 => (
                    x + ((i - 9) % 9) as f32 * cell,
                    y + 222. + ((i - 9) / 9) as f32 * cell,
                ),
                36..=39 => (x + (i - 36) as f32 * cell, y + 98.),
                _ => (x + 265., y + 98.),
            };
            if draw(left, top, s.progress.slots[i], menu.selected == Some(i))
                && s.progress.slots[i].count > 0
            {
                menu.selected = Some(i);
            }
            if ui.hover(left, top, 44., 44.) {
                hover_slot = Some(i);
            }
            if hover_slot == Some(i) && s.progress.slots[i].count > 0 {
                ui.text(s.progress.slots[i].block.name(), x, y + 202., 15., GOLD);
            }
        }
    }
    if menu.creative_tab {
        for i in 0..9 {
            if draw(
                x + i as f32 * cell,
                y + 402.,
                s.progress.slots[i],
                s.slot == i,
            ) {
                s.slot = i;
            }
        }
    }
    if !menu.creative_tab {
        if let Some(from) = menu.selected {
            let (mx, my) = mouse_position();
            let stack = s.progress.slots[from];
            ui.cube(mx / ui.s + 9., my / ui.s - 8., 10., stack.block, atlas);
            if is_mouse_button_released(MouseButton::Left) {
                if let Some(to) = hover_slot {
                    s.progress.transfer(from, to)
                } else if !ui.hover(x - 32., y, 640., 530.) {
                    s.toss(from, true)
                }
                menu.selected = None;
            }
        }
        if let Some(i) = hover_slot.filter(|_| is_key_pressed(toss)) {
            s.toss(
                i,
                is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl),
            );
            menu.selected = None;
        }
    }
    if ui.button(x, y + 466., 575., "Вернуться в игру", true) {
        Action::Go(Page::Play)
    } else {
        Action::None
    }
}
