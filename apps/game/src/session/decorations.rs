// SPDX-License-Identifier: GPL-3.0-or-later
//! The track's decorations that move when hit, and where they are drawn.

use glam::Mat4;
use open_pod_formats::track::Environment;
use open_pod_math::FixedMat3;
use open_pod_physics::{Car, CollisionWorld, TICK_DT, TrackObject, TrackObjects};

/// The moving decorations: simulated as [`TrackObjects`], drawn by placement.
#[derive(Clone, Default)]
pub(super) struct Decorations {
    pub(super) objects: TrackObjects,
    /// Per placement, where the last two ticks had it; `None` once gone.
    poses: Vec<(Option<Mat4>, Option<Mat4>)>,
    /// Per placement, the sector its object is in as of the newest tick (`spheres[0]`): the game
    /// draws it with that sector.
    sectors: Vec<Option<usize>>,
}

impl Decorations {
    /// The track's decorations, at rest where they stand.
    pub(super) fn new(environment: &Environment, world: &CollisionWorld) -> Self {
        let objects = TrackObjects::new(environment, world);
        let placements = objects.objects.len();
        let mut decorations = Self {
            objects,
            poses: vec![(None, None); placements],
            sectors: vec![None; placements],
        };
        decorations.place();
        for pose in &mut decorations.poses {
            pose.0 = pose.1;
        }
        decorations
    }

    /// A tick of the objects the cars hit.
    pub(super) fn update(&mut self, cars: &mut [Car], world: &CollisionWorld) {
        self.objects.update(cars, world, TICK_DT);
    }

    /// The newest tick's place of each object, by placement.
    pub(super) fn place(&mut self) {
        for pose in &mut self.poses {
            *pose = (pose.1, None);
        }
        self.sectors.fill(None);
        for object in &self.objects.objects {
            if let Some(pose) = self.poses.get_mut(object.placement) {
                pose.1 = Some(transform(object));
            }
            if let Some(sector) = self.sectors.get_mut(object.placement) {
                *sector = object.spheres.first().map(|sphere| sphere.sector);
            }
        }
    }

    /// Where to draw each, by placement: `blend` of the way between the last two ticks, or
    /// `None` once off the track.
    pub(super) fn transforms(&self, blend: f32) -> impl Iterator<Item = Option<Mat4>> + '_ {
        self.poses.iter().map(move |&(before, now)| {
            let (Some(before), Some(now)) = (before, now) else {
                return now;
            };
            let (_, turn_before, at_before) = before.to_scale_rotation_translation();
            let (_, turn_now, at_now) = now.to_scale_rotation_translation();
            Some(Mat4::from_rotation_translation(
                turn_before.slerp(turn_now, blend),
                at_before.lerp(at_now, blend),
            ))
        })
    }

    /// The sector each is drawn with, by placement; `None` once gone.
    pub(super) fn sectors(&self) -> &[Option<usize>] {
        &self.sectors
    }
}

/// Where an object is drawn: its matrix's columns are its axes (`coords::decoration`).
fn transform(object: &TrackObject) -> Mat4 {
    open_pod_mesh::coords::decoration(object.pos, FixedMat3 { rows: object.rot })
}
