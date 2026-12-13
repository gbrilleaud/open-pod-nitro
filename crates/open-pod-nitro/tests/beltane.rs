// SPDX-License-Identifier: GPL-3.0-or-later
//! The catch-up nitro in a run: AV1 on BELTANE, stepped as the game steps it (the nitro, then the
//! car's tick). Needs the game data (`OPEN_POD_DATA_DIR`); skipped without it.

use open_pod_data::{DirSource, GameData, locate_data_dir};
use open_pod_formats::AssetVariant;
use open_pod_nitro::{BoostTuning, CatchUpBoost};
use open_pod_physics::damage::{DamageMode, PIECE_HIT_POINTS, Piece, ZONES};
use open_pod_physics::{Car, CollisionWorld, Difficulty, Input, Setup, TICK_DT, box_extents};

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
        car.tick(Input(Input::BRAKE), &world, TICK_DT);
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
        car.drive_boost = match nitro.as_deref_mut() {
            Some(nitro) => nitro.step(true, &car.damage),
            None => open_pod_math::Fixed::ZERO,
        };
        if car.drive_boost.raw() > 0 {
            boosted += 1;
        }
        car.tick(Input(Input::ACCELERATE), world, TICK_DT);
    }
    ((car.pos - from).length().to_f32(), boosted)
}

#[test]
fn the_nitro_charges_fires_and_gains_ground() {
    let Some((mut car, world)) = beltane() else {
        eprintln!("no game data: skipped");
        return;
    };
    // A third of the way damaged, local damage: past the default 10 % threshold.
    car.damage.mode = DamageMode::Local;
    car.damage.pieces = [Piece {
        state: 1,
        hit_points: PIECE_HIT_POINTS,
    }; ZONES];

    // A short charge, for the boost to fire on the straight.
    let tuning = BoostTuning {
        charge_seconds: 1.0,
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
