mod widgets;
use crate::{
    blocks::{Block, PALETTE},
    settings::{key_name, Settings, ACTIONS, KEYS},
    storage::Entry,
};
use macroquad::prelude::*;
pub use widgets::{Ui, CREAM, GOLD, INK, MUTED, TILE};

#[derive(PartialEq, Clone, Copy)]
pub enum Page {
    Home,
    Create,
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
    pub tab: usize,
    pub binding: Option<usize>,
    pub name: String,
    pub seed: String,
    pub seed_focus: bool,
    pub page: usize,
    pub dragging: bool,
    pub dragging_distance: bool,
    pub command: String,
}

pub fn home(ui: &Ui, atlas: &Texture2D) -> Action {
    ui.panorama_shade();
    let x = 58.;
    ui.cube(x + 11., 35., 11., Block::Grass, atlas);
    ui.text("Главное меню", x + 36., 52., 17., CREAM);
    ui.right("v0.12.2", ui.w - 42., 60., 15., INK);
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
    let (x, y) = ui.panel(586., 510., "Настройки");
    for (i, title) in ["Графика", "Звук", "Управление", "Эффекты"]
        .iter()
        .enumerate()
    {
        if ui.small(x + i as f32 * 133., y + 75., 127., title, menu.tab == i) {
            menu.tab = i;
            menu.binding = None;
        }
    }
    let mut result = Action::None;
    match menu.tab {
        0 => {
            ui.text("Дальность прорисовки", x, y + 150., 18., CREAM);
            ui.right(
                &format!("{} блоков", s.distance),
                x + 526.,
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
                526.,
                &mut t,
                (0, 1000),
                &mut menu.dragging_distance,
            );
            if t != previous {
                s.distance = (48. * (10000_f32 / 48.).powf(t as f32 / 1000.)).round() as i32;
            }
            let limits = [30, 60, 90, 120, 144, 165, 240, 360, 0];
            let caption = if s.fps_limit == 0 {
                "Без лимита".into()
            } else {
                format!("{} FPS", s.fps_limit)
            };
            ui.text("Лимит кадров", x, y + 357., 18., CREAM);
            if ui.small(x + 400., y + 335., 126., &caption, false) {
                s.fps_limit = limits[(limits.iter().position(|v| *v == s.fps_limit).unwrap_or(2)
                    + 1)
                    % limits.len()];
            }
            ui.text("Счётчик FPS", x, y + 402., 18., CREAM);
            if ui.small(
                x + 400.,
                y + 379.,
                126.,
                if s.show_fps { "Вкл" } else { "Выкл" },
                s.show_fps,
            ) {
                s.show_fps = !s.show_fps;
            }
            ui.text("Поле зрения", x, y + 250., 18., CREAM);
            ui.right(&format!("{}°", s.fov), x + 526., y + 250., 18., GOLD);
            ui.slider(x, y + 276., 526., &mut s.fov, (55, 95), &mut menu.dragging);
            ui.text("Полный экран", x, y + 312., 18., CREAM);
            if ui.small(
                x + 400.,
                y + 290.,
                126.,
                if s.fullscreen { "Вкл" } else { "Выкл" },
                s.fullscreen,
            ) {
                s.fullscreen = !s.fullscreen;
                set_fullscreen(s.fullscreen);
            }
        }
        1 => {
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
        3 if !crate::render::gpu::active() => {
            ui.text(
                "Для эффектов требуется OpenGL 4.3.",
                x,
                y + 160.,
                18.,
                CREAM,
            );
        }
        3 => {
            use crate::settings::{Aa, Upscale};
            ui.text("Сглаживание", x, y + 151., 17., CREAM);
            for (i, (mode, name)) in [
                (Aa::Off, "Выкл"),
                (Aa::Taa, "TAA"),
                (Aa::Smaa, "SMAA"),
                (Aa::Msaa, "MSAA 4×"),
            ]
            .into_iter()
            .enumerate()
            {
                if s.upscale == Upscale::Dlss && crate::render::gpu::dlss_available() {
                    if i == 0 {
                        ui.text("Сглаживание DLSS", x + 195., y + 151., 16., GOLD);
                    }
                    continue;
                }
                if ui.small(x + 175. + i as f32 * 88., y + 130., 84., name, s.aa == mode) {
                    s.aa = mode;
                }
            }
            ui.text("Масштабирование", x, y + 207., 17., CREAM);
            for (i, (mode, name)) in [
                (Upscale::Native, "100 %"),
                (Upscale::Fsr, "FSR 1"),
                (Upscale::Dlss, "DLSS"),
            ]
            .into_iter()
            .enumerate()
            {
                if mode == Upscale::Dlss && !crate::render::gpu::dlss_available() {
                    ui.text(
                        "DLSS · RTX",
                        x + 191. + i as f32 * 116.,
                        y + 206.,
                        14.,
                        MUTED,
                    );
                    continue;
                }
                if ui.small(
                    x + 175. + i as f32 * 116.,
                    y + 186.,
                    109.,
                    name,
                    s.upscale == mode,
                ) {
                    s.upscale = mode;
                }
            }
            ui.text("Анизотропия", x, y + 263., 17., CREAM);
            for (i, value) in [2, 4, 8, 16].into_iter().enumerate() {
                if ui.small(
                    x + 175. + i as f32 * 88.,
                    y + 242.,
                    84.,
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
                let top = y + 298. + i as f32 * 50.;
                ui.text(title, x, top + 21., 17., CREAM);
                if ui.small(
                    x + 400.,
                    top,
                    126.,
                    if *value { "Вкл" } else { "Выкл" },
                    *value,
                ) {
                    *value = !*value;
                }
            }
        }
        _ => {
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
            ui.text("Ломать / ставить", x, y + 353., 17., CREAM);
            if ui.small(
                x + 301.,
                y + 332.,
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
            ui.text(
                "1–9 — блок, PgUp / PgDn — набор, F5 — камера.",
                x,
                y + 401.,
                15.,
                MUTED,
            );
        }
    }
    if ui.button(x, y + 437., 526., "Сохранить и вернуться", true) {
        return Action::SaveSettings;
    }
    result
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

pub fn hud(ui: &Ui, atlas: &Texture2D, slot: usize, show_help: bool, settings: &Settings) {
    let (cx, cy) = (ui.w / 2., ui.h / 2.);
    ui.rect(cx - 6., cy - 1.5, 12., 3., INK);
    ui.rect(cx - 1.5, cy - 6., 3., 12., INK);
    ui.rect(cx - 5., cy - 0.65, 10., 1.3, CREAM);
    ui.rect(cx - 0.65, cy - 5., 1.3, 10., CREAM);
    let cell = 49.;
    let x = cx - cell * 4.5;
    let page = slot / 9;
    let y = ui.h - 65.;
    ui.rect(
        x - 4.,
        y - 4.,
        cell * 9. + 8.,
        56.,
        color_u8!(22, 32, 29, 209),
    );
    for (i, b) in PALETTE.iter().skip(page * 9).take(9).enumerate() {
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
        ui.cube(left + cell / 2., y + 9., 14., *b, atlas);
    }
    ui.right(
        &format!(
            "PgUp / PgDn    {} / {}",
            page + 1,
            PALETTE.len().div_ceil(9)
        ),
        x + cell * 9.,
        y - 8.,
        12.,
        CREAM,
    );
    let label = PALETTE[slot].name();
    let tw = ui.width(label, 17.);
    ui.rect(
        cx - tw / 2. - 11.,
        y - 35.,
        tw + 22.,
        24.,
        color_u8!(23, 32, 30, 192),
    );
    ui.center(label, cx, y - 17., 17., CREAM);
    if show_help {
        let [f, b, l, r, j, s, _] = settings.keys.map(key_name);
        let buttons = if settings.swap_mouse {
            "ПКМ / ЛКМ"
        } else {
            "ЛКМ / ПКМ"
        };
        let rows = [
            format!("{f} {l} {b} {r}   Ходьба"),
            format!("{j}   Прыжок     {s}   Бег"),
            format!("{buttons}   Ломать / ставить"),
            "/   Команды     F5   Камера     Esc   Пауза     F1   Подсказки".into(),
        ];
        let w = rows.iter().map(|t| ui.width(t, 14.)).fold(0.0, f32::max) + 28.;
        let offset = if settings.show_fps { 28. } else { 0. };
        ui.rect(
            ui.w - w - 18.,
            18. + offset,
            w,
            99.,
            color_u8!(23, 32, 30, 194),
        );
        for (i, t) in rows.iter().enumerate() {
            ui.text(t, ui.w - w - 4., 40. + offset + i as f32 * 21., 14., CREAM);
        }
    }
}
