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
        let settings = store.settings().unwrap_or_else(|e| {
            notice = Some((
                format!("Не удалось прочитать настройки · {e}"),
                get_time() + 8.,
            ));
            Settings::default()
        });
        if settings.fullscreen {
            set_fullscreen(true);
        }
        let panorama_world = World::new(Landscape::Continent, 41729, Default::default());
        Self {
            panorama: Terrain::new(&panorama_world),
            panorama_world,
            renderer: Renderer::new(),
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
            }
            Page::Settings => {
                self.menu.binding = None;
                self.menu.dragging = false;
                self.menu.dragging_distance = false;
            }
            Page::Play => {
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
                    version: 3,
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
                };
                let session = Session::open(now.to_string(), save);
                session.save(&self.store)?;
                self.session = Some(session);
                self.last_save = get_time();
                self.enter(Page::Play)?;
            }
            Action::Load(id) => {
                let save = self.store.load(&id)?;
                self.session = Some(Session::open(id, save));
                self.last_save = get_time();
                self.enter(Page::Play)?;
            }
            Action::ToggleFps => {
                self.settings.show_fps = !self.settings.show_fps;
                self.store.save_settings(&self.settings)?;
            }
            Action::RunCommand => {
                if let Some(session) = &mut self.session {
                    let message = session.player.command(&self.menu.command);
                    self.notice = Some((message.into(), get_time() + 3.));
                }
                self.enter(Page::Play)?;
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

    pub fn frame(&mut self) -> bool {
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
                Page::Command => shortcut = Some(Action::Go(Page::Play)),
                Page::Pause => shortcut = Some(Action::Go(Page::Play)),
                Page::Create | Page::Worlds => shortcut = Some(Action::Go(Page::Home)),
                Page::Settings if self.menu.binding.is_some() => {
                    self.menu.binding = None;
                }
                Page::Settings => shortcut = Some(Action::SaveSettings),
                _ => {}
            }
        }

        if self.page == Page::Play
            && shortcut.is_none()
            && ui::command_shortcut(&mut self.menu.command)
        {
            shortcut = Some(Action::Go(Page::Command));
        }
        if let Some(session) = &mut self.session {
            if self.page == Page::Play && shortcut.is_none() {
                session.update(&self.settings, &self.sounds, &self.atlas);
            }
            let player = &session.player;
            let hit = if self.page == Page::Play {
                session.target()
            } else {
                None
            };
            let (eye, forward) = session.camera();
            let avatar = Avatar::new(
                player,
                session.stride,
                session.pace,
                session.third_person && eye.distance(player.eye()) > 0.55,
            );
            self.renderer.scene(
                &session.terrain,
                View {
                    eye,
                    forward,
                    fov: self.settings.fov as f32,
                    distance: self.settings.distance as f32,
                },
                hit,
                Some(&avatar),
            );
        } else {
            let t = (get_time() as f32 * 0.032).sin();
            let start = self.panorama_world.start_column().as_vec2();
            let basis = self.panorama_world.start_basis();
            let view = start + basis * vec2(-22.0 + t * 3.6, 49.0 - t * 1.6);
            let look = start + basis * vec2(18.0, -24.0);
            let eye = vec3(view.x, 39.0, view.y);
            let forward = (vec3(look.x, 18.0, look.y) - eye).normalize();
            self.panorama.stream(
                &mut self.panorama_world,
                eye,
                self.settings.distance,
                &self.atlas,
            );
            self.renderer.scene(
                &self.panorama,
                View {
                    eye,
                    forward,
                    fov: 47.,
                    distance: self.settings.distance as f32,
                },
                None,
                None,
            );
        }
        let ui = Ui::new(&self.font);
        let action = match self.page {
            Page::Home => ui::home(&ui, &self.atlas, self.settings.show_fps),
            Page::Create => ui::create(&ui, &mut self.menu),
            Page::Worlds => ui::worlds(&ui, &mut self.menu, &self.worlds),
            Page::Settings => ui::settings(&ui, &mut self.menu, &mut self.settings),
            Page::Pause => ui::pause(&ui),
            Page::Command => ui::command_line(&ui, &mut self.menu.command),
            Page::Play => {
                let s = self.session.as_ref().unwrap();
                ui::hud(&ui, &self.atlas, s.slot, &s.name, s.help, &self.settings);
                if s.help {
                    if s.player.creative {
                        let hint = format!(
                            "Полёт   {} ↑   {} ↓",
                            crate::settings::key_name(self.settings.keys[4]),
                            crate::settings::key_name(self.settings.keys[5])
                        );
                        ui.rect(18., 116., ui.width(&hint, 14.) + 24., 25., ui::INK);
                        ui.text(&hint, 30., 134., 14., ui::GOLD);
                    }
                    let p = s.player.feet.floor().as_ivec3();
                    let biome = s.world.biome(p.xz()).map_or("Остров", |b| b.name());
                    let info = format!("{}    {} / {} / {}", biome, p.x, p.y, p.z);
                    ui.rect(18., 57., ui.width(&info, 14.) + 24., 25., ui::INK);
                    ui.text(&info, 30., 75., 14., ui::CREAM);
                    if let Some(hit) = s.target() {
                        let name = s.world.get(hit.cell).name();
                        ui.rect(18., 86., ui.width(name, 14.) + 24., 25., ui::INK);
                        ui.text(name, 30., 104., 14., ui::GOLD);
                    }
                }
                Action::None
            }
        };
        if self.settings.show_fps {
            let label = format!("{} FPS", get_fps());
            let width = ui.width(&label, 14.) + 16.;
            let y = if self.page == Page::Command {
                ui.h - 91.
            } else {
                ui.h - 36.
            };
            ui.rect(ui.w - width - 18., y, width, 23., ui::INK);
            ui.right(&label, ui.w - 26., y + 16., 14., ui::CREAM);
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
