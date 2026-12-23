// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: the hood camera's place on the game's cars; without its data, nothing to test.
use open_pod_data::{DirSource, GameData, locate_data_dir};
use open_pod_formats::AssetVariant;
use open_pod_formats::car::CarPart;
use open_pod_physics::{HoodPlace, Hull};

/// On every car: between its rear axle and its nose, above its wheels' centres and not far over its
/// box.
#[test]
fn every_car_has_its_hood_place() {
    let Some(dir) = locate_data_dir(None) else {
        return;
    };
    let data = GameData::new(DirSource::new(dir));
    for entry in data.cars(AssetVariant::Voodoo).expect("cars") {
        let car = data.load_car(&entry).expect("car");
        let [x, y, z] = HoodPlace::of(&car).position();

        let part = |part| car.params.part(part).offset.x.to_f32();
        let rear = part(CarPart::RearRight) - part(CarPart::Chassis);
        let prism = Hull::of(&car.models).prism;
        let nose = (prism.center.x + prism.extent.x).to_f32();
        let top = (prism.center.z + prism.extent.z).to_f32();
        assert!(x > rear && x < nose, "{}: {x}", entry.id);
        assert!(z > 0.0 && z < top + 0.6, "{}: {z} over {top}", entry.id);
        assert_eq!(y, 0.0);
    }
}
