use crate::{
    blocks::{Block, PALETTE},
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
        if player.occupies(face) || world.get(face).solid() {
            return None;
        }
        face
    };
    world.edit(p, block).then_some(p)
}

pub struct Session {
    pub world: World,
    pub terrain: Terrain,
    pub player: Player,
    pub id: String,
    pub name: String,
    pub seed: u32,
    pub slot: usize,
    pub help: bool,
    pub third_person: bool,
    pub stride: f32,
    pub pace: f32,
    ignore_delta: bool,
}

impl Session {
    pub fn open(id: String, save: Save) -> Self {
        let landscape = match save.version {
            1 => Landscape::Classic,
            2 => Landscape::Watershed,
            3 => Landscape::Continent,
            _ => unreachable!("validated save version"),
        };
        let mut world = World::new(landscape, save.seed, save.edits);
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
        let terrain = Terrain::new(&world);
        let mut player = Player::spawn(&world, save.pose);
        player.creative = save.creative;
        Self {
            world,
            terrain,
            player,
            id,
            name: save.name,
            seed: save.seed,
            slot: save.slot.min(PALETTE.len() - 1),
            help: true,
            third_person: false,
            stride: 0.,
            pace: 0.,
            ignore_delta: true,
        }
    }
    pub fn save(&self, store: &Store) -> io::Result<()> {
        store.save(
            &self.id,
            &Save {
                version: match self.world.landscape {
                    Landscape::Classic => 1,
                    Landscape::Watershed => 2,
                    Landscape::Continent => 3,
                },
                name: self.name.clone(),
                seed: self.seed,
                edits: self.world.edits.clone(),
                pose: Some(self.player.pose()),
                slot: self.slot,
                creative: self.player.creative,
            },
        )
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
        let offset = -dir * 4.1 + Vec3::Y * 0.55 + dir.cross(Vec3::Y).normalize_or_zero() * 0.65;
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
        let reach = self.target().map_or(6., |h| {
            let face = h.cell.as_vec3() + Vec3::splat(0.5) + h.normal.as_vec3() * 0.5;
            (face - eye).dot(h.normal.as_vec3()) / dir.dot(h.normal.as_vec3())
        });
        (from, (eye + dir * reach - from).normalize_or_zero())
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
        let [forward, back, left, right, jump, sprint] = s.keys;
        let active = |k| is_key_down(k) || is_key_pressed(k);
        let held = |k| i32::from(active(k)) as f32;
        let motion = Motion {
            strafe: held(right) - held(left),
            forward: held(forward) - held(back),
            sprint: active(sprint),
            jump: active(jump),
        };
        let previous = self.player.feet;
        if self.player.update(&self.world, &motion, get_frame_time()) {
            sounds.play(&sounds.step, s.volume, 0.42);
        }
        let traveled = (self.player.feet - previous).xz().length();
        self.stride += traveled * 3.4;
        let pace = if self.player.creative {
            0.
        } else {
            (traveled / get_frame_time().max(0.001) / 4.25).min(1.)
        };
        self.pace += (pace - self.pace) * (get_frame_time() * 13.).min(1.);
        if is_key_pressed(KeyCode::F5) {
            self.third_person = !self.third_person;
        }
        let pages = PALETTE.len().div_ceil(9);
        let page = self.slot / 9;
        if is_key_pressed(KeyCode::PageDown) {
            self.slot = (page + 1) % pages * 9;
        }
        if is_key_pressed(KeyCode::PageUp) {
            self.slot = (page + pages - 1) % pages * 9;
        }
        if is_key_pressed(KeyCode::F1) {
            self.help = !self.help;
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
                self.slot = (self.slot / 9 * 9 + i).min(PALETTE.len() - 1);
            }
        }
        let wheel = mouse_wheel().1;
        if wheel != 0. {
            self.slot = (self.slot as i32 - wheel.signum() as i32).rem_euclid(PALETTE.len() as i32)
                as usize;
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
                Some((PALETTE[self.slot], &sounds.place))
            } else {
                None
            };
            if let Some((block, sound)) = edit {
                if let Some(p) = edit_target(&mut self.world, &self.player, hit, block) {
                    self.terrain.rebuild(&self.world, p, atlas);
                    sounds.play(sound, s.volume, 0.88);
                }
            }
        }
    }
}
