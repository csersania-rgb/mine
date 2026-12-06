pub mod inventory;
use crate::{
    blocks::Block,
    player::{Motion, Player},
    render::mesh::Terrain,
    settings::Settings,
    sounds::Sounds,
    storage::{Save, Store},
    world::{
        ray::{self, Hit},
        Landscape, World, CHUNK,
    },
};
use macroquad::prelude::*;
use std::io;

/// Air removes the target. All building materials attach to its exposed face.
pub fn edit_target(world: &mut World, player: &Player, hit: Hit, block: Block) -> Option<IVec3> {
    let p = if block == Block::Air {
        hit.cell
    } else {
        let face = hit.cell + hit.normal;
        if (block.solid() && player.occupies(face))
            || world.get(face).solid()
            || (block == Block::TallGrass
                && !matches!(
                    world.get(face - IVec3::Y),
                    Block::Grass | Block::Moss | Block::Dirt
                ))
        {
            return None;
        }
        face
    };
    let oriented = if matches!(block, Block::Log | Block::BirchLog) && hit.normal.y == 0 {
        block.branch(hit.normal.x != 0)
    } else {
        block
    };
    world.edit(p, oriented).then_some(p)
}

pub struct Session {
    pub world: World,
    pub terrain: Terrain,
    pub player: Player,
    pub id: String,
    pub name: String,
    pub seed: u32,
    pub slot: usize,
    pub progress: inventory::Progress,
    pub swing: f32,
    last_jump: f64,
    pub third_person: bool,
    pub stride: f32,
    pub pace: f32,
    ignore_delta: bool,
}

impl Session {
    pub fn open(id: String, mut save: Save) -> Self {
        let landscape = match save.version {
            1 => Landscape::Classic,
            2 => Landscape::Watershed,
            3 => Landscape::Continent,
            4 => Landscape::MainlandV4,
            5 => Landscape::MainlandV5,
            6 => Landscape::MainlandV6,
            7 => Landscape::MainlandV7,
            8 => Landscape::Mainland,
            _ => unreachable!("validated save version"),
        };
        let mut world = World::new(landscape, save.seed, save.edits);
        world.flow_levels = std::mem::take(&mut save.progress.flow_levels);
        world.load_neighbours(world.start_column() / CHUNK);
        if let Some(pose) = save.pose {
            let pos = Vec3::from_array(pose.feet).xz();
            if pos.is_finite()
                && pos.min_element() >= 0.0
                && pos.max_element() < landscape.size() as f32
            {
                world.load_neighbours(pos.as_ivec2() / CHUNK);
            }
        }
        save.progress.normalize();
        world.facing = std::mem::take(&mut save.progress.facing);
        world.time = save.progress.time;
        let terrain = Terrain::new(&world);
        let mut player = Player::spawn(&world, save.pose);
        player.creative = save.creative;
        player.flying = save.progress.flight.unwrap_or(save.creative);
        player.speed = save.progress.speed.clamp(0.1, 8.);
        Self {
            world,
            terrain,
            player,
            id,
            name: save.name,
            seed: save.seed,
            slot: save.slot % 9,
            progress: save.progress,
            swing: 0.,
            last_jump: -10.,
            third_person: false,
            stride: 0.,
            pace: 0.,
            ignore_delta: true,
        }
    }
    pub fn save(&self, store: &Store) -> io::Result<()> {
        store.save(&self.id, &self.snapshot())
    }
    pub fn snapshot(&self) -> Save {
        Save {
            version: match self.world.landscape {
                Landscape::Classic => 1,
                Landscape::Watershed => 2,
                Landscape::Continent => 3,
                Landscape::MainlandV4 => 4,
                Landscape::MainlandV5 => 5,
                Landscape::MainlandV6 => 6,
                Landscape::MainlandV7 => 7,
                Landscape::Mainland => 8,
            },
            name: self.name.clone(),
            seed: self.seed,
            edits: self.world.edits.clone(),
            pose: Some(self.player.pose()),
            slot: self.slot,
            creative: self.player.creative,
            progress: inventory::Progress {
                flow_levels: self.world.flow_levels.clone(),
                facing: self.world.facing.clone(),
                flight: Some(self.player.flying),
                time: self.world.time,
                speed: self.player.speed,
                ..self.progress.clone()
            },
        }
    }
    pub fn command(&mut self, line: &str) -> String {
        let cmd: Vec<_> = line.split_whitespace().collect();
        match cmd.as_slice() {
            ["/cm"] => self.player.command("/cm").into(),
            ["/help"] => {
                "/cm   /tp x y z   /time set day|night|0–23999   /clear   /speed 0.1–8".into()
            }
            ["/clear"] => {
                self.progress.slots.fill(Default::default());
                "Инвентарь очищен".into()
            }
            ["/speed", n] => match n.parse::<f32>() {
                Ok(v) if (0.1..=8.).contains(&v) => {
                    self.player.speed = v;
                    format!("Скорость ×{v}")
                }
                _ => "Скорость от 0.1 до 8".into(),
            },
            ["/time", "set", t] => {
                let time = match *t {
                    "day" => Some(6000),
                    "night" => Some(18000),
                    s => s.parse::<u16>().ok().filter(|n| *n < 24000),
                };
                if let Some(n) = time {
                    self.world.time = n;
                    self.world.clock_fraction = 0.;
                    format!("Время {n}")
                } else {
                    "Введите day, night или 0–23999".into()
                }
            }
            ["/tp", x, y, z] => {
                if let (Ok(x), Ok(y), Ok(z)) = (x.parse(), y.parse(), z.parse()) {
                    let p = vec3(x, y, z);
                    if p.is_finite() && self.world.in_bounds(p.floor().as_ivec3()) {
                        self.world.load_neighbours(p.xz().as_ivec2() / CHUNK);
                        if self.player.teleport(&self.world, p) {
                            return "Телепортация выполнена".into();
                        }
                    }
                }
                "Недоступные координаты или занятое место".into()
            }
            _ => "Неизвестная команда или аргументы. /help".into(),
        }
    }
    pub fn advance_time(&mut self, elapsed: f32) {
        self.world.clock_fraction += elapsed.clamp(0., 1.) * 20.;
        let ticks = self.world.clock_fraction as u16;
        self.world.clock_fraction -= ticks as f32;
        self.world.time = (self.world.time + ticks) % 24000;
    }
    pub fn toss(&mut self, slot: usize, stack: bool) {
        let eye = self.player.eye();
        let dir = self.player.direction();
        let mut pos = eye;
        for n in 1..=8 {
            let next = eye + dir * n as f32 * 0.23;
            if self.world.obstructs(next.floor().as_ivec3()) {
                break;
            }
            pos = next;
        }
        self.progress.toss(slot, stack, pos);
    }
    pub fn resume(&mut self) {
        clear_input_queue();
        self.ignore_delta = true;
        set_cursor_grab(true);
        show_mouse(false);
    }
    pub fn camera(&self) -> (Vec3, Vec3) {
        let eye = self.player.eye();
        let dir = self.player.direction();
        if !self.third_person {
            return (eye, dir);
        }
        let offset = -dir * 4.1;
        let mut from = eye;
        for i in 1..=32 {
            let p = eye + offset * (i as f32 / 32.);
            if [
                Vec3::ZERO,
                Vec3::X * 0.15,
                -Vec3::X * 0.15,
                Vec3::Z * 0.15,
                -Vec3::Z * 0.15,
                Vec3::Y * 0.15,
            ]
            .iter()
            .any(|v| self.world.obstructs((p + *v).floor().as_ivec3()))
            {
                break;
            }
            from = p;
        }
        (from, dir)
    }
    pub fn target(&self) -> Option<Hit> {
        ray::cast(
            &self.world,
            self.player.eye(),
            self.player.direction(),
            if self.player.creative { 12.0 } else { 6.0 },
        )
    }

    pub fn update(&mut self, s: &Settings, sounds: &Sounds, atlas: &Texture2D) {
        self.terrain
            .stream(&mut self.world, self.player.feet, s.distance, atlas);
        let delta = -mouse_delta_position() * vec2(screen_width(), screen_height()) * 0.5;
        if !self.ignore_delta {
            let sensitivity = 0.00045 + s.sensitivity as f32 * 0.000035;
            self.player.yaw =
                (self.player.yaw + delta.x * sensitivity).rem_euclid(std::f32::consts::TAU);
            self.player.pitch = (self.player.pitch - delta.y * sensitivity).clamp(-1.54, 1.54);
        }
        let entered = self.ignore_delta;
        self.ignore_delta = false;
        let [forward, back, left, right, jump, sprint, crouch, _, toss] = s.keys;
        let active = |k| is_key_down(k) || is_key_pressed(k);
        let held = |k| i32::from(active(k)) as f32;
        let motion = Motion {
            strafe: held(right) - held(left),
            forward: held(forward) - held(back),
            sprint: active(sprint),
            crouch: active(crouch),
            jump: active(jump),
        };
        if self.player.creative && is_key_pressed(jump) {
            let now = get_time();
            if now - self.last_jump < 0.32 {
                self.player.toggle_flight();
                self.last_jump = -10.;
            } else {
                self.last_jump = now;
            }
        }
        self.advance_time(get_frame_time());
        let wet = self.world.step_water(get_frame_time());
        if !wet.is_empty() {
            self.terrain.water_changed(&self.world, &wet, atlas);
        }
        if is_key_pressed(toss) {
            self.toss(
                self.slot,
                is_key_down(KeyCode::LeftControl) || is_key_down(KeyCode::RightControl),
            );
        }
        self.progress
            .tick(&self.world, self.player.feet, get_frame_time());
        self.swing = (self.swing - get_frame_time() * 4.).max(0.);
        let previous = self.player.feet;
        if self.player.update(&self.world, &motion, get_frame_time()) {
            sounds.play(&sounds.step, s.volume, 0.42);
        }
        let traveled = (self.player.feet - previous).xz().length();
        self.stride += traveled * 3.4;
        let pace = if self.player.flying {
            0.
        } else {
            (traveled / get_frame_time().max(0.001) / 4.25).min(1.)
        };
        self.pace += (pace - self.pace) * (get_frame_time() * 13.).min(1.);
        if is_key_pressed(KeyCode::F5) {
            self.third_person = !self.third_person;
        }
        for (i, key) in [
            KeyCode::Key1,
            KeyCode::Key2,
            KeyCode::Key3,
            KeyCode::Key4,
            KeyCode::Key5,
            KeyCode::Key6,
            KeyCode::Key7,
            KeyCode::Key8,
            KeyCode::Key9,
        ]
        .iter()
        .enumerate()
        {
            if is_key_pressed(*key) {
                self.slot = i;
            }
        }
        let wheel = mouse_wheel().1;
        if wheel != 0. {
            self.slot = (self.slot as i32 - wheel.signum() as i32).rem_euclid(9) as usize;
        }
        if entered {
            return;
        }
        let (remove, place) = if s.swap_mouse {
            (MouseButton::Right, MouseButton::Left)
        } else {
            (MouseButton::Left, MouseButton::Right)
        };
        if let Some(hit) = self.target() {
            let edit = if is_mouse_button_pressed(remove) {
                Some((Block::Air, &sounds.mine))
            } else if is_mouse_button_pressed(place) {
                (self.progress.slots[self.slot].count > 0)
                    .then_some((self.progress.slots[self.slot].block, &sounds.place))
            } else {
                None
            };
            if let Some((block, sound)) = edit {
                let original = self.world.get(hit.cell);
                if let Some(p) = edit_target(&mut self.world, &self.player, hit, block) {
                    self.swing = 1.;
                    if block == Block::Air {
                        if !self.player.creative {
                            self.progress.drop_block(original.inventory_block(), p);
                        }
                    } else {
                        self.world.set_facing(p, self.player.yaw);
                        if !self.player.creative {
                            self.progress.slots[self.slot].take();
                        }
                    }
                    self.terrain.rebuild(&self.world, p, atlas);
                    sounds.play(sound, s.volume, 0.88);
                }
            }
        }
    }
}
