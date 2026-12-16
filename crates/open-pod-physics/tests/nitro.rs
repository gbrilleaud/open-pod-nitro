// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: the catch-up nitro's hooks in the physics (`Car::drive_boost`,
//! `Car::geared_top_speed`): on a flat road with made-up car values, without the game data, and
//! AV1 on BELTANE with the game data (`OPEN_POD_DATA_DIR`; skipped without it).

use open_pod_data::{DirSource, GameData, locate_data_dir};
use open_pod_formats::AssetVariant;
use open_pod_formats::car::CarSettings;
use open_pod_math::{Fixed, FixedVec3};
use open_pod_physics::{
    Car, CollisionWorld, Difficulty, Face, FaceShape, Input, Sector, Setup, TICK_DT, box_extents,
};

/// Ticks of full throttle: 3 s.
const TICKS: u32 = 180;

/// A car on the flat road, set up with `speed`, after `TICKS` at full throttle with `boost`.
fn run(boost: Fixed, speed: i32) -> Car {
    let world = flat_world();
    let params = test_params();
    let mut car = Car::new(
        &params,
        &[Fixed::from_int(40); 64],
        FixedVec3::from_raw(0x2_0000, 0x1_0000, 0x8000),
    );
    let settings = CarSettings {
        accelerate: 60,
        brakes: 60,
        grip: 60,
        handling: 60,
        speed,
    };
    car.apply_setup(&Setup::generate(&params, &settings, Difficulty::Hard));
    car.place(
        FixedVec3::new(Fixed::ZERO, Fixed::ZERO, Fixed::ONE),
        FixedVec3::new(Fixed::ONE, Fixed::ZERO, Fixed::ZERO),
        &world,
    );
    for _ in 0..TICKS {
        car.drive_boost = boost;
        car.tick(Input(Input::ACCELERATE), &world, TICK_DT);
    }
    car
}

#[test]
fn no_boost_is_the_original_tick() {
    // A zero boost is the default: the same state as a car whose field was never touched.
    let world = flat_world();
    let params = test_params();
    let extents = FixedVec3::from_raw(0x2_0000, 0x1_0000, 0x8000);
    let mut plain = Car::new(&params, &[Fixed::from_int(40); 64], extents);
    assert_eq!(plain.drive_boost, Fixed::ZERO);
    let mut zeroed = plain.clone();
    for car in [&mut plain, &mut zeroed] {
        car.place(
            FixedVec3::new(Fixed::ZERO, Fixed::ZERO, Fixed::ONE),
            FixedVec3::new(Fixed::ONE, Fixed::ZERO, Fixed::ZERO),
            &world,
        );
    }
    for _ in 0..TICKS {
        zeroed.drive_boost = Fixed::ZERO;
        plain.tick(Input(Input::ACCELERATE), &world, TICK_DT);
        zeroed.tick(Input(Input::ACCELERATE), &world, TICK_DT);
    }
    assert_eq!(format!("{plain:?}"), format!("{zeroed:?}"));
}

#[test]
fn the_geared_top_speed_follows_the_speed_setting() {
    // The setup's sixth gear: radius · 2250 / top, top = 150 + speed / 2 on Hard; the engine's
    // limit is 1000 rad/s, so the geared top speed is 1000 · top / 2250 m/s.
    for speed in [0, 100, 200] {
        let car = run(Fixed::ZERO, speed);
        let top = f64::from(150 + speed / 2);
        let expected = 1000.0 * top / 2250.0;
        let geared = car.geared_top_speed().expect("a setup's gears");
        assert!(
            (geared - expected).abs() / expected < 0.01,
            "speed {speed}: {geared} m/s, expected {expected}"
        );
    }
}

/// AV1 on BELTANE's grid, set up on Normal and settled, as `driving.rs` starts.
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

#[test]
fn a_boost_drives_the_car_faster_on_beltane() {
    let Some((start, world)) = beltane() else {
        eprintln!("no game data: skipped");
        return;
    };
    let forward = |boost: Fixed| {
        let mut car = start.clone();
        for _ in 0..TICKS {
            car.drive_boost = boost;
            car.tick(Input(Input::ACCELERATE), &world, TICK_DT);
        }
        car.rot[0].dot(car.vel).to_f32() * 3.6
    };
    let plain = forward(Fixed::ZERO);
    let boosted = forward(Fixed::from_raw(0x8000));
    eprintln!("after 3 s: {plain:.1} km/h, with +50 % drive {boosted:.1} km/h");
    assert!(plain > 50.0, "{plain} km/h");
    assert!(boosted > plain + 1.0, "{boosted} km/h against {plain}");
}

/// AV1's speed along its nose on BELTANE, km/h, after `TICKS` at full throttle with a push of
/// `thrust` m/s² throughout and a kick of `kick` m/s on the first tick; with the geared top
/// speed. None without the game data.
fn pushed(thrust: Fixed, kick: Fixed, ticks: u32) -> Option<(f32, f64)> {
    let (mut car, world) = beltane()?;
    let top = car.geared_top_speed().expect("gears") * 3.6;
    for tick in 0..ticks {
        car.thrust_boost = thrust;
        car.kick_boost = if tick == 0 { kick } else { Fixed::ZERO };
        car.tick(Input(Input::ACCELERATE), &world, TICK_DT);
    }
    Some(((car.rot[0].dot(car.vel).to_f32() * 3.6), top))
}

#[test]
fn the_push_adds_its_speed_on_beltane() {
    let Some((plain, _)) = pushed(Fixed::ZERO, Fixed::ZERO, TICKS) else {
        eprintln!("no game data: skipped");
        return;
    };
    // 5 m/s² for 3 s would be 54 km/h more; from the start the engine already takes most of the
    // tyres' grip, so the push mostly spins the wheels: a little more speed, not much.
    let (boosted, _) = pushed(Fixed::from_int(5), Fixed::ZERO, TICKS).expect("data");
    eprintln!("after 3 s: {plain:.1} km/h, pushed {boosted:.1} km/h");
    assert!(boosted > plain + 10.0, "{boosted} km/h against {plain}");
    // From 6 s on, fast, the engine gives less and the push more.
    let (plain, _) = pushed(Fixed::ZERO, Fixed::ZERO, 2 * TICKS).expect("data");
    let (boosted, _) = pushed(Fixed::from_int(5), Fixed::ZERO, 2 * TICKS).expect("data");
    eprintln!("after 6 s: {plain:.1} km/h, pushed {boosted:.1} km/h");
    assert!(boosted > plain + 30.0, "{boosted} km/h against {plain}");
}

#[test]
fn the_kick_adds_its_speed_at_once_on_beltane() {
    let Some((plain, _)) = pushed(Fixed::ZERO, Fixed::ZERO, 2) else {
        eprintln!("no game data: skipped");
        return;
    };
    // 5 m/s is 18 km/h; the tyres take a little back.
    let (kicked, _) = pushed(Fixed::ZERO, Fixed::from_int(5), 2).expect("data");
    eprintln!("two ticks: {plain:.1} km/h, kicked {kicked:.1} km/h");
    assert!(kicked > plain + 14.0, "{kicked} km/h against {plain}");
}

#[test]
fn the_push_takes_the_car_past_its_top_speed_on_beltane() {
    // 12 m/s² for 6 s: far past what the engine alone gives at the geared top speed.
    let Some((boosted, top)) = pushed(Fixed::from_int(12), Fixed::ZERO, 2 * TICKS) else {
        eprintln!("no game data: skipped");
        return;
    };
    eprintln!("after 6 s pushed: {boosted:.1} km/h, geared top speed {top:.1} km/h");
    assert!(f64::from(boosted) > top, "{boosted} km/h against {top}");
}

/// A flat road, enough for the car to stand and drive on.
fn flat_world() -> CollisionWorld {
    let f = Fixed::from_int;
    let (near, far) = (-1000, 1000);
    let corner = |x, y| FixedVec3::new(f(x), f(y), Fixed::ZERO);
    let up = FixedVec3::new(Fixed::ZERO, Fixed::ZERO, Fixed::ONE);
    CollisionWorld {
        sectors: vec![Sector {
            vertices: vec![
                corner(near, far),
                corner(near, near),
                corner(far, near),
                corner(far, far),
            ],
            faces: vec![Face {
                normal: up,
                shape: FaceShape::Quad([0, 1, 2, 3], [up, up]),
                visible: true,
                road: true,
                wall: false,
                terrain: 0,
            }],
            quads: 1,
            bbox_min: FixedVec3::new(f(near), f(near), f(-10)),
            bbox_max: FixedVec3::new(f(far), f(far), f(100)),
            visible: Some(Vec::new()),
        }],
        graph: None,
        beacons: Vec::new(),
        repair_zones: Vec::new(),
        repair_time: Fixed::ZERO,
    }
}

fn test_params() -> open_pod_formats::car::CarParams {
    let mut raw = [0u8; open_pod_formats::car::CAR_PARAMS_SIZE];
    raw[0x44B] = 6; // six forward gears, as the setup gives
    raw[0x54C] = 1; // four-wheel drive
    let mut put = |offset: usize, value: i32| {
        raw[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    };
    // Wheels at the corners of a 2 × 1 box, the chassis point in the middle.
    for (part, (x, y)) in [(1, -1), (-1, -1), (1, 1), (-1, 1), (0, 0)]
        .into_iter()
        .enumerate()
    {
        let base = part * 0xD8;
        put(base + 0x40, 100 << 16);
        put(base + 0x48, x << 16);
        put(base + 0x4C, y << 16);
        put(base + 0x54, 0x8000);
        put(base + 0x94, 3 << 16);
        put(base + 0x98, 3 << 16);
        put(base + 0xAC, 0xE000);
        put(base + 0xB0, 0x1000);
        put(base + 0xB8, 0x8000);
        put(base + 0xBC, -0x8000);
    }
    put(0x44C + 4, 10 << 16);
    put(0x44C + 8 * 4, -(10 << 16));
    put(0x484, 0x8000);
    put(0x488, 0x4000);
    put(0x48C, 2 << 16);
    put(0x518, 600 << 16);
    put(0x51C, 600 << 16);
    put(0x520, 1500 << 16);
    put(0x528, 0x4_5D2F);
    put(0x53C, 0x1_3200);
    open_pod_formats::car::CarParams::from_bytes(raw)
}
