//! Repeatable render and chunk-streaming route, isolated from player saves.
use crate::{
    player::{avatar::Avatar, Player},
    render::{mesh::Terrain, Renderer, View},
    settings::{Aa, Settings, Upscale},
    textures,
    world::{Landscape, World, CHUNK},
};
use macroquad::prelude::*;
use std::time::Instant;
pub async fn run() {
    let mut renderer = Renderer::new();
    renderer.prepare();
    if !crate::render::gpu::active() {
        eprintln!("Benchmark aborted: GPU backend unavailable");
        return;
    }
    let args: Vec<_> = std::env::args().collect();
    let profiling = args.iter().any(|s| s == "--profile");
    renderer.profile(profiling);
    let option = |name| {
        args.windows(2)
            .find(|a| a[0] == name)
            .map(|a| a[1].as_str())
    };
    let aa = match option("--aa") {
        Some("taa") => Aa::Taa,
        Some("smaa") => Aa::Smaa,
        Some("msaa") => Aa::Msaa,
        _ => Aa::Off,
    };
    let s = Settings {
        distance: option("--distance")
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(104)
            .clamp(48, 10000),
        fps_limit: option("--fps-limit")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        shadow_distance: option("--shadow-distance")
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(512)
            .clamp(
                crate::settings::SHADOW_RANGE.0,
                crate::settings::SHADOW_RANGE.1,
            ),
        anisotropy: 16,
        aa,
        dof: args.iter().any(|v| v == "--dof"),
        motion_blur: option("--motion-blur")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0),
        upscale: if args.iter().any(|v| v == "--fsr2") {
            Upscale::Fsr2
        } else if args.iter().any(|v| v == "--fsr3") {
            Upscale::Fsr3
        } else if args.iter().any(|v| v == "--fsr") {
            Upscale::Fsr
        } else {
            Upscale::Native
        },
        ..Settings::default()
    };
    let crossing = option("--crossing");
    let seed = if crossing.is_some() {
        // Choose low terrain so the comparison is lit by direct sunlight.
        (0..256)
            .min_by_key(|&seed| {
                let world = World::new(Landscape::Mainland, seed, Default::default());
                [-24, 0, 24]
                    .iter()
                    .flat_map(|dx| {
                        [-24, 0, 24].map(|dz| world.overview(ivec2(63707 + dx, 64480 + dz)).0)
                    })
                    .max()
            })
            .unwrap()
    } else {
        41729
    };
    let mut world = World::new(Landscape::Mainland, seed, Default::default());
    let spawn = world.start_column();
    world.load_neighbours(spawn / CHUNK);
    let mut player = Player::spawn(&world, None);
    let wall = args.iter().any(|arg| arg == "--occlusion-wall");
    let wall_eye = vec3(
        spawn.x as f32 + 0.5,
        world.overview(spawn).0 as f32 + 8.,
        spawn.y as f32 + 0.5,
    );
    if wall {
        let center = wall_eye.floor().as_ivec3() - IVec3::Z * 8;
        for x in -17..=17 {
            let column = center + IVec3::X * x;
            world.load(column.xz() / CHUNK);
            for y in -12..=12 {
                world.edit(column + IVec3::Y * y, crate::blocks::Block::Stone);
            }
        }
    }
    if crossing.is_some() {
        let centre = ivec2(63707, 64480);
        world.load_neighbours(centre / CHUNK);
        // A flat clay receiver and a stone canopy cast an identifiable shadow on both sides.
        // This transient fixture never opens a player save.
        for dz in -2..=2 {
            for dx in -2..=2 {
                world.load(centre / CHUNK + ivec2(dx, dz));
            }
        }
        for z in -32..=5 {
            for x in -30..=18 {
                let at = ivec3(centre.x + x, 18, centre.y + z);
                world.edit(at, crate::blocks::Block::Clay);
                let top = (world.overview(at.xz()).0 + 24 - at.y).max(22);
                for y in 1..=top {
                    let solid = y == 7 && (-17..=-12).contains(&z) && (-6..=-1).contains(&x);
                    world.edit(
                        at + IVec3::Y * y,
                        if solid {
                            crate::blocks::Block::Stone
                        } else {
                            crate::blocks::Block::Air
                        },
                    );
                }
            }
        }
    }
    let forest = args.iter().any(|a| a == "--forest");
    let mut base = player.feet;
    if forest {
        let mut best = (0, spawn);
        for dz in -10..=10 {
            for dx in -10..=10 {
                let p = spawn + ivec2(dx, dz) * 96;
                let trees = (-2..=2)
                    .flat_map(|gz| (-2..=2).map(move |gx| (gx, gz)))
                    .filter(|(gx, gz)| world.tree_anchor(p.x / 8 + gx, p.y / 8 + gz).is_some())
                    .count();
                if trees > best.0 {
                    best = (trees, p);
                }
            }
        }
        base.x = best.1.x as f32 + 0.5;
        base.z = best.1.y as f32 + 0.5;
        eprintln!(
            "Forest route: {} occupied tree anchors of 25, start {:?}",
            best.0, best.1
        );
    }
    let rapids = args.iter().any(|a| a == "--rapids");
    let river = (rapids || args.iter().any(|a| a == "--river")).then(|| {
        if rapids {
            for r in 1i32..=384 {
                for i in -r..=r {
                    for offset in [ivec2(r, i), ivec2(-r, i), ivec2(i, r), ivec2(i, -r)] {
                        let p = spawn + offset;
                        let (level, block) = world.overview(p);
                        if block != crate::blocks::Block::FreshWater {
                            continue;
                        }
                        let mut descent = IVec2::ZERO;
                        for step in [IVec2::X, IVec2::Y, IVec2::NEG_X, IVec2::NEG_Y] {
                            if world.overview(p + step) == (level - 1, block) {
                                descent += step;
                            }
                        }
                        if descent.x != 0 && descent.y != 0 {
                            eprintln!(
                                "Diagonal rapid at {p:?}, level {level}, descent {descent:?}"
                            );
                            return (
                                p.as_vec2() + Vec2::splat(0.5),
                                descent.as_vec2().normalize(),
                            );
                        }
                    }
                }
            }
            panic!("missing diagonal rapid");
        }
        let water = (-48..=48)
            .flat_map(|z| (-48..=48).map(move |x| ivec2(x, z)))
            .map(|d| spawn + d)
            .filter(|p| world.overview(*p).1 == crate::blocks::Block::FreshWater)
            .min_by_key(|p| (*p - spawn).length_squared())
            .expect("river near benchmark spawn");
        let dir = world
            .overview_water_profile(water)
            .1
            .try_normalize()
            .unwrap_or(Vec2::Y);
        eprintln!("River route: start {:?}, direction {:?}", water, dir);
        (water.as_vec2() + Vec2::splat(0.5), dir)
    });
    let mut terrain = Terrain::new(&world);
    terrain.configure(&mut world, &s);
    let atlas = textures::terrain();
    let basis = world.start_basis();
    let mut pacing = crate::FramePacer::default();
    let mut times = Vec::new();
    let mut profile = Vec::new();
    let start_time = option("--start-time")
        .and_then(|v| v.parse::<u16>().ok())
        .unwrap_or(6000)
        % 24000;
    let mut frame = -1;
    let series = option("--steady-series");
    while frame < 360 {
        let started = Instant::now();
        let tick = if series.is_some() {
            0.
        } else {
            frame.max(0) as f32
        };
        let off = basis * vec2((tick * 0.012).sin() * 13., -tick * 0.28);
        let xz = base.xz() + off;
        player.feet = vec3(
            xz.x,
            world.overview(xz.as_ivec2()).0 as f32 + 1.05 + (tick / 360.) * 14.,
            xz.y,
        );
        if forest {
            player.feet.y = world.overview(xz.as_ivec2()).0 as f32 + 2.;
        }
        if forest {
            let mut best = f32::MAX;
            for dz in -3..=3 {
                for dx in -3..=3 {
                    let q = xz.as_ivec2() + ivec2(dx, dz);
                    let y = world.overview(q).0 + 1;
                    let foot = ivec3(q.x, y, q.y);
                    let score = (dx * dx + dz * dz) as f32;
                    if score < best && !(0..3).any(|dy| world.get(foot + IVec3::Y * dy).solid()) {
                        best = score;
                        player.feet = foot.as_vec3() + vec3(0.5, 0.03, 0.5);
                    }
                }
            }
        }
        let d = basis * vec2(0.38, -0.92);
        let forward = if crossing.is_some() {
            player.feet = vec3(63707.5, 19.01, if frame < 0 { 64479.99 } else { 64480.01 });
            vec3(0., -0.19, -1.).normalize()
        } else {
            vec3(d.x, -0.19, d.y).normalize()
        };
        let (eye, forward) = if wall {
            (wall_eye, -Vec3::Z)
        } else if let Some((start, dir)) = river {
            if rapids {
                let y = world.overview(start.as_ivec2()).0 as f32;
                let side = vec2(-dir.y, dir.x);
                let q = start - dir * 3.5 + side * (1.8 + (tick * 0.016).sin());
                (
                    vec3(q.x, y + 3.8, q.y),
                    vec3(dir.x, -0.82, dir.y).normalize(),
                )
            } else {
                let q = start + dir * tick * 0.16;
                let y = world.overview(q.as_ivec2()).0 as f32;
                (
                    vec3(q.x, y + 4.0, q.y),
                    vec3(dir.x, -0.16, dir.y).normalize(),
                )
            }
        } else if let Some(height) = option("--altitude").and_then(|v| v.parse::<f32>().ok()) {
            (
                vec3(player.feet.x, height, player.feet.z),
                vec3(d.x, -0.9, d.y).normalize(),
            )
        } else {
            (player.eye(), forward)
        };
        if let Some(time) = option("--time").and_then(|v| v.parse::<u16>().ok()) {
            world.time = time % 24000;
        } else {
            // Advance daylight on the repeatable 60 Hz route, including shadow rebuilds.
            world.time = (start_time + (tick / 3.) as u16) % 24000;
            world.clock_fraction = (tick / 3.).fract();
        }

        let pre = started.elapsed().as_secs_f32() * 1000.;
        terrain.stream(&mut world, eye, s.distance, &atlas);
        let stream = started.elapsed().as_secs_f32() * 1000. - pre;
        let model = Avatar::new(&player, tick * 0.12, 0.6, false);
        renderer.profile(profiling || frame >= 352);
        renderer.scene(
            (&terrain, &world),
            View {
                eye,
                forward,
                fov: 72.,
                distance: s.distance as f32,
            },
            None,
            Some(&model),
            &s,
        );
        if let Some(prefix) = series {
            if (48..56).contains(&frame) {
                get_screen_data().export_png(&format!("{prefix}-{frame}.png"));
                if frame == 55 {
                    return;
                }
            }
        } else if let Some(prefix) = crossing {
            if terrain.settled() {
                get_screen_data().export_png(&format!(
                    "{prefix}-{}.png",
                    if frame < 0 { "before" } else { "after" }
                ));
                if frame >= 0 {
                    return;
                }
            }
        }
        if frame == -1 && terrain.settled() {
            if let Some(file) = option("--capture") {
                get_screen_data().export_png(file);
            }
        }
        let render = started.elapsed().as_secs_f32() * 1000. - pre - stream;
        next_frame().await;
        pacing.wait(started, s.fps_limit);
        let now = Instant::now();
        if frame >= 0 || terrain.settled() {
            if frame >= 0 {
                profile.push((
                    started.elapsed().as_secs_f32() * 1000.,
                    pre,
                    stream,
                    render,
                    frame,
                ));
            }
            times.push(now);
            frame += 1;
        }
    }
    let mut ms: Vec<_> = times
        .windows(2)
        .map(|w| (w[1] - w[0]).as_secs_f64() * 1000.)
        .collect();
    if profiling {
        if let Some(passes) = renderer.pass_times() {
            for (label, ms) in passes {
                eprintln!("GPU OpenGL · {label} {ms:.2} ms");
            }
        }
        if let Some(ms) = renderer.upscale_ms() {
            eprintln!("FSR / DLSS bridge on render thread {ms:.2} ms");
        }
        profile.sort_by(|a, b| b.0.total_cmp(&a.0));
        eprintln!(
            "Slow frames (total, route, streaming, render, frame): {:?}",
            &profile[..6]
        );
    }
    ms.sort_by(f64::total_cmp);
    let mean = ms.iter().sum::<f64>() / ms.len() as f64;
    eprintln!(
        "{}x{} distance={} {:?} {:?}: mean {:0.1} FPS, p99 {:0.2} ms, max {:0.2} ms; {}",
        screen_width(),
        screen_height(),
        s.distance,
        renderer.presented().0,
        renderer.presented().1,
        1000. / mean,
        ms[ms.len() * 99 / 100],
        ms.last().unwrap(),
        renderer.diagnostics().join(" / ")
    );
}
