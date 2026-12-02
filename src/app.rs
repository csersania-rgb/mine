use crate::player::avatar::Avatar;
use crate::{
    game::Session,
    render::{mesh::Terrain, Renderer, View},
    settings::Settings,
    sounds::Sounds,
    storage::{timestamp, Entry, Save, Store},
    textures,
    ui::{self, Action, Menu, Page, Ui},
    world::{hash, Landscape, World},
};
use macroquad::prelude::*;
use std::io;

pub struct App {
    atlas: Texture2D,
    font: Font,
    sounds: Sounds,
    renderer: Renderer,
    panorama: Terrain,
    panorama_world: World,
    store: Store,
    settings: Settings,
    session: Option<Session>,
    worlds: Vec<Entry>,
    menu: Menu,
    page: Page,
    last_save: f64,
    debug: bool,
    notice: Option<(String, f64)>,
}

impl App {
    pub async fn new() -> Self {
        prevent_quit();
        let atlas = textures::terrain();
        let font = load_ttf_font_from_bytes(include_bytes!("../assets/fonts/GolosText.ttf"))
            .expect("embedded font");
        let store = Store::discover();
        let mut notice = None;
        let mut settings = store.settings().unwrap_or_else(|e| {
            notice = Some((
                format!("Не удалось прочитать настройки · {e}"),
                get_time() + 8.,
            ));
            Settings::default()
        });
        if settings.fullscreen || settings.borderless {
            crate::set_window_mode(&settings);
        }
        let renderer = Renderer::new();
        if settings.upscale == crate::settings::Upscale::Dlss
            && !crate::render::gpu::dlss_available()
        {
            settings.upscale = crate::settings::Upscale::Native;
        }
        let panorama_world = World::new(Landscape::Mainland, 41729, Default::default());
        Self {
            panorama: Terrain::new(&panorama_world),
            panorama_world,
            renderer,
            sounds: Sounds::load().await,
            atlas,
            font,
            store,
            settings,
            session: None,
            worlds: Vec::new(),
            menu: Menu::default(),
            page: Page::Home,
            last_save: 0.,
            debug: false,
            notice,
        }
    }

    fn persist(&mut self) -> io::Result<()> {
        if let Some(session) = &self.session {
            session.save(&self.store)?;
        }
        self.last_save = get_time();
        Ok(())
    }

    fn enter(&mut self, page: Page) -> io::Result<()> {
        match page {
            Page::Create => {
                self.menu.name.clear();
                self.menu.seed.clear();
                self.menu.seed_focus = false;
                clear_input_queue();
            }
            Page::Worlds => {
                self.worlds = self.store.worlds()?;
                self.menu.page = 0;
                self.menu.delete = None;
            }
            Page::Settings => {
                self.menu.binding = None;
                self.menu.dragging = false;
                self.menu.dragging_distance = false;
            }
            Page::Inventory | Page::Command => {
                set_cursor_grab(false);
                show_mouse(true);
                self.menu.selected = None;
                self.menu.creative_tab = false;
            }
            Page::Play => {
                #[cfg(windows)]
                if !crate::windows_input::foreground() {
                    self.pause();
                    return Ok(());
                }
                if let Some(session) = &mut self.session {
                    session.resume();
                }
            }
            _ => {}
        }
        self.page = page;
        Ok(())
    }

    fn action(&mut self, action: Action) -> io::Result<bool> {
        match action {
            Action::None => return Ok(false),
            Action::Go(page) => self.enter(page)?,
            Action::Create => {
                let now = timestamp();
                let seed =
                    self.menu.seed.parse().unwrap_or_else(|_| {
                        hash(now as u32, (now >> 32) as i32, (now >> 64) as i32)
                    });
                let name = self.menu.name.trim();
                let save = Save {
                    version: 5,
                    name: if name.is_empty() {
                        "Новый мир"
                    } else {
                        name
                    }
                    .into(),
                    seed,
                    edits: Default::default(),
                    pose: None,
                    slot: 0,
                    creative: false,
                    progress: Default::default(),
                };
                let session = Session::open(now.to_string(), save);
                session.save(&self.store)?;
                self.session = Some(session);
                self.last_save = get_time();
                self.enter(Page::Loading)?;
            }
            Action::Load(id) => {
                let save = self.store.load(&id)?;
                self.session = Some(Session::open(id, save));
                self.last_save = get_time();
                self.enter(Page::Loading)?;
            }
            Action::Delete(id) => {
                self.store.delete(&id)?;
                self.enter(Page::Worlds)?;
            }
            Action::RunCommand => {
                if let Some(session) = &mut self.session {
                    let message = session.command(&self.menu.command);
                    self.notice = Some((message, get_time() + 3.));
                }
                self.enter(if self.menu.command.starts_with("/tp ") {
                    Page::Loading
                } else {
                    Page::Play
                })?;
            }
            Action::SaveSettings => {
                self.store.save_settings(&self.settings)?;
                self.enter(if self.session.is_some() {
                    Page::Pause
                } else {
                    Page::Home
                })?;
            }
            Action::Leave => {
                self.persist()?;
                self.session = None;
                self.enter(Page::Home)?;
            }
            Action::Exit => {
                self.persist()?;
                self.store.save_settings(&self.settings)?;
                return Ok(true);
            }
            Action::Sound => {
                self.sounds
                    .play(&self.sounds.place, self.settings.volume, 0.9);
                return Ok(false);
            }
        }
        self.sounds
            .play(&self.sounds.click, self.settings.volume, 0.36);
        Ok(false)
    }

    fn pause(&mut self) {
        self.page = Page::Pause;
        set_cursor_grab(false);
        show_mouse(true);
        if let Err(e) = self.persist() {
            self.error(e);
        }
    }
    fn error(&mut self, e: io::Error) {
        eprintln!("Mine: {e}");
        self.notice = Some((format!("Ошибка файла · {e}"), get_time() + 9.));
    }

    pub fn fps_limit(&self) -> u32 {
        self.settings.fps_limit
    }

    pub fn frame(&mut self) -> bool {
        if is_key_pressed(KeyCode::F3) && self.page != Page::Command {
            self.debug = !self.debug;
        }
        #[cfg(windows)]
        let left_window = crate::windows_input::take_deactivation();
        #[cfg(not(windows))]
        let left_window = false;
        if self.page == Page::Play
            && (left_window || (self.settings.borderless && is_key_pressed(KeyCode::LeftAlt)))
        {
            self.pause();
        }
        let escape = is_key_pressed(KeyCode::Escape);
        let mut shortcut = None;
        if is_quit_requested() {
            shortcut = Some(Action::Exit);
        } else if escape {
            match self.page {
                Page::Play => {
                    self.pause();
                    shortcut = Some(Action::None);
                }
                Page::Inventory | Page::Command => shortcut = Some(Action::Go(Page::Play)),
                Page::Pause => shortcut = Some(Action::Go(Page::Play)),
                Page::Create | Page::Worlds => shortcut = Some(Action::Go(Page::Home)),
                Page::Settings if self.menu.binding.is_some() => {
                    self.menu.binding = None;
                }
                Page::Settings => shortcut = Some(Action::SaveSettings),
                _ => {}
            }
        }

        if is_key_pressed(KeyCode::E) {
            if self.page == Page::Inventory {
                shortcut = Some(Action::Go(Page::Play));
            } else if self.page == Page::Play {
                shortcut = Some(Action::Go(Page::Inventory));
            }
        }
        if self.page == Page::Play
            && shortcut.is_none()
            && ui::command_shortcut(&mut self.menu.command)
        {
            shortcut = Some(Action::Go(Page::Command));
        }
        if let Some(session) = &mut self.session {
            session
                .terrain
                .configure(&mut session.world, &self.settings);
            if self.page == Page::Play && shortcut.is_none() {
                session.update(&self.settings, &self.sounds, &self.atlas);
            }
            if self.page == Page::Loading {
                session.terrain.stream(
                    &mut session.world,
                    session.player.feet,
                    self.settings.distance,
                    &self.atlas,
                );
            }
            let player = &session.player;
            let hit = if self.page == Page::Play {
                session.target()
            } else {
                None
            };
            let (eye, forward) = session.camera();
            let mut avatar = Avatar::new(
                player,
                session.stride,
                session.pace,
                session.third_person && eye.distance(player.eye()) > 0.55,
            );
            avatar.interact(player, session.swing);
            avatar.world_items(
                &session.progress.drops,
                &self.atlas,
                eye,
                hit.filter(|h| session.world.get(h.cell) == crate::blocks::Block::TallGrass)
                    .map(|h| h.cell),
            );
            if self.page != Page::Loading {
                self.renderer.scene(
                    (&session.terrain, &session.world),
                    View {
                        eye,
                        forward,
                        fov: self.settings.fov as f32,
                        distance: self.settings.distance as f32,
                    },
                    hit,
                    Some(&avatar),
                    &self.settings,
                );
            }
        } else {
            let t = (get_time() as f32 * 0.032).sin();
            let start = self.panorama_world.start_column().as_vec2();
            let basis = self.panorama_world.start_basis();
            let view = start + basis * vec2(-22.0 + t * 3.6, 49.0 - t * 1.6);
            let look = start + basis * vec2(18.0, -24.0);
            let eye = vec3(view.x, 39.0, view.y);
            let forward = (vec3(look.x, 18.0, look.y) - eye).normalize();
            self.panorama
                .configure(&mut self.panorama_world, &self.settings);
            self.panorama.stream(
                &mut self.panorama_world,
                eye,
                self.settings.distance,
                &self.atlas,
            );
            self.renderer.scene(
                (&self.panorama, &self.panorama_world),
                View {
                    eye,
                    forward,
                    fov: 47.,
                    distance: self.settings.distance as f32,
                },
                None,
                None,
                &self.settings,
            );
        }
        let ui = Ui::new(&self.font);
        let action = match self.page {
            Page::Loading => {
                let s = self.session.as_ref().unwrap();
                clear_background(ui::INK);
                ui.center("Загрузка мира", ui.w * 0.5, ui.h * 0.5, 30., ui::CREAM);
                ui.center(
                    &s.terrain.diagnostics()[0],
                    ui.w * 0.5,
                    ui.h * 0.5 + 40.,
                    16.,
                    ui::GOLD,
                );
                if s.terrain.settled() {
                    Action::Go(Page::Play)
                } else {
                    Action::None
                }
            }
            Page::Inventory => ui::inventory(
                &ui,
                &self.atlas,
                &mut self.menu,
                self.session.as_mut().unwrap(),
            ),
            Page::Home => ui::home(&ui, &self.atlas),
            Page::Create => ui::create(&ui, &mut self.menu),
            Page::Worlds => ui::worlds(&ui, &mut self.menu, &self.worlds),
            Page::Settings => ui::settings(&ui, &mut self.menu, &mut self.settings),
            Page::Pause => ui::pause(&ui),
            Page::Command => ui::command_line(&ui, &mut self.menu.command),
            Page::Play => {
                let s = self.session.as_ref().unwrap();
                ui::hud(&ui, &self.atlas, s.slot, &s.progress.slots);
                if let Some(hit) = s.target() {
                    let name = s.world.get(hit.cell).name();
                    let w = ui.width(name, 16.) + 24.;
                    ui.rect((ui.w - w) / 2., 12., w, 28., ui::INK);
                    ui.center(name, ui.w / 2., 32., 16., ui::CREAM);
                }
                Action::None
            }
        };
        if self.debug || self.settings.show_fps {
            let terrain = self.session.as_ref().map_or(&self.panorama, |s| &s.terrain);
            let mut rows = vec![format!(
                "{} FPS   {:.1} мс",
                get_fps(),
                get_frame_time() * 1000.
            )];
            if self.debug {
                if let Some(s) = &self.session {
                    let p = s.player.feet.floor().as_ivec3();
                    rows.push(format!(
                        "{}   X {}   Y {}   Z {}",
                        s.world.biome(p.xz()).map_or("Остров", |b| b.name()),
                        p.x,
                        p.y,
                        p.z
                    ));
                }
                rows.extend(terrain.diagnostics());
                rows.extend(self.renderer.diagnostics());
                rows.push(format!(
                    "{} × {}   {:?}   {:?}",
                    screen_width() as i32,
                    screen_height() as i32,
                    self.settings.aa,
                    self.settings.upscale
                ));
            }
            let w = rows.iter().map(|v| ui.width(v, 14.)).fold(0., f32::max) + 20.;
            ui.rect(ui.w - w - 12., 8., w, rows.len() as f32 * 20. + 6., ui::INK);
            for (i, row) in rows.iter().enumerate() {
                ui.right(row, ui.w - 22., 26. + i as f32 * 20., 14., ui::CREAM);
            }
        }
        if let Some((message, until)) = &self.notice {
            if get_time() < *until {
                let w = (ui.width(message, 15.) + 26.).min(ui.w - 12.);
                ui.rect((ui.w - w) / 2., ui.h - 146., w, 32., ui::INK);
                ui.center(message, ui.w / 2., ui.h - 125., 15., ui::GOLD);
            }
        }
        if self.page == Page::Play && get_time() - self.last_save > 20. {
            self.last_save = get_time();
            if let Err(e) = self.persist() {
                self.error(e);
            }
        }
        match self.action(shortcut.unwrap_or(action)) {
            Ok(exit) => exit,
            Err(e) => {
                self.error(e);
                false
            }
        }
    }
}
