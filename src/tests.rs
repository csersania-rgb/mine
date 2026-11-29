use super::*;
use blocks::Block;
use macroquad::prelude::*;
use player::{Motion, Player, Pose};
use settings::Settings;
use storage::{Save, Store};
use world::{ray, World};

fn platform() -> (World, Player) {
    let mut world = World::generate(8, Default::default());
    for z in 2..32 {
        for x in 2..12 {
            world.edit(ivec3(x, 50, z), Block::Stone);
        }
    }
    let player = Player::spawn(
        &world,
        Some(Pose {
            feet: [6.5, 51.001, 24.5],
            yaw: 0.0,
            pitch: 0.0,
        }),
    );
    (world, player)
}

fn still() -> Motion {
    Motion {
        strafe: 0.0,
        forward: 0.0,
        sprint: false,
        jump: false,
    }
}

#[test]
fn seeds_reproduce_the_island_and_change_the_coast() {
    let sample = |seed| {
        let world = World::generate(seed, Default::default());
        let mut cells = Vec::new();
        for x in (0..world::SIZE).step_by(7) {
            for z in (0..world::SIZE).step_by(7) {
                for y in 0..world::HEIGHT {
                    cells.push(world.get(ivec3(x, y, z)));
                }
            }
        }
        cells
    };
    let first = sample(941);
    assert_eq!(first, sample(941));
    assert_ne!(first, sample(942));
    for block in [Block::Grass, Block::Water, Block::Log, Block::Leaves] {
        assert!(first.contains(&block));
    }
}

#[test]
fn ray_selects_the_nearest_face_within_reach_including_negative_directions() {
    let (mut world, player) = platform();
    let eye = vec3(6.5, 54.5, 12.5);
    let near = ivec3(6, 54, 9);
    let far = ivec3(6, 54, 7);
    world.edit(near, Block::Stone);
    world.edit(far, Block::Dirt);
    assert!(ray::cast(&world, eye, Vec3::NEG_Z, 2.4).is_none());
    let hit = ray::cast(&world, eye, Vec3::NEG_Z, 6.0).unwrap();
    assert_eq!((hit.cell, hit.normal), (near, IVec3::Z));
    assert_eq!(
        game::edit_target(&mut world, &player, hit, Block::Air),
        Some(hit.cell)
    );
    let hit = ray::cast(&world, eye, Vec3::NEG_Z, 6.0).unwrap();
    assert_eq!(hit.cell, far);
    let placed = hit.cell + hit.normal;
    assert_eq!(
        game::edit_target(&mut world, &player, hit, Block::Planks),
        Some(placed)
    );
    assert_eq!(
        ray::cast(&world, eye, Vec3::NEG_Z, 6.0).unwrap().cell,
        placed
    );
    let top = ray::cast(
        &world,
        placed.as_vec3() + vec3(0.5, 3.0, 0.5),
        Vec3::NEG_Y,
        6.0,
    )
    .unwrap();
    assert_eq!((top.cell, top.normal), (placed, IVec3::Y));
    let underfoot = ray::cast(&world, player.eye(), Vec3::NEG_Y, 6.0).unwrap();
    assert_eq!(
        game::edit_target(&mut world, &player, underfoot, Block::Stone),
        None
    );
}

#[test]
fn walk_sprint_jump_land_and_stop_at_a_wall() {
    let (mut world, mut walk) = platform();
    let mut run = Player::spawn(&world, Some(walk.pose()));
    let mut motion = Motion {
        forward: 1.0,
        ..still()
    };
    for _ in 0..60 {
        walk.update(&world, &motion, 1.0 / 60.0);
    }
    motion.sprint = true;
    for _ in 0..60 {
        run.update(&world, &motion, 1.0 / 60.0);
    }
    assert!((walk.feet.z - 20.25).abs() < 0.02);
    assert!((run.feet.z - 17.3).abs() < 0.02);
    assert!(run.grounded);
    let start_y = run.feet.y;
    run.update(
        &world,
        &Motion {
            jump: true,
            ..still()
        },
        1.0 / 60.0,
    );
    let mut highest = run.feet.y;
    for _ in 0..90 {
        run.update(&world, &still(), 1.0 / 60.0);
        highest = highest.max(run.feet.y);
    }
    assert!(highest > start_y + 1.0 && run.grounded);
    assert!((run.feet.y - start_y).abs() < 0.003);
    for y in 51..54 {
        world.edit(ivec3(6, y, 15), Block::Stone);
    }
    for _ in 0..15 {
        run.update(&world, &motion, 0.1);
    }
    assert!((run.feet.z - 16.291).abs() < 0.003);
    assert!(run.occupies(run.feet.floor().as_ivec3()));
    assert!(!run.occupies(ivec3(6, 51, 15)));
}

#[test]
fn saves_restore_modified_blocks_camera_and_slot_after_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store(dir.path().into());
    let (mut world, player) = platform();
    let pos = ivec3(5, 51, 6);
    let mut save = Save {
        version: 1,
        name: "Первый остров".into(),
        seed: 8,
        edits: world.edits.clone(),
        pose: Some(player.pose()),
        slot: 3,
    };
    store.save("123", &save).unwrap();
    world.edit(pos, Block::Planks);
    world.edit(pos - IVec3::Y, Block::Air);
    save.edits = world.edits;
    save.slot = 6;
    store.save("123", &save).unwrap();
    drop(store);
    let store = Store(dir.path().into());
    assert_eq!(store.worlds().unwrap().len(), 1);
    let loaded = store.load("123").unwrap();
    assert_eq!(loaded.name, "Первый остров");
    assert_eq!(loaded.slot, 6);
    let world = World::generate(loaded.seed, loaded.edits);
    assert_eq!(world.get(pos), Block::Planks);
    assert_eq!(world.get(pos - IVec3::Y), Block::Air);
    let resumed = Player::spawn(&world, loaded.pose);
    assert_eq!(resumed.feet, player.feet);
    assert_eq!(resumed.direction(), player.direction());
}

#[test]
fn settings_round_trip_and_key_conflicts_swap() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store(dir.path().into());
    let mut settings = Settings {
        volume: 22,
        sensitivity: 35,
        distance: 3,
        fov: 85,
        swap_mouse: true,
        ..store.settings().unwrap()
    };
    settings.bind(0, KeyCode::S);
    assert_eq!(settings.keys[1], KeyCode::W);
    settings.bind(4, KeyCode::J);
    store.save_settings(&settings).unwrap();
    let restored = Store(dir.path().into()).settings().unwrap();
    assert_eq!(
        (
            restored.volume,
            restored.sensitivity,
            restored.distance,
            restored.fov
        ),
        (22, 35, 3, 85)
    );
    assert!(restored.swap_mouse);
    assert_eq!(restored.keys, settings.keys);
}
