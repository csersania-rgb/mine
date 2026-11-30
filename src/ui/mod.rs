mod widgets;
use crate::{
    blocks::{Block, PALETTE},
    settings::{key_name, Settings, ACTIONS, DISTANCE_RANGE, KEYS},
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
    Play,
    Command,
    Pause,
}

pub enum Action {
    None,
    Go(Page),
    Create,
    Load(String),
    Leave,
    Exit,
    SaveSettings,
    ToggleFps,
    RunCommand,
    Sound,
}

#[derive(Default)]
pub struct Menu {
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

pub fn home(ui: &Ui, atlas: &Texture2D, show_fps: bool) -> Action {
    ui.panorama_shade();
    let x = 58.;
    ui.cube(x + 11., 35., 11., Block::Grass, atlas);
    ui.text("Главное меню", x + 36., 52., 17., CREAM);
    ui.right("v0.12", ui.w - 42., 52., 15., INK);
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
    if ui.small(
        x + 129.,
        y - 24.,
        154.,
        if show_fps {
            "FPS · Вкл"
        } else {
            "FPS · Выкл"
        },
        show_fps,
    ) {
        return Action::ToggleFps;
    }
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
        ui.right("Играть", x + 460., top + 34., 16., GOLD);
        if ui.pressed(x, top, 480., 58.) {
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
    for (i, title) in ["Графика", "Звук", "Управление"].iter().enumerate() {
        if ui.small(x + i as f32 * 178., y + 75., 170., title, menu.tab == i) {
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
            ui.slider(
                x,
                y + 182.,
                526.,
                &mut s.distance,
                DISTANCE_RANGE,
                &mut menu.dragging_distance,
            );
            ui.text("Поле зрения", x, y + 250., 18., CREAM);
            ui.right(&format!("{}°", s.fov), x + 526., y + 250., 18., GOLD);
            ui.slider(x, y + 276., 526., &mut s.fov, (55, 95), &mut menu.dragging);
            ui.text("Полный экран", x, y + 346., 18., CREAM);
            if ui.small(
                x + 400.,
                y + 324.,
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
                let top = y + 185. + (i / 2) as f32 * 44.;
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

pub fn hud(
    ui: &Ui,
    atlas: &Texture2D,
    slot: usize,
    name: &str,
    show_help: bool,
    settings: &Settings,
) {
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
    let w = ui.width(name, 17.) + 32.;
    ui.rect(18., 18., w, 33., color_u8!(23, 32, 30, 194));
    ui.rect(18., 18., 3., 33., GOLD);
    ui.text(name, 31., 40., 17., CREAM);
    if show_help {
        let [f, b, l, r, j, s] = settings.keys.map(key_name);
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
        ui.rect(ui.w - w - 18., 18., w, 99., color_u8!(23, 32, 30, 194));
        for (i, t) in rows.iter().enumerate() {
            ui.text(t, ui.w - w - 4., 40. + i as f32 * 21., 14., CREAM);
        }
    }
}
