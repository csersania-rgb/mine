use crate::player::avatar::Avatar;
use crate::{
    game::Session,
    render::{Renderer, View},
    settings::Settings,
    sounds::Sounds,
    storage::{timestamp, Entry, Save, Store},
    textures,
    ui::{
        self,
        performance::{CpuFrame, FrameHistory},
        Action, Menu, Page, Ui,
    },
    world::hash,
};
use macroquad::prelude::*;
use std::{
    io,
    time::{Duration, Instant},
};

pub struct App {
    atlas: Texture2D,
    font: Font,
    sounds: Sounds,
    renderer: Renderer,
    menu_background: Texture2D,
    frame_rate: FrameRate,
    history: FrameHistory,
    cpu_frame: CpuFrame,
    store: Store,
    settings: Settings,
    session: Option<Session>,
    worlds: Vec<Entry>,
    menu: Menu,
    page: Page,
    autosave: Option<std::thread::JoinHandle<io::Result<()>>>,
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
        ui::warm_font(&font);
        Self {
            menu_background: textures::menu_background(),
            frame_rate: FrameRate::default(),
            history: FrameHistory::default(),
            cpu_frame: CpuFrame::default(),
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
            autosave: None,
            last_save: 0.,
            debug: false,
            notice,
        }
    }

    fn finish_autosave(&mut self) -> io::Result<()> {
        if let Some(job) = self.autosave.take() {
            job.join()
                .map_err(|_| io::Error::other("Поток автосохранения завершился с ошибкой"))??;
        }
        Ok(())
    }

    fn persist(&mut self) -> io::Result<()> {
        // Finish the older write before replacing it with the current snapshot.
        if let Err(error) = self.finish_autosave() {
            self.error(error);
        }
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
                self.menu.reset_settings_input();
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
                    version: 7,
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

    pub fn profiling(&self) -> bool {
        self.debug
    }
    pub fn record_limiter(&mut self, elapsed: Duration) {
        self.cpu_frame.limiter = elapsed.as_secs_f32() * 1000.;
    }
    pub fn frame(&mut self, now: Instant) -> bool {
        self.history.record(now);
        self.frame_rate.record(now);
        if is_key_pressed(KeyCode::F3) && self.page != Page::Command {
            self.debug = !self.debug;
        }
        let mut cpu = CpuFrame::default();
        let elapsed = |start: Option<Instant>| {
            start.map_or(0., |start| start.elapsed().as_secs_f32() * 1000.)
        };
        let profiling = self.debug;
        let measure = || profiling.then(Instant::now);
        let shortcuts = measure();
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

        if is_key_pressed(self.settings.keys[7]) {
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
        cpu.actions = elapsed(shortcuts);
        if self.page == Page::Settings {
            ui::background(&self.menu_background);
        } else if let Some(session) = &mut self.session {
            let prepare = measure();
            self.renderer.prepare();
            self.renderer.profile(profiling);
            cpu.render = elapsed(prepare);
            session
                .terrain
                .configure(&mut session.world, &self.settings);
            if self.page == Page::Play && shortcut.is_none() {
                let update = measure();
                session.update(&self.settings, &self.sounds, &self.atlas);
                cpu.streaming = session.terrain.streaming_ms();
                cpu.simulation = (elapsed(update) - cpu.streaming).max(0.);
            }
            if self.page == Page::Loading {
                session.terrain.stream(
                    &mut session.world,
                    session.player.feet,
                    self.settings.distance,
                    &self.atlas,
                );
                cpu.streaming = session.terrain.streaming_ms();
            }
            let models = measure();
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
            cpu.models = elapsed(models);
            if self.page != Page::Loading {
                let scene = measure();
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
                cpu.render += elapsed(scene);
                cpu.upscale = self.renderer.upscale_ms();
            }
        } else {
            ui::background(&self.menu_background);
        }
        let interface = measure();
        let ui = Ui::new(&self.font);
        let action = match self.page {
            Page::Loading => {
                let s = self.session.as_ref().unwrap();
                clear_background(ui::INK);
                ui.center("Загрузка мира", ui.w * 0.5, ui.h * 0.5, 30., ui::CREAM);
                ui.center(
                    &s.terrain.chunk_summary(),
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
                self.settings.keys[8],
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
        if self.debug {
            let mut rows = Vec::new();
            let in_scene =
                !matches!(self.page, Page::Settings | Page::Loading) && self.session.is_some();
            if let Some(session) = &self.session {
                let p = session.player.feet.floor().as_ivec3();
                rows.push(format!(
                    "{}   X {}   Y {}   Z {}",
                    session.world.biome(p.xz()).map_or("Остров", |b| b.name()),
                    p.x,
                    p.y,
                    p.z
                ));
                rows.push(session.terrain.chunk_summary());
            }
            if in_scene {
                rows.extend(self.renderer.diagnostics());
            }
            let (aa, upscale) = self.renderer.presented();
            let render_mode = if in_scene {
                format!("   {aa:?}   {upscale:?}")
            } else {
                String::new()
            };
            rows.push(format!(
                "{} × {}{render_mode}",
                screen_width() as i32,
                screen_height() as i32
            ));
            ui::performance::panel(
                &ui,
                self.frame_rate.label(),
                &rows,
                &self.history,
                &self.cpu_frame,
                if in_scene {
                    self.renderer.pass_times().map(|p| p.as_slice())
                } else {
                    None
                },
            );
        } else if self.settings.show_fps {
            let label = self.frame_rate.label();
            let w = ui.width(label, 14.) + 20.;
            ui.rect(ui.w - w - 12., 8., w, 26., ui::INK);
            ui.right(label, ui.w - 22., 26., 14., ui::CREAM);
        }
        if let Some((message, until)) = &self.notice {
            if get_time() < *until {
                let w = (ui.width(message, 15.) + 26.).min(ui.w - 12.);
                ui.rect((ui.w - w) / 2., ui.h - 146., w, 32., ui::INK);
                ui.center(message, ui.w / 2., ui.h - 125., 15., ui::GOLD);
            }
        }
        cpu.interface = elapsed(interface);
        let actions = measure();
        if self.autosave.as_ref().is_some_and(|job| job.is_finished()) {
            if let Err(error) = self.finish_autosave() {
                self.error(error);
            }
        }
        if self.page == Page::Play && get_time() - self.last_save > 20. && self.autosave.is_none() {
            if let Some(session) = &self.session {
                let save = session.snapshot();
                let store = self.store.clone();
                let id = session.id.clone();
                self.last_save = get_time();
                match std::thread::Builder::new()
                    .name("autosave".into())
                    .spawn(move || store.save(&id, &save))
                {
                    Ok(job) => self.autosave = Some(job),
                    Err(error) => self.error(error),
                }
            }
        }
        let exit = match self.action(shortcut.unwrap_or(action)) {
            Ok(exit) => exit,
            Err(e) => {
                self.error(e);
                false
            }
        };
        cpu.actions += elapsed(actions);
        self.cpu_frame = cpu;
        exit
    }
}

#[derive(Default)]
struct FrameRate {
    since: Option<Instant>,
    frames: u32,
    label: String,
}
impl FrameRate {
    fn record(&mut self, now: Instant) {
        let since = self.since.get_or_insert(now);
        let elapsed = now.duration_since(*since);
        if elapsed.is_zero() {
            return;
        }
        self.frames += 1;
        if elapsed >= Duration::from_millis(500) {
            let seconds = elapsed.as_secs_f64();
            self.label = format!(
                "{:.0} FPS   {:.1} мс",
                f64::from(self.frames) / seconds,
                seconds * 1000. / f64::from(self.frames)
            );
            self.frames = 0;
            *since = now;
        }
    }
    fn label(&self) -> &str {
        if self.label.is_empty() {
            "— FPS"
        } else {
            &self.label
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_rate_averages_frames_over_half_second_windows() {
        let start = Instant::now();
        let mut rate = FrameRate::default();
        rate.record(start);
        for frame in 1..=59 {
            rate.record(start + Duration::from_secs_f64(f64::from(frame) / 120.));
        }
        assert_eq!(rate.label(), "— FPS");
        rate.record(start + Duration::from_millis(500));
        assert_eq!(rate.label(), "120 FPS   8.3 мс");
        for frame in 1..=29 {
            rate.record(
                start
                    + Duration::from_millis(500)
                    + Duration::from_secs_f64(f64::from(frame) / 60.),
            );
        }
        assert_eq!(rate.label(), "120 FPS   8.3 мс");
        rate.record(start + Duration::from_secs(1));
        assert_eq!(rate.label(), "60 FPS   16.7 мс");
    }
}
