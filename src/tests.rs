use super::*;
use blocks::Block;
use macroquad::prelude::*;
use player::{Motion, Player, Pose};
use settings::Settings;
use storage::{Save, Store};
use world::{ray, Edits, Landscape, World, CHUNK};

fn classic(seed: u32, edits: Edits) -> World {
    let mut world = World::new(Landscape::Classic, seed, edits);
    for z in 0..128 / CHUNK {
        for x in 0..128 / CHUNK {
            world.load(ivec2(x, z));
        }
    }
    world
}

fn platform() -> (World, Player) {
    let mut world = classic(8, Default::default());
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
        let world = classic(seed, Default::default());
        let mut cells = Vec::new();
        for x in (0..world.landscape.size()).step_by(7) {
            for z in (0..world.landscape.size()).step_by(7) {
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
    let world = classic(loaded.seed, loaded.edits);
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

#[test]
fn legacy_snapshot() {
    let mut hash = 14695981039346656037_u64;
    let w = classic(41729, Default::default());
    for z in 0..128 {
        for x in 0..128 {
            for y in 0..64 {
                hash = (hash ^ w.get(ivec3(x, y, z)) as u64).wrapping_mul(1099511628211);
            }
        }
    }
    assert_eq!(hash, 9260985498888411323);
}

#[test]
fn distant_chunks_unload_and_restore_edits_in_either_visit_order() {
    let seed = 738;
    let mut first = World::new(Landscape::Watershed, seed, Default::default());
    let key = first.start_column() / CHUNK;
    let distant = key - ivec2(9, 17);
    let p = ivec3(key.x * CHUNK + 15, 57, key.y * CHUNK);
    first.load_neighbours(key);
    assert!(first.edit(p, Block::Driftwood));
    assert!(first.edit(p + IVec3::X, Block::Clay));
    let before = |world: &World, key: IVec2| {
        let mut hash = 0_u64;
        for z in 0..CHUNK {
            for x in 0..CHUNK {
                for y in 0..world::HEIGHT {
                    hash = hash.wrapping_mul(1099511628211)
                        ^ world.get(ivec3(key.x * CHUNK + x, y, key.y * CHUNK + z)) as u64;
                }
            }
        }
        hash
    };
    let home_checksum = before(&first, key);
    first.retain_near(distant, 4);
    first.load_neighbours(distant);
    assert!(first.obstructs(p));
    assert_eq!(first.get(p), Block::Air);
    assert!(!first.edit(p, Block::Stone));
    let away_checksum = before(&first, distant);
    first.load_neighbours(key);
    assert_eq!(before(&first, key), home_checksum);
    assert_eq!(first.get(p + IVec3::X), Block::Clay);

    let dir = tempfile::tempdir().unwrap();
    let store = Store(dir.path().into());
    let pose = Pose {
        feet: [p.x as f32 + 0.5, 58.001, p.z as f32 + 0.5],
        pitch: 0.0,
        yaw: 0.4,
    };
    store
        .save(
            "stream",
            &Save {
                version: 2,
                name: "Тест".into(),
                seed,
                edits: first.edits,
                pose: Some(pose),
                slot: 8,
            },
        )
        .unwrap();
    let mut session = game::Session::open("stream".into(), store.load("stream").unwrap());
    assert_eq!(session.player.feet.to_array(), pose.feet);
    assert_eq!(session.world.get(p), Block::Driftwood);
    assert_eq!(session.world.get(p + IVec3::X), Block::Clay);
    session.world.load_neighbours(distant);
    assert_eq!(before(&session.world, distant), away_checksum);
    let mut reordered = World::new(Landscape::Watershed, seed, session.world.edits.clone());
    reordered.load_neighbours(distant);
    reordered.load_neighbours(key);
    assert_eq!(before(&reordered, key), home_checksum);
    session.save(&store).unwrap();
    assert_eq!(store.load("stream").unwrap().version, 2);
}
