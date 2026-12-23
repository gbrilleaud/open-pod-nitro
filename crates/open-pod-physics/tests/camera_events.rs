// SPDX-License-Identifier: GPL-3.0-or-later
//! The track's camera events: AZTHEC brings the chase camera down under its low roof. Needs the
//! game data (`OPEN_POD_DATA_DIR`); skipped without it.

use open_pod_data::{DirSource, GameData, locate_data_dir};
use open_pod_formats::AssetVariant;
use open_pod_math::Fixed;
use open_pod_physics::{
    Action, BeaconCrossing, Camera, CameraEvent, CameraMode, Car, CrossingDirection, HoodPlace,
    Racer, RacerKind, Script, ScriptState, box_extents, rear_pose,
};

/// AZTHEC's script and a car to look at.
fn azthec() -> Option<(Script, Car)> {
    let data = GameData::new(DirSource::new(locate_data_dir(None)?));
    let tracks = data.tracks(AssetVariant::Voodoo).ok()?;
    let track = data
        .load_track(tracks.iter().find(|t| t.id == "AZTHEC")?)
        .ok()?;
    let cars = data.cars(AssetVariant::Voodoo).ok()?;
    let loaded = data.load_car(cars.iter().find(|c| c.id == "AV1")?).ok()?;
    let car = Car::new(
        &loaded.params,
        &loaded.motor_curve,
        box_extents(&loaded.models),
    );
    Some((Script::new(&track), car))
}

/// The camera events of a crossing's chain.
fn camera_events(script: &Script, beacon: usize, direction: CrossingDirection) -> Vec<CameraEvent> {
    let racer = Racer {
        kind: RacerKind::Human,
        lap: 1,
    };
    let mut state = ScriptState::new(script);
    let crossing = BeaconCrossing { beacon, direction };
    (script.crossing(crossing, racer, &mut state).into_iter())
        .filter_map(|action| match action {
            Action::Camera(event) => Some(event),
            _ => None,
        })
        .collect()
}

#[test]
fn azthec_beacons_cap_and_free_the_camera() {
    let Some((script, _)) = azthec() else {
        eprintln!("POD data not found; skipping");
        return;
    };
    assert_eq!(
        camera_events(&script, 12, CrossingDirection::Forward),
        [CameraEvent::Ceiling(Fixed::ZERO)]
    );
    assert_eq!(
        camera_events(&script, 3, CrossingDirection::Backward),
        [CameraEvent::Free]
    );
    assert_eq!(camera_events(&script, 0, CrossingDirection::Forward), []);
}

/// The ceiling lowers the height and keeps what it was; freeing restores it. A second ceiling keeps
/// the lowered height, as the game does.
#[test]
fn a_ceiling_lowers_the_camera_until_freed() {
    let Some((_, car)) = azthec() else {
        return;
    };
    let mut camera = Camera::behind(&car);
    let (height, distance) = (camera.height(), camera.distance());

    camera.apply(CameraEvent::Ceiling(Fixed::from_int(10)));
    assert_eq!(camera.height(), height);

    camera.apply(CameraEvent::Ceiling(Fixed::ZERO));
    assert_eq!(camera.height(), Fixed::ZERO);
    camera.apply(CameraEvent::Free);
    assert_eq!((camera.height(), camera.distance()), (height, distance));

    camera.apply(CameraEvent::Ceiling(Fixed::ZERO));
    camera.apply(CameraEvent::Ceiling(Fixed::ZERO));
    camera.apply(CameraEvent::Free);
    assert_eq!(camera.height(), Fixed::ZERO);
}

/// `RETRO`'s mirror sits where the bonnet camera does and looks the other way.
#[test]
fn the_mirror_looks_back_from_the_bonnet() {
    let Some((_, car)) = azthec() else {
        return;
    };
    let data = GameData::new(DirSource::new(locate_data_dir(None).expect("data")));
    let tracks = data.tracks(AssetVariant::Voodoo).expect("tracks");
    let track = data
        .load_track(tracks.iter().find(|t| t.id == "AZTHEC").expect("AZTHEC"))
        .expect("track");
    let world =
        open_pod_physics::CollisionWorld::from_track(&track, open_pod_physics::Difficulty::Normal);
    let mut bonnet = Camera::behind(&car);
    bonnet.set_mode(CameraMode::Bonnet, None);
    for _ in 0..200 {
        bonnet.update(&car, &world, Fixed::from_raw(0x444));
    }
    let rear = rear_pose(&car);
    assert_eq!(rear.pos, bonnet.pose.pos);
    assert_eq!(rear.forward, -bonnet.pose.forward);
    assert_eq!(rear.right, -bonnet.pose.right);
    assert_eq!(rear.up, bonnet.pose.up);
}

/// Open-Pod Nitro: the hood camera shows its car, and stays put on it whichever way the car turns,
/// on its roof too: nothing pushes it off.
#[test]
fn the_hood_camera_is_fixed_on_the_car() {
    let Some((_, mut car)) = azthec() else {
        return;
    };
    let data = GameData::new(DirSource::new(locate_data_dir(None).expect("data")));
    let cars = data.cars(AssetVariant::Voodoo).expect("cars");
    let loaded = data
        .load_car(cars.iter().find(|c| c.id == "AV1").expect("AV1"))
        .expect("car");
    let tracks = data.tracks(AssetVariant::Voodoo).expect("tracks");
    let track = data
        .load_track(tracks.iter().find(|t| t.id == "AZTHEC").expect("AZTHEC"))
        .expect("track");
    let world =
        open_pod_physics::CollisionWorld::from_track(&track, open_pod_physics::Difficulty::Normal);
    let grid = &track.forward.grid[0];
    car.place(grid.position, grid.forward, &world);

    let place = HoodPlace::of(&loaded);
    let mut camera = Camera::behind(&car);
    camera.set_hood(place);
    camera.set_mode(CameraMode::Hood, None);
    for _ in 0..400 {
        camera.update(&car, &world, Fixed::from_raw(0x444));
        assert!(!camera.hides_car());
    }
    let half_height = box_extents(&loaded.models).z.to_f32();
    let [x, y, z] = car.rot;
    for rot in [[x, y, z], [x, -y, -z], [z, y, -x], [-x, -y, z]] {
        car.rot = rot;
        camera.update(&car, &world, Fixed::from_raw(0x444));
        assert_eq!(camera.pose.forward, rot[0]);
        assert_eq!(camera.pose.up, rot[2]);
        let from_chassis = camera.pose.pos - car.parts[open_pod_physics::CHASSIS].pos;
        let [at_x, _, at_z] = place.position();
        assert!((from_chassis.dot(rot[0]).to_f32() - at_x).abs() < 0.01);
        assert!((from_chassis.dot(rot[2]).to_f32() - (at_z - half_height)).abs() < 0.01);
    }
}
