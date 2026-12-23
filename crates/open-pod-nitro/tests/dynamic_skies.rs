// SPDX-License-Identifier: GPL-3.0-or-later
//! The built-in dynamic skies against the game's own: each track of the copy in
//! `OPEN_POD_DATA_DIR` derives the parameters its file holds (`nitro-pack dynamic-skies`), so the
//! files' tones stay those of the tracks' skies. Skipped without the data.

use open_pod_data::{DirSource, GameData, locate_data_dir};
use open_pod_formats::AssetVariant;
use open_pod_mesh::coords::to_render;
use open_pod_mesh::sky::SkyView;
use open_pod_nitro::dynamic_sky::{DynamicSky, derive, embedded};

#[test]
fn built_in_skies_are_derived_from_the_tracks_skies() {
    let Some(root) = locate_data_dir(None) else {
        eprintln!("no game data: skipped");
        return;
    };
    let data = GameData::new(DirSource::new(root));
    let Ok(tracks) = data.tracks(AssetVariant::Voodoo) else {
        eprintln!("no 3dfx tracks: skipped");
        return;
    };
    let mut checked = 0;
    for entry in &tracks {
        let Some(text) = embedded(&entry.id) else {
            continue;
        };
        let track = data.load_track(entry).expect("track");
        let light = (track.lighting.as_ref())
            .map(|l| -to_render(l.direction).normalize_or_zero())
            .filter(|d| d.length_squared() > 0.0);
        let derived = derive(&SkyView::from_track(&track), light);
        let built_in = DynamicSky::from_toml(text).expect("built-in file");
        // POMPEII differs between Gold and Platinum (the files take Gold's): compare the
        // gradient only, which both share.
        if entry.id.eq_ignore_ascii_case("POMPEII") {
            assert_eq!(built_in.gradient, derived.gradient, "{}", entry.id);
        } else {
            assert_eq!(built_in, derived, "{}", entry.id);
        }
        checked += 1;
    }
    assert!(checked > 0, "no track of this copy has a built-in sky");
}
