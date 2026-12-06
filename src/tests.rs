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
            crouched: false,
        }),
    );
    (world, player)
}

fn still() -> Motion {
    Motion {
        strafe: 0.0,
        forward: 0.0,
        sprint: false,
        crouch: false,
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
        creative: false,
        progress: Default::default(),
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
        distance: 137,
        show_fps: true,
        fov: 85,
        swap_mouse: true,
        ..store.settings().unwrap()
    };
    settings.bind(0, KeyCode::S);
    assert_eq!(settings.keys[1], KeyCode::W);
    settings.bind(4, KeyCode::J);
    settings.bind(0, KeyCode::E);
    settings.bind(4, KeyCode::Q);
    assert_eq!(settings.keys[7], KeyCode::S);
    assert_eq!(settings.keys[8], KeyCode::J);
    store.save_settings(&settings).unwrap();
    let restored = Store(dir.path().into()).settings().unwrap();
    assert_eq!(
        (
            restored.volume,
            restored.sensitivity,
            restored.distance,
            restored.fov
        ),
        (22, 35, 137, 85)
    );
    assert!(restored.swap_mouse && restored.show_fps);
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
    assert!(first.edit(p, Block::Planks));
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
        crouched: false,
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
                creative: false,
                progress: Default::default(),
            },
        )
        .unwrap();
    let mut session = game::Session::open("stream".into(), store.load("stream").unwrap());
    assert_eq!(session.player.feet.to_array(), pose.feet);
    assert_eq!(session.world.get(p), Block::Planks);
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

#[test]
fn continent_restores_edits_at_the_floor_ceiling_and_outer_edge() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store(dir.path().into());
    let mut world = World::new(Landscape::Continent, 317, Edits::default());
    assert_eq!(
        (
            world.landscape.size(),
            world.landscape.bottom(),
            world.landscape.top()
        ),
        (128_000, -512, 1536)
    );
    let floor = ivec3(127_984, -512, 127_999);
    let ceiling = ivec3(127_999, 1536, 127_999);
    let key = floor.xz() / CHUNK;
    world.load_neighbours(key);
    assert!(world.get(floor).solid());
    assert_eq!(world.get(ceiling), Block::Air);
    assert!(world.edit(floor, Block::Air));
    assert!(world.edit(ceiling, Block::Marble));
    assert!(!world.edit(floor - IVec3::Y, Block::Air));
    assert!(!world.edit(ceiling + IVec3::Y, Block::Marble));
    assert!(!world.edit(ceiling + IVec3::X, Block::Marble));
    assert!(world
        .mesh_cells(key - IVec2::X)
        .contains(&(floor - IVec3::X)));
    assert!(world.edits.keys().all(|k| *k > u32::MAX as u64));
    store
        .save(
            "edge",
            &Save {
                version: 3,
                name: "Граница".into(),
                seed: 317,
                edits: world.edits,
                pose: None,
                slot: blocks::PALETTE.len() - 1,
                creative: false,
                progress: Default::default(),
            },
        )
        .unwrap();
    let save = store.load("edge").unwrap();
    let mut restored = World::new(Landscape::Continent, save.seed, save.edits);
    restored.load_neighbours(key);
    assert_eq!(restored.get(ceiling), Block::Marble);
    assert_eq!(restored.get(floor), Block::Air);
    assert!(restored.mesh_cells(key).contains(&ceiling));
}

#[test]
fn character_stops_at_the_far_map_boundary() {
    let mut world = World::new(Landscape::Continent, 1, Edits::default());
    let cell = ivec3(127_999, 1500, 127_990);
    world.load_neighbours(cell.xz() / CHUNK);
    world.edit(cell, Block::Granite);
    let mut player = Player::spawn(
        &world,
        Some(Pose {
            feet: (cell.as_vec3() + vec3(0.5, 1.001, 0.5)).into(),
            yaw: std::f32::consts::FRAC_PI_2,
            pitch: 0.,
            crouched: false,
        }),
    );
    for _ in 0..40 {
        player.update(
            &world,
            &Motion {
                forward: 1.,
                ..still()
            },
            0.04,
        );
    }
    assert!(player.grounded && player.feet.x > 127_999.5);
    assert!(!player.occupies(cell + ivec3(1, 1, 0)));
}

#[cfg(windows)]
#[test]
fn save_survives_a_brief_windows_reader_lock() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let store = Store(dir.path().into());
    let mut settings = Settings::default();
    store.save_settings(&settings).unwrap();
    let reader = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(dir.path().join("settings.json"))
        .unwrap();
    std::thread::scope(|s| {
        s.spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(40));
            drop(reader);
        });
        settings.volume = 23;
        store.save_settings(&settings).unwrap();
    });
    assert_eq!(store.settings().unwrap().volume, 23);
}

#[test]
fn creative_flight_hovers_descends_and_survives_reopening_the_world() {
    let (world, mut player) = platform();
    let ground = player.feet;
    player.command("  /cm  ");
    player.command("/unknown");
    assert!(player.creative);
    for _ in 0..4 {
        player.update(
            &world,
            &Motion {
                jump: true,
                ..still()
            },
            0.1,
        );
    }
    let high = player.feet.y;
    assert!(high > ground.y + 4.);
    player.update(&world, &still(), 0.1);
    assert_eq!(player.feet.y, high);
    player.update(
        &world,
        &Motion {
            crouch: true,
            ..still()
        },
        0.1,
    );
    assert!(player.feet.y < high && player.feet.y > ground.y);
    let mut session = game::Session::open(
        "flight".into(),
        Save {
            version: 1,
            name: "Полёт".into(),
            seed: 8,
            edits: world.edits,
            pose: Some(player.pose()),
            slot: 0,
            creative: player.creative,
            progress: Default::default(),
        },
    );
    let dir = tempfile::tempdir().unwrap();
    let store = Store(dir.path().into());
    session.save(&store).unwrap();
    session = game::Session::open("flight".into(), store.load("flight").unwrap());
    assert!(session.player.creative);
    assert_eq!(session.player.feet, player.feet);
    session.player.command("/cm");
    for _ in 0..12 {
        session.player.update(&session.world, &still(), 0.1);
    }
    assert!(session.player.grounded && !session.player.creative);
    assert!((session.player.feet.y - ground.y).abs() < 0.01);
}

#[test]
fn older_settings_and_worlds_keep_their_view_distance_and_walking_mode() {
    for (index, blocks) in [48, 72, 104, 168].into_iter().enumerate() {
        let settings: Settings =
            serde_json::from_value(serde_json::json!({"distance":index})).unwrap();
        assert_eq!(settings.distance, blocks);
        assert!(!settings.show_fps);
    }
    let old: Save = serde_json::from_str(
        r#"{"version":3,"name":"Test","seed":1,"edits":{},"pose":null,"slot":0}"#,
    )
    .unwrap();
    assert!(!old.creative);
}

#[test]
fn grass_can_be_picked_replanted_and_removed_with_its_support() {
    let (mut world, player) = platform();
    let p = ivec3(6, 51, 8);
    world.edit(p, Block::Dirt);
    let hit = ray::Hit {
        cell: p,
        normal: IVec3::Y,
    };
    assert_eq!(
        game::edit_target(&mut world, &player, hit, Block::TallGrass),
        Some(p + IVec3::Y)
    );
    assert!(!world.obstructs(p + IVec3::Y));
    let hit = ray::cast(&world, p.as_vec3() + vec3(0.5, 3., 0.5), Vec3::NEG_Y, 4.).unwrap();
    assert_eq!(hit.cell, p + IVec3::Y);
    world.edit(p, Block::Air);
    assert_eq!(world.get(hit.cell), Block::Air);
    assert_eq!(
        serde_json::from_str::<Block>(r#""Driftwood""#).unwrap(),
        Block::Air
    );
}

#[test]
fn swimmer_can_jump_onto_a_bank() {
    let (mut world, mut player) = platform();
    for z in 19..26 {
        for y in 51..=52 {
            world.edit(ivec3(6, y, z), Block::FreshWater);
        }
    }
    for z in 13..19 {
        for y in 51..=53 {
            world.edit(ivec3(6, y, z), Block::Clay);
        }
    }
    player.feet = vec3(6.5, 51.2, 19.5);
    for _ in 0..55 {
        player.update(
            &world,
            &Motion {
                jump: true,
                forward: 1.,
                ..still()
            },
            1. / 60.,
        );
    }
    assert!(
        player.feet.z < 18.7 && player.feet.y >= 54.,
        "feet {:?}",
        player.feet
    );
}

#[test]
fn delete_removes_only_the_selected_save_and_old_controls_gain_crouch() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store(dir.path().into());
    let save = Save {
        version: 3,
        name: "A".into(),
        seed: 0,
        edits: Default::default(),
        pose: None,
        slot: 0,
        creative: false,
        progress: Default::default(),
    };
    store.save("1", &save).unwrap();
    store.save("2", &save).unwrap();
    assert!(store.delete("../settings").is_err());
    store.delete("1").unwrap();
    assert_eq!(store.worlds().unwrap()[0].id, "2");
    assert!(store.load("1").is_err());
    let settings: Settings =
        serde_json::from_str(r#"{"keys":["S","W","A","D","Space","LeftShift"]}"#).unwrap();
    assert_eq!(settings.keys[0], KeyCode::S);
    assert_eq!(settings.keys[6], KeyCode::LeftControl);
    assert_eq!(settings.fps_limit, 120);
}

#[test]
fn mined_items_drop_then_fill_stacks_and_keep_overflow_on_ground() {
    let (world, player) = platform();
    let mut inv = game::inventory::Progress::default();
    assert!(inv.slots.iter().all(|s| s.count == 0));
    let p = player.feet.floor().as_ivec3();
    for _ in 0..67 {
        inv.drop_block(Block::Granite, p);
    }
    assert_eq!(inv.drops.len(), 2);
    assert_eq!(inv.drops[0].stack.count, 64);
    inv.tick(&world, player.feet, 0.04);
    assert_eq!(inv.slots[0].count, 0);
    for _ in 0..28 {
        inv.tick(&world, player.feet, 0.04);
    }
    assert!(inv.drops.is_empty());
    assert_eq!(inv.slots[0].count, 64);
    assert_eq!(inv.slots[1].count, 3);
}
#[test]
fn commands_and_placement_restore_with_world() {
    let mut s = game::Session::open(
        "test".into(),
        Save {
            version: 3,
            name: "Q".into(),
            seed: 42,
            edits: Default::default(),
            pose: None,
            slot: 0,
            creative: false,
            progress: Default::default(),
        },
    );
    assert!(s.command("/tp nan 30 30").contains("Недоступ"));
    s.command("/speed 2.5");
    s.command("/speed -1");
    s.command("/time set night");
    s.command("/cm");
    s.player.toggle_flight();
    assert!(s.player.creative && !s.player.flying);
    assert_eq!(s.player.speed, 2.5);
    s.command("/tp 63800 1300 64100");
    assert_eq!(s.player.feet, vec3(63800., 1300., 64100.));
    let p = s.player.feet.as_ivec3() - IVec3::X;
    s.world.edit(p, Block::Grass);
    s.world.set_facing(p, std::f32::consts::FRAC_PI_2);
    let style = s.world.appearance(p);
    assert_eq!(style % 4, 1);
    s.progress.drop_block(Block::Clay, p);
    let dir = tempfile::tempdir().unwrap();
    let store = Store(dir.path().into());
    let snapshot = s.snapshot();
    let writer = store.clone();
    let job = std::thread::spawn(move || writer.save("test", &snapshot));
    s.world.edit(p, Block::Stone);
    s.world.set_facing(p, 0.);
    s.progress.drops.clear();
    job.join().unwrap().unwrap();
    let loaded = game::Session::open("test".into(), store.load("test").unwrap());
    assert_eq!(loaded.world.get(p), Block::Grass);
    assert_eq!(loaded.world.time, 18000);
    assert_eq!(loaded.world.appearance(p), style);
    assert_eq!(loaded.progress.drops.len(), 1);
    assert_eq!(loaded.player.speed, 2.5);
    assert!(!loaded.player.flying);
}

#[test]
fn stacks_merge_to_sixty_four_and_throw_without_copying_items() {
    use game::inventory::{Progress, Stack};
    let mut progress = Progress::default();
    for (i, count) in [(0, 59), (12, 15)] {
        progress.slots[i] = Stack {
            block: Block::Cobblestone,
            count,
        };
    }
    progress.transfer(12, 0);
    assert_eq!(
        (progress.slots[0].count, progress.slots[12].count),
        (64, 10)
    );
    progress.transfer(12, 36);
    assert_eq!(progress.slots[36].count, 0);
    progress.toss(0, false, Vec3::ZERO);
    progress.toss(12, true, Vec3::ZERO);
    assert_eq!(
        (progress.drops[0].stack.count, progress.drops[1].stack.count),
        (1, 10)
    );
    assert_eq!((progress.slots[0].count, progress.slots[12].count), (63, 0));
}
#[test]
fn diagonal_flight_retains_speed_at_large_world_coordinates() {
    let mut w = World::new(Landscape::Mainland, 710, Edits::default());
    let start = vec3(126000.5, 1460., 126000.5);
    w.load_neighbours(start.xz().as_ivec2() / CHUNK);
    let mut p = Player::spawn(
        &w,
        Some(Pose {
            feet: start.to_array(),
            yaw: 0.,
            pitch: 0.,
            crouched: false,
        }),
    );
    p.command("/cm");
    for _ in 0..480 {
        p.update(
            &w,
            &Motion {
                forward: 1.,
                strafe: 1.,
                ..still()
            },
            1. / 480.,
        );
    }
    let displacement = p.feet - start;
    assert!((displacement.length() - 11.).abs() < 0.025);
    assert!((displacement.x + displacement.z).abs() < 0.01);
}
#[test]
fn thin_knots_leave_empty_space_inside_their_voxel() {
    let (mut w, _) = platform();
    let cell = ivec3(7, 54, 14);
    w.edit(cell, Block::KnotSixth);
    let (lo, hi) = w.detail_bounds(cell, Block::KnotSixth).unwrap();
    assert!((hi.y - lo.y - 1. / 6.).abs() < 0.001);
    let along = |y| ray::cast(&w, vec3(5.5, y, (lo.z + hi.z) * 0.5), Vec3::X, 3.);
    assert!(along(cell.y as f32 + 0.94).is_none());
    assert_eq!(along((lo.y + hi.y) * 0.5).unwrap().cell, cell);
}

#[test]
fn log_axis_follows_the_face_it_was_attached_to() {
    let (mut w, p) = platform();
    let cell = ivec3(8, 53, 20);
    w.edit(cell, Block::Stone);
    for (normal, block) in [
        (IVec3::Y, Block::Log),
        (IVec3::NEG_Y, Block::Log),
        (IVec3::X, Block::LogX),
        (IVec3::NEG_Z, Block::LogZ),
    ] {
        assert_eq!(
            game::edit_target(&mut w, &p, ray::Hit { cell, normal }, Block::Log),
            Some(cell + normal)
        );
        assert_eq!(w.get(cell + normal), block);
        assert_eq!(block.face_tile(normal), Block::Log.tile(1));
    }
}

#[test]
fn daylight_wraps_at_midnight_and_resumes_from_save() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store(dir.path().into());
    let mut s = game::Session::open(
        "time".into(),
        Save {
            version: 4,
            seed: 281,
            name: "Часы".into(),
            edits: Default::default(),
            pose: None,
            slot: 0,
            creative: false,
            progress: Default::default(),
        },
    );
    s.command("/time set 23999");
    for _ in 0..4 {
        s.advance_time(0.025);
    }
    assert_eq!(s.world.time, 1);
    s.save(&store).unwrap();
    assert_eq!(
        game::Session::open("time".into(), store.load("time").unwrap())
            .world
            .time,
        1
    );
}

#[test]
fn malformed_world_does_not_block_the_list() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store(dir.path().into());
    let session = Save {
        version: 7,
        name: "Healthy".into(),
        seed: 42,
        edits: Default::default(),
        pose: None,
        slot: 0,
        creative: false,
        progress: Default::default(),
    };
    store.save("healthy", &session).unwrap();
    let bad = dir.path().join("worlds/broken.json");
    std::fs::write(&bad, "{").unwrap();
    assert_eq!(store.worlds().unwrap()[0].id, "healthy");
    assert_eq!(std::fs::read_to_string(bad).unwrap(), "{");
}

#[test]
fn crouched_pose_reopens_under_a_low_ceiling() {
    let (mut world, mut player) = platform();
    world.edit(ivec3(6, 51, 24), Block::RootHalf);
    world.edit(ivec3(6, 53, 24), Block::Stone);
    player.feet.y = 51.501;
    player.update(
        &world,
        &Motion {
            crouch: true,
            ..still()
        },
        1. / 60.,
    );
    let mut pose = serde_json::to_value(player.pose()).unwrap();
    assert_eq!(pose["crouched"], true);
    for legacy in [false, true] {
        if legacy {
            pose.as_object_mut().unwrap().remove("crouched");
        }
        let restored = Player::spawn(&world, Some(serde_json::from_value(pose.clone()).unwrap()));
        assert_eq!(restored.feet, player.feet);
        assert!(restored.crouched);
    }
}

#[test]
fn legacy_movement_bindings_get_distinct_inventory_and_toss_keys() {
    let s: Settings = serde_json::from_value(serde_json::json!({
        "keys":["E","Q","A","D","Space","LeftShift","LeftControl"]}))
    .unwrap();
    assert_eq!(&s.keys[..2], &[KeyCode::E, KeyCode::Q]);
    assert_eq!(
        s.keys
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        9
    );
}

#[test]
fn creative_flight_keeps_crouch_until_clear_of_ceiling() {
    let (mut world, mut player) = platform();
    world.edit(ivec3(6, 51, 24), Block::RootHalf);
    world.edit(ivec3(6, 53, 24), Block::Stone);
    player.feet.y = 51.501;
    player.update(
        &world,
        &Motion {
            crouch: true,
            ..still()
        },
        1. / 60.,
    );
    player.command("/cm");
    player.update(&world, &still(), 1. / 60.);
    assert!(player.crouched);
    world.edit(ivec3(6, 53, 24), Block::Air);
    player.update(&world, &still(), 1. / 60.);
    assert!(!player.crouched);
}

#[test]
fn opened_channel_flows_across_chunks_and_drains_behind_a_dam() {
    let mut world = World::new(Landscape::Classic, 8, Default::default());
    world.load(ivec2(0, 1));
    world.load(ivec2(1, 1));
    // A sealed trough crossing x=16 with a one-block drop beyond x=18.
    let p = |x, y| ivec3(x, y, 24);
    for x in 12..=23 {
        let floor = if x < 19 { 49 } else { 48 };
        world.edit(p(x, floor), Block::Stone);
        for y in floor + 1..=52 {
            world.edit(
                p(x, y),
                if x == 12 || x == 23 {
                    Block::Stone
                } else {
                    Block::Air
                },
            );
            for side in [IVec3::Z, IVec3::NEG_Z] {
                world.edit(p(x, y) + side, Block::Stone);
            }
        }
    }
    world.edit(p(15, 50), Block::Stone);
    world.edit(p(13, 50), Block::FreshWater);
    let settle = |w: &mut World| {
        for _ in 0..80 {
            w.step_water(0.1);
        }
    };
    settle(&mut world);
    assert_eq!(world.water_level(p(16, 50)), 0);
    world.edit(p(15, 50), Block::Air);
    settle(&mut world);
    assert_eq!(world.water_level(p(16, 50)), 5);
    assert!(world.water_profile(p(16, 50)).1.x > 0.9);
    assert!(world.water_level(p(20, 49)) > 0);
    assert_eq!(world.water_level(p(16, 51)), 0);
    let levels = world.flow_levels.clone();
    let mut restored = World::new(Landscape::Classic, 8, world.edits.clone());
    restored.flow_levels = levels;
    restored.load(ivec2(1, 1));
    settle(&mut restored);
    assert_eq!(restored.water_level(p(16, 50)), 5);
    restored.load(ivec2(0, 1));
    restored.edit(p(15, 50), Block::Stone);
    settle(&mut restored);
    for x in 16..23 {
        for y in 49..=50 {
            assert_eq!(restored.water_level(p(x, y)), 0);
        }
    }
    assert_eq!(restored.water_level(p(13, 50)), 8);
}
