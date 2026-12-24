// SPDX-License-Identifier: GPL-3.0-or-later
//! The catch-up nitro in a run: AV1 on BELTANE, stepped as the game steps it (the nitro, then the
//! car's tick). Needs the game data (`OPEN_POD_DATA_DIR`); skipped without it.

use open_pod_data::{DirSource, GameData, locate_data_dir};
use open_pod_formats::AssetVariant;
use open_pod_nitro::{BoostTuning, CatchUpBoost, Push};
use open_pod_physics::damage::{PIECE_HIT_POINTS, Piece, ZONES};
use open_pod_physics::{
    Car, CollisionWorld, DamageMode, Difficulty, Input, Setup, TICK_DT, box_extents,
};

/// Ticks of the run after the start: 4 s, along the straight after the grid (driven straight on,
/// a longer run ends against the first bend's wall).
const RUN: u32 = 240;

fn beltane() -> Option<(Car, CollisionWorld)> {
    let root = locate_data_dir(None)?;
    let data = GameData::new(DirSource::new(root));
    let cars = data.cars(AssetVariant::Voodoo).ok()?;
    let entry = cars.iter().find(|c| c.id == "AV1")?;
    let loaded = data.load_car(entry).expect("car");
    let tracks = data.tracks(AssetVariant::Voodoo).ok()?;
    let entry = tracks.iter().find(|t| t.id == "BELTANE")?;
    let track = data.load_track(entry).expect("track");
    let world = CollisionWorld::from_track(&track, Difficulty::Normal);
    let mut car = Car::new(
        &loaded.params,
        &loaded.motor_curve,
        box_extents(&loaded.models),
    );
    car.apply_setup(&Setup::generate(
        &loaded.params,
        &loaded.settings,
        Difficulty::Normal,
    ));
    let grid = &track.forward.grid[0];
    car.place(grid.position, grid.forward, &world);
    for _ in 0..240 {
        car.tick(Input::BRAKE, &world, TICK_DT);
    }
    Some((car, world))
}

/// Full throttle for `RUN` ticks, the nitro key held throughout; gives the distance covered and
/// the ticks boosted.
fn drive(mut car: Car, world: &CollisionWorld, nitro: Option<&mut CatchUpBoost>) -> (f32, u32) {
    let from = car.pos;
    let mut boosted = 0;
    let mut nitro = nitro;
    for _ in 0..RUN {
        let push = match nitro.as_deref_mut() {
            Some(nitro) => nitro.step(true, &car.damage),
            None => Push::default(),
        };
        push.apply(&mut car);
        if push.boosting() {
            boosted += 1;
        }
        car.tick(Input::ACCELERATE, world, TICK_DT);
    }
    ((car.pos - from).length().to_f32(), boosted)
}

#[test]
fn the_nitro_charges_fires_and_gains_ground() {
    let Some((mut car, world)) = beltane() else {
        eprintln!("no game data: skipped");
        return;
    };
    // A third of the way damaged, local damage: past a 10 % threshold.
    car.damage.mode = DamageMode::Local;
    car.damage.pieces = [Piece {
        state: 1,
        hit_points: PIECE_HIT_POINTS,
    }; ZONES];

    // A short charge, for the boost to fire on the straight.
    let tuning = BoostTuning {
        charge_seconds: 1.0,
        damage_threshold: 10,
        ..BoostTuning::default()
    };
    let top = car.geared_top_speed().expect("gears");
    let mut nitro = CatchUpBoost::new(&tuning, top, car.damage.mode);
    let full = nitro.ticks_to_full();
    eprintln!(
        "AV1 Normal: geared top {:.0} km/h, full charge in {full} ticks",
        top * 3.6
    );

    let (plain, _) = drive(car.clone(), &world, None);
    let (with, boosted) = drive(car.clone(), &world, Some(&mut nitro));
    eprintln!("4 s: {plain:.1} m without, {with:.1} m with the nitro ({boosted} ticks boosted)");
    assert!(boosted > 0, "the nitro must fire within 4 s");
    assert!(with > plain, "{with} m against {plain} m");

    // An intact car never charges: the same run as without the nitro.
    let mut intact = car.clone();
    intact.damage.pieces = [Piece {
        state: 0,
        hit_points: PIECE_HIT_POINTS,
    }; ZONES];
    let mut idle = CatchUpBoost::new(&tuning, top, DamageMode::Local);
    let (still, never) = drive(intact.clone(), &world, Some(&mut idle));
    let (reference, _) = drive(intact, &world, None);
    assert_eq!(never, 0);
    assert_eq!(still.to_bits(), reference.to_bits());
}

/// A test pack for the route's page 3, made as `nitro-pack reference` makes it, gives an HD atlas
/// twice the game's, with that page smooth and relieved and the others the game's.
#[test]
fn a_test_pack_replaces_a_route_page() {
    use open_pod_mesh::{RgbaImage, TextureAtlas};
    use open_pod_nitro::png_io::write_png;
    use open_pod_nitro::texture_pack::{
        FLAT_NORMAL, Manifest, PageEntry, TexturePack, normals_from_brightness, smooth_enlarge,
    };

    let Some(root) = locate_data_dir(None) else {
        eprintln!("no game data: skipped");
        return;
    };
    let data = GameData::new(DirSource::new(root));
    let tracks = data.tracks(AssetVariant::Voodoo).expect("tracks");
    let entry = tracks.iter().find(|t| t.id == "BELTANE").expect("BELTANE");
    let track = data.load_track(entry).expect("track");
    let chapter = &track.route.texture_name;
    let atlas = TextureAtlas::from_chapter(Some(&track.route.textures));
    let size = atlas.image().width();
    let mut page = RgbaImage::filled(size, size, [0; 4]);
    for y in 0..size {
        for (x, pixel) in page.row_mut(y).iter_mut().enumerate() {
            *pixel = atlas.image().get(x, 3 * size + y);
        }
    }

    let dir = std::env::temp_dir().join("open-pod-nitro-beltane-pack");
    let _ = std::fs::remove_dir_all(&dir);
    let color = smooth_enlarge(&page, 2);
    write_png(&dir.join("03.png"), &color).unwrap();
    write_png(&dir.join("03_n.png"), &normals_from_brightness(&color, 2.0)).unwrap();
    let manifest = Manifest {
        name: "test".to_owned(),
        scale: 2,
        pages: vec![PageEntry {
            chapter: chapter.to_lowercase(),
            page: 3,
            color: Some("03.png".into()),
            normal: Some("03_n.png".into()),
            scale: None,
            roughness: None,
            hash: None,
        }],
        pictures: Vec::new(),
        glyph_pages: Vec::new(),
        skies: Vec::new(),
        panoramas: Vec::new(),
    };
    let pack = TexturePack::new(&dir, manifest).unwrap();
    let hd = pack
        .hd_atlas(chapter, &atlas)
        .unwrap()
        .expect("page 3 replaced");
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(hd.replaced, vec![3]);
    assert_eq!(hd.color.width(), 2 * size);
    assert_eq!(hd.color.height(), 2 * atlas.image().height());
    let hd_size = 2 * size;
    // Page 3 is the pack's, page 2 the game's enlarged, its normals flat.
    assert_eq!(hd.color.get(10, 3 * hd_size + 10), color.get(10, 10));
    assert_eq!(
        hd.color.get(10, 2 * hd_size + 10),
        atlas.image().get(5, 2 * size + 5)
    );
    assert_eq!(hd.normal.get(10, 2 * hd_size + 10), FLAT_NORMAL);
    assert!((0..hd_size).any(|x| hd.normal.get(x, 3 * hd_size + 100) != FLAT_NORMAL));
}

/// The flame comes out at the back of the car, low, and blows backward; while the car drives,
/// the flame keeps up with it and the smoke falls behind.
#[test]
fn the_exhaust_is_behind_the_car_and_its_flame_follows() {
    use open_pod_nitro::{Emitter, Particles, exhaust};
    let Some((mut car, world)) = beltane() else {
        eprintln!("no game data: skipped");
        return;
    };
    let [forward, _, up] = car.rot.map(open_pod_math::FixedVec3::to_f32_array);
    let dot = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
    let centre = car.pos.to_f32_array();
    let (at, blow) = exhaust(&car);
    let offset: [f32; 3] = std::array::from_fn(|i| at[i] - centre[i]);
    assert!(dot(offset, forward) < -0.5, "behind: {offset:?}");
    assert!(dot(offset, up).abs() < 1.5, "near the chassis: {offset:?}");
    assert!(dot(blow, forward) < -0.99);

    let mut particles = Particles::new();
    let mut emitter = Emitter::nitro();
    for _ in 0..60 {
        car.tick(Input::ACCELERATE, &world, TICK_DT);
        let (at, blow) = exhaust(&car);
        emitter.emit(&mut particles, at, blow);
        particles.step();
    }
    let (at, _) = exhaust(&car);
    let behind = |sprite: &open_pod_nitro::Sprite| {
        -dot(std::array::from_fn(|i| sprite.pos[i] - at[i]), forward)
    };
    let flame = particles
        .sprites(0.0)
        .filter(|s| s.blend == open_pod_nitro::Blend::Additive)
        .map(|s| behind(&s))
        .fold(f32::MIN, f32::max);
    let smoke = particles
        .sprites(0.0)
        .filter(|s| s.blend == open_pod_nitro::Blend::Alpha)
        .map(|s| behind(&s))
        .fold(f32::MIN, f32::max);
    eprintln!("flame reaches {flame:.1} units behind, smoke {smoke:.1}");
    assert!(flame > 0.0 && flame < 6.0, "{flame}");
    assert!(smoke > flame, "{smoke} {flame}");
}

/// One chapter name per atlas of the track's scene, the route's first: a pack's chapter finds
/// its atlas.
#[test]
fn every_track_atlas_has_its_chapter() {
    use open_pod_mesh::TrackScene;
    use open_pod_mesh::light::RenderProfile;
    let Some(root) = locate_data_dir(None) else {
        eprintln!("no game data: skipped");
        return;
    };
    let data = GameData::new(DirSource::new(root));
    let tracks = data.tracks(AssetVariant::Voodoo).expect("tracks");
    let entry = tracks.iter().find(|t| t.id == "BELTANE").expect("BELTANE");
    let track = data.load_track(entry).expect("track");
    let chapters = open_pod_nitro::track_atlas_chapters(&track);
    let scene = TrackScene::from_track(&track, RenderProfile::Glide);
    assert_eq!(chapters.len(), scene.atlases.len());
    assert_eq!(chapters[0], track.route.texture_name);
    eprintln!("{chapters:?}");
}
