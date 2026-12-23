// SPDX-License-Identifier: GPL-3.0-or-later
//! A view of the race: its camera on the racer it watches, and what the display draws from.
//! A human's view starts on their own car; a demo's views belong to nobody.
//!
//! ```text
//!  view   0 … views−1      owner      watched
//!  race   a human's         Some(h)    h, or another (Ctrl+E, Ctrl+R)
//!  demo   nobody's          None       any racer
//! ```

use open_pod_physics::{Camera, Car, CollisionWorld};

use crate::session::{SETTLE_DT, SETTLE_STEPS, View, camera_view, pose_view};

#[derive(Clone)]
pub(crate) struct Viewer {
    /// The human whose view it is: their controls and messages.
    pub(crate) owner: Option<usize>,
    pub(crate) camera: Camera,
    /// The racer the camera watches.
    pub(crate) watched: usize,
    /// The watched car's put-backs the camera has cut to.
    pub(crate) respawns_seen: u32,
    /// The camera over the last two ticks, what the display blends between.
    pub(crate) view: (View, View),
    /// `RETRO`'s mirror over the same ticks.
    pub(crate) rear: (View, View),
}

impl Viewer {
    /// Watching `racer`'s `car`, the camera settled behind it as the race start does.
    pub(crate) fn new(
        owner: Option<usize>,
        racer: usize,
        car: &Car,
        world: &CollisionWorld,
    ) -> Self {
        let mut camera = Camera::behind(car);
        camera.whole_units();
        for _ in 0..SETTLE_STEPS {
            camera.update(car, world, SETTLE_DT);
        }
        let view = camera_view(&camera);
        let rear = pose_view(&open_pod_physics::rear_pose(car));
        Self {
            owner,
            camera,
            watched: racer,
            respawns_seen: car.respawn_count(),
            view: (view, view),
            rear: (rear, rear),
        }
    }
}
