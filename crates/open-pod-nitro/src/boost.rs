// SPDX-License-Identifier: GPL-3.0-or-later
//! The catch-up nitro (`ROADMAP-NITRO.md` §2): a solo race starts with an empty gauge; once the
//! car's damage passes a threshold the gauge fills at the simulation's pace; a full gauge, on the
//! nitro key, kicks the car forward, then adds a share of engine torque and a push of its own for
//! a short while, and empties.
//!
//! Everything advances once per physics tick, in integers, so a race with the same inputs runs
//! the same. The physics only sees the car's `drive_boost`, `thrust_boost` and `kick_boost`, set
//! from [`CatchUpBoost::step`]'s [`Push`] before the car's tick.

use open_pod_math::Fixed;
use open_pod_physics::damage::{Damage, PIECE_HIT_POINTS, WRECKED, ZONES};
use open_pod_physics::{Car, DamageMode};

use crate::config::BoostTuning;

/// Simulated seconds per tick: the clock's tick, 1092 units of 1/65 000 s (`TICK_DT`'s raw
/// value counts the game's time units, see `FrameClock`).
const TICK_SECONDS: f64 = 1092.0 / 65_000.0;
/// m/s to km/h.
const KMH_PER_MS: f64 = 3.6;
/// What one body piece can lose: its hit points in each of its three states.
const PIECE_SPAN: i64 = PIECE_HIT_POINTS as i64 * (WRECKED as i64 + 1);
/// Damage is measured in thousandths.
const PER_MILLE: i64 = 1000;

/// How damaged a car is, in thousandths: what its six pieces lost of their hit points over their
/// three states (intact, damaged, wrecked), 0 intact to 1000 every piece wrecked and spent.
#[must_use]
pub fn damage_per_mille(damage: &Damage) -> u32 {
    let lost: i64 = damage
        .pieces
        .iter()
        .map(|piece| {
            let spent = i64::from(piece.state) * i64::from(PIECE_HIT_POINTS)
                + i64::from(PIECE_HIT_POINTS - piece.hit_points);
            spent.clamp(0, PIECE_SPAN)
        })
        .sum();
    (lost * PER_MILLE / (PIECE_SPAN * ZONES as i64)) as u32
}

/// What the HUD shows of the nitro.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gauge {
    /// How full, in thousandths.
    pub fill: u16,
    /// The damage threshold is passed: the gauge fills.
    pub charging: bool,
    /// The gauge is full: the key fires.
    pub ready: bool,
    /// The boost runs.
    pub boosting: bool,
}

/// What the nitro does to the car on one tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Push {
    /// The share of the engine's forward drive added (`Car::drive_boost`).
    pub drive: Fixed,
    /// The push along the nose, m/s² (`Car::thrust_boost`).
    pub thrust: Fixed,
    /// Speed added along the nose, m/s, on the tick the nitro fires (`Car::kick_boost`).
    pub kick: Fixed,
}

impl Push {
    /// Whether the nitro runs.
    #[must_use]
    pub fn boosting(&self) -> bool {
        self.drive > Fixed::ZERO || self.thrust > Fixed::ZERO || self.kick > Fixed::ZERO
    }

    /// Hands the push to the car's physics for its next tick.
    pub fn apply(self, car: &mut Car) {
        car.drive_boost = self.drive;
        car.thrust_boost = self.thrust;
        car.kick_boost = self.kick;
    }
}

/// One car's catch-up nitro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatchUpBoost {
    /// Ticks from empty to full, from the car's top speed.
    full: u32,
    /// Ticks charged, 0 to `full`.
    charge: u32,
    /// Ticks a boost lasts.
    burst: u32,
    /// Ticks the running boost has left.
    left: u32,
    /// The drive share a boost adds.
    gain: Fixed,
    /// The push a boost adds, m/s².
    thrust: Fixed,
    /// The speed the boost adds as it fires, m/s.
    kick: Fixed,
    /// Damage, in thousandths, from which the gauge fills.
    threshold: u32,
    /// The car races without damage: the gauge fills from the start, or never.
    damage_off: bool,
    /// With damage off, whether the gauge fills.
    off_charges: bool,
}

impl CatchUpBoost {
    /// The nitro for a car whose starting setup reaches `top_speed` m/s (the setup's geared top
    /// speed): it fills in `charge_seconds` at `reference_kmh`, in proportion to the top speed.
    #[must_use]
    pub fn new(tuning: &BoostTuning, top_speed: f64, mode: DamageMode) -> Self {
        let kmh = top_speed * KMH_PER_MS;
        let seconds = tuning.charge_seconds * kmh / tuning.reference_kmh;
        Self {
            full: ticks(seconds),
            charge: 0,
            burst: ticks(tuning.boost_seconds),
            left: 0,
            gain: Fixed::from_f32(tuning.torque_gain as f32),
            thrust: Fixed::from_f32((tuning.thrust_kmh_per_s / KMH_PER_MS) as f32),
            kick: Fixed::from_f32((tuning.kick_kmh / KMH_PER_MS) as f32),
            threshold: u32::from(tuning.damage_threshold) * 10,
            damage_off: mode == DamageMode::Off,
            off_charges: tuning.charge_without_damage,
        }
    }

    /// Ticks from empty to full.
    #[must_use]
    pub const fn ticks_to_full(&self) -> u32 {
        self.full
    }

    /// One tick: `fire` is the nitro key pressed since the last tick, `damage` the car's damage
    /// before it. Gives what the nitro does to the car on this tick.
    pub fn step(&mut self, fire: bool, damage: &Damage) -> Push {
        let running = Push {
            drive: self.gain,
            thrust: self.thrust,
            kick: Fixed::ZERO,
        };
        if self.left > 0 {
            self.left -= 1;
            return running;
        }
        if self.charge < self.full && self.charges(damage) {
            self.charge += 1;
        }
        if fire && self.charge == self.full {
            self.charge = 0;
            self.left = self.burst.saturating_sub(1);
            return Push {
                kick: self.kick,
                ..running
            };
        }
        Push::default()
    }

    /// Whether the gauge fills with this damage.
    fn charges(&self, damage: &Damage) -> bool {
        if self.damage_off {
            self.off_charges
        } else {
            damage_per_mille(damage) >= self.threshold
        }
    }

    /// The gauge for the HUD, with the car's current damage.
    #[must_use]
    pub fn gauge(&self, damage: &Damage) -> Gauge {
        let boosting = self.left > 0;
        Gauge {
            fill: (u64::from(self.charge) * 1000 / u64::from(self.full)) as u16,
            charging: !boosting && self.charges(damage),
            ready: self.charge == self.full,
            boosting,
        }
    }
}

/// Seconds as whole ticks, at least one.
fn ticks(seconds: f64) -> u32 {
    (seconds / TICK_SECONDS)
        .round()
        .clamp(1.0, f64::from(u32::MAX)) as u32
}

#[cfg(test)]
mod tests {
    use open_pod_physics::damage::Piece;

    use super::*;

    /// The defaults with a threshold, for the tests of what it does.
    fn tuning() -> BoostTuning {
        BoostTuning {
            damage_threshold: 10,
            ..BoostTuning::default()
        }
    }

    /// m/s for a speed in km/h.
    fn ms(kmh: f64) -> f64 {
        kmh / KMH_PER_MS
    }

    fn local() -> Damage {
        Damage {
            mode: DamageMode::Local,
            ..Damage::default()
        }
    }

    /// A car with every piece damaged once: a third of the way.
    fn dented() -> Damage {
        let mut damage = local();
        damage.pieces = [Piece {
            state: 1,
            hit_points: PIECE_HIT_POINTS,
        }; ZONES];
        damage
    }

    #[test]
    fn damage_runs_from_intact_to_spent() {
        assert_eq!(damage_per_mille(&Damage::default()), 0);
        assert_eq!(damage_per_mille(&dented()), 333);
        let mut spent = local();
        spent.pieces = [Piece {
            state: WRECKED,
            hit_points: 0,
        }; ZONES];
        assert_eq!(damage_per_mille(&spent), 1000);
    }

    #[test]
    fn the_charge_time_follows_the_top_speed() {
        // The roadmap's figures: 8 s at 300 km/h, 6.4 s at 240, 9.6 s at 360.
        for (kmh, seconds) in [(300.0, 8.0), (240.0, 6.4), (360.0, 9.6)] {
            let boost = CatchUpBoost::new(&tuning(), ms(kmh), DamageMode::Local);
            let expected = (seconds / TICK_SECONDS).round() as u32;
            assert_eq!(boost.ticks_to_full(), expected, "{kmh} km/h");
        }
    }

    #[test]
    fn by_default_an_intact_car_charges_from_the_start() {
        let mut boost = CatchUpBoost::new(&BoostTuning::default(), ms(300.0), DamageMode::Local);
        let intact = local();
        for _ in 0..boost.ticks_to_full() {
            assert!(boost.gauge(&intact).charging && !boost.gauge(&intact).ready);
            boost.step(false, &intact);
        }
        assert!(boost.gauge(&intact).ready);
    }

    #[test]
    fn below_the_threshold_an_intact_car_never_charges() {
        let mut boost = CatchUpBoost::new(&tuning(), ms(300.0), DamageMode::Local);
        let intact = local();
        for _ in 0..2 * boost.ticks_to_full() {
            assert_eq!(boost.step(true, &intact), Push::default());
        }
        assert_eq!(boost.gauge(&intact), Gauge::default());
    }

    #[test]
    fn past_the_threshold_it_fills_then_fires_once() {
        let mut boost = CatchUpBoost::new(&tuning(), ms(300.0), DamageMode::Local);
        let damage = dented();
        let full = boost.ticks_to_full();
        // Pressing early does nothing: the gauge must be full.
        for tick in 0..full - 1 {
            assert_eq!(boost.step(true, &damage), Push::default(), "tick {tick}");
        }
        assert!(!boost.gauge(&damage).ready);
        assert_eq!(boost.step(false, &damage), Push::default());
        assert!(boost.gauge(&damage).ready);
        assert_eq!(boost.gauge(&damage).fill, 1000);

        // The boost lasts its ticks, then the gauge starts again from empty.
        let burst = ticks(tuning().boost_seconds);
        let running = Push {
            drive: Fixed::from_f32(tuning().torque_gain as f32),
            thrust: Fixed::from_f32((tuning().thrust_kmh_per_s / KMH_PER_MS) as f32),
            kick: Fixed::ZERO,
        };
        let kick = Fixed::from_f32((tuning().kick_kmh / KMH_PER_MS) as f32);
        for tick in 0..burst {
            // The kick comes once, as the nitro fires.
            let expected = if tick == 0 {
                Push { kick, ..running }
            } else {
                running
            };
            assert_eq!(
                boost.step(tick == 0, &damage),
                expected,
                "boost tick {tick}"
            );
            if tick + 1 < burst {
                assert!(boost.gauge(&damage).boosting);
            }
        }
        assert_eq!(boost.step(true, &damage), Push::default());
        let gauge = boost.gauge(&damage);
        assert!(!gauge.boosting && !gauge.ready && gauge.charging);
        assert_eq!(gauge.fill, (1000 / full) as u16);
    }

    #[test]
    fn without_damage_the_setting_decides() {
        let off = Damage::default();
        let mut charging = CatchUpBoost::new(&tuning(), ms(300.0), DamageMode::Off);
        charging.step(false, &off);
        assert!(charging.gauge(&off).charging);

        let still = BoostTuning {
            charge_without_damage: false,
            ..tuning()
        };
        let mut idle = CatchUpBoost::new(&still, ms(300.0), DamageMode::Off);
        idle.step(false, &off);
        assert_eq!(idle.gauge(&off), Gauge::default());
    }

    #[test]
    fn mending_below_the_threshold_stops_the_charge() {
        let mut boost = CatchUpBoost::new(&tuning(), ms(300.0), DamageMode::Local);
        boost.step(false, &dented());
        let fill = boost.gauge(&dented()).fill;
        boost.step(false, &local());
        assert_eq!(boost.gauge(&local()).fill, fill);
        assert!(!boost.gauge(&local()).charging);
    }
}
