// SPDX-License-Identifier: GPL-3.0-or-later
//! Open-Pod Nitro: where cars touch walls and each other, for the sparks and debris
//! (`docs/nitro/impacts.md`). Read only: these functions take the cars by shared reference and
//! compute from the state the physics already keeps, so the simulation, its replays and the
//! network races are bit for bit those of open-pod.
//!
//! - A wall contact is a part whose sphere went into a wall face this tick: the tick keeps its
//!   depth, normal and bounce (`Part::col_*`) for the next tick's impulse. Read them after the
//!   tick.
//! - A car contact is the overlap [`crate::collide`] finds. It pushes the cars apart, so it is
//!   read before [`crate::collide_all`], on the same state.

use open_pod_math::{Fixed, FixedVec3};

use crate::car::{Car, Part};
use crate::collide::{overlap, zones};
use crate::walls::WALL_BOUNCE;

/// A contact, in the game's units (metres, metres per second).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    /// Where the two surfaces meet.
    pub point: FixedVec3,
    /// Unit normal, from the obstacle (the wall, or car B) towards the car (car A).
    pub normal: FixedVec3,
    /// How fast the car closes on the obstacle along the normal, m/s; 0 when moving apart.
    pub approach: Fixed,
    /// The car's speed along the obstacle's surface, relative to it, m/s.
    pub slide: FixedVec3,
    /// The velocity of the contact point itself: the car's against a wall, the two cars'
    /// mean between cars, m/s.
    pub velocity: FixedVec3,
}

impl Touch {
    fn new(point: FixedVec3, normal: FixedVec3, relative: FixedVec3, velocity: FixedVec3) -> Self {
        let into = -relative.dot(normal);
        Self {
            point,
            normal,
            approach: into.max(Fixed::ZERO),
            slide: relative + normal.scale(into),
            velocity,
        }
    }
}

impl Car {
    /// The parts touching a wall after this tick, by index, each its contact. A part's sphere touches at
    /// its centre less a radius along the wall's normal. A part also on the road, or a wheel on a
    /// face too steep to stand on, mixes another bounce into its own: only a part whose bounce
    /// is still mostly the wall's counts.
    pub fn wall_touches(&self) -> impl Iterator<Item = (usize, Touch)> + '_ {
        (self.parts.iter().enumerate())
            .filter_map(|(i, part)| Some((i, wall_touch(part, self.vel)?)))
    }
}

/// A part's wall contact, the car going at `vel`.
fn wall_touch(part: &Part, vel: FixedVec3) -> Option<Touch> {
    // A wall's bounce is above 1, the road's and a steep face's at most 1.
    const _: () = assert!(WALL_BOUNCE.raw() > Fixed::ONE.raw());
    if part.col_depth == Fixed::ZERO || part.col_bounce <= Fixed::ONE {
        return None;
    }
    let normal = part.col_normal;
    let point = part.pos - normal.scale(part.radius);
    Some(Touch::new(point, normal, vel, vel))
}

/// Where car `a` touches car `b`, as [`crate::collide`] would find it, or `None`. Call before the
/// collisions move them apart.
#[must_use]
pub fn car_touch(a: &Car, b: &Car) -> Option<Touch> {
    let (pa, pb) = (a.pose(), b.pose());
    let contact = overlap(&a.hull.prism, &pa, &b.hull.prism, &pb)?;
    if zones(&a.hull, &pa, &contact).is_none() || zones(&b.hull, &pb, &contact).is_none() {
        return None;
    }
    // The overlap's normal goes from A to B; the touch's, from the obstacle (B) to A.
    let mean = FixedVec3::new(
        Fixed::from_raw((a.vel.x.raw() >> 1) + (b.vel.x.raw() >> 1)),
        Fixed::from_raw((a.vel.y.raw() >> 1) + (b.vel.y.raw() >> 1)),
        Fixed::from_raw((a.vel.z.raw() >> 1) + (b.vel.z.raw() >> 1)),
    );
    Some(Touch::new(
        contact.point,
        -contact.normal,
        a.vel - b.vel,
        mean,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f32, y: f32, z: f32) -> FixedVec3 {
        FixedVec3::new(Fixed::from_f32(x), Fixed::from_f32(y), Fixed::from_f32(z))
    }

    /// Into a wall at an angle: the part of the velocity into it is the approach, the rest the
    /// slide.
    #[test]
    fn a_touch_splits_the_velocity_into_approach_and_slide() {
        let normal = v(0.0, 1.0, 0.0);
        let touch = Touch::new(
            FixedVec3::ZERO,
            normal,
            v(30.0, -4.0, 0.0),
            v(30.0, -4.0, 0.0),
        );
        assert!((touch.approach.to_f32() - 4.0).abs() < 1e-3);
        let [x, y, z] = touch.slide.to_f32_array();
        assert!((x - 30.0).abs() < 1e-3 && y.abs() < 1e-3 && z.abs() < 1e-3);
    }

    /// Leaving the wall: no approach, the slide all the same.
    #[test]
    fn moving_away_has_no_approach() {
        let normal = v(0.0, 1.0, 0.0);
        let touch = Touch::new(
            FixedVec3::ZERO,
            normal,
            v(20.0, 3.0, 0.0),
            v(20.0, 3.0, 0.0),
        );
        assert_eq!(touch.approach, Fixed::ZERO);
        assert!((touch.slide.to_f32_array()[0] - 20.0).abs() < 1e-3);
    }

    /// Only parts the tick marked against a wall are touches, at their sphere's edge.
    #[test]
    fn wall_touches_read_the_wall_contacts_only() {
        let vel = v(10.0, -5.0, 0.0);
        assert_eq!(wall_touch(&Part::default(), vel), None);
        let wall = Part {
            pos: v(1.0, 2.0, 0.5),
            radius: Fixed::from_f32(0.25),
            col_depth: Fixed::from_f32(0.01),
            col_normal: v(0.0, 1.0, 0.0),
            col_bounce: WALL_BOUNCE,
            ..Part::default()
        };
        let touch = wall_touch(&wall, vel).expect("against the wall");
        let [x, y, z] = touch.point.to_f32_array();
        assert!((x - 1.0).abs() < 1e-3 && (y - 1.75).abs() < 1e-3 && (z - 0.5).abs() < 1e-3);
        assert!((touch.approach.to_f32() - 5.0).abs() < 1e-3);
        // The chassis on the road: the road's bounce, below 1, is no wall.
        let chassis = Part {
            col_depth: Fixed::from_f32(0.01),
            col_normal: v(0.0, 0.0, 1.0),
            col_bounce: Fixed::from_raw(0x4E20),
            ..Part::default()
        };
        assert_eq!(wall_touch(&chassis, vel), None);
    }
}
