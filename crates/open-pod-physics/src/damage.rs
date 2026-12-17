// SPDX-License-Identifier: GPL-3.0-or-later
//! Car damage: six body zones, each with hit points and three mesh states, the wheels they wear,
//! and the marks the HUD shows.
//!
//! ```text
//!   zones     rear right, rear left, right side, left side, front right, front left
//!   hit:      hp −= (j/2)/zones; below 0 → next state, hp = 2,000,000 + overflow,
//!             wheels next to it lose grip and gain drag
//! ```

use std::ops::BitOr;

pub use open_pod_formats::car::Zone;
use open_pod_math::Fixed;

use crate::RunKind;
use crate::setup::Difficulty;

/// Pieces, one per zone.
pub const ZONES: usize = Zone::ALL.len();
/// Hit points of every piece in every state.
pub const PIECE_HIT_POINTS: i32 = 2_000_000;
/// The last of the three mesh states.
pub const WRECKED: u8 = 2;
/// Smaller impacts do nothing: `j/2` must reach this.
const SMALLEST_HIT: i32 = 50_000;
/// Wheel wear: grip factor and drag per radius².
const CORNER_GRIP: Fixed = Fixed::from_raw(62_259);
const CORNER_DRAG: Fixed = Fixed::from_raw(1_000_000);
const SIDE_GRIP: Fixed = Fixed::from_raw(63_569);
const SIDE_DRAG: Fixed = Fixed::from_raw(500_000);
/// A mark's level stops here: the third state.
const TOP_LEVEL: u8 = 2;
/// The HUD keeps this many marks per racer.
const MOST_MARKS: usize = 10;

/// The wheels a zone wears; wheels as the car's parts: 0 front right, 1 rear right, 2 front left,
/// 3 rear left. A hit wears them zone by zone in [`Zone::ALL`]'s order, which matters as the grip
/// factors round.
const WEAR: [(Zone, Wear); ZONES] = [
    (Zone::RearRight, Wear::Corner(1)),
    (Zone::RearLeft, Wear::Corner(3)),
    (Zone::RightSide, Wear::Side(0, 1)),
    (Zone::LeftSide, Wear::Side(2, 3)),
    (Zone::FrontRight, Wear::Corner(0)),
    (Zone::FrontLeft, Wear::Corner(2)),
];
/// The order the marks are kept in.
const MARK_ORDER: [Zone; ZONES] = [
    Zone::RearRight,
    Zone::RearLeft,
    Zone::FrontRight,
    Zone::FrontLeft,
    Zone::RightSide,
    Zone::LeftSide,
];

/// A set of zones.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Zones(u8);

impl Zones {
    /// None.
    pub const NONE: Self = Self(0);
    /// All six, as global damage spreads a hit.
    pub const ALL: Self = Self((1 << ZONES) - 1);

    /// These zones.
    #[must_use]
    pub const fn of(zones: &[Zone]) -> Self {
        let mut bits = 0;
        let mut k = 0;
        while k < zones.len() {
            bits |= zones[k].bit();
            k += 1;
        }
        Self(bits)
    }

    /// Whether `zone` is one of them.
    #[must_use]
    pub const fn contains(self, zone: Zone) -> bool {
        self.0 & zone.bit() != 0
    }

    /// Adds `zone`.
    pub fn insert(&mut self, zone: Zone) {
        self.0 |= zone.bit();
    }

    /// How many.
    #[must_use]
    pub const fn len(self) -> u32 {
        self.0.count_ones()
    }

    /// Whether there are none.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Them, in [`Zone::ALL`]'s order.
    pub fn iter(self) -> impl Iterator<Item = Zone> {
        Zone::ALL
            .into_iter()
            .filter(move |&zone| self.contains(zone))
    }
}

impl From<Zone> for Zones {
    fn from(zone: Zone) -> Self {
        Self(zone.bit())
    }
}

impl BitOr<Zone> for Zones {
    type Output = Self;

    fn bitor(mut self, zone: Zone) -> Self {
        self.insert(zone);
        self
    }
}

#[derive(Clone, Copy, Debug)]
enum Wear {
    Corner(usize),
    Side(usize, usize),
}

/// How hits damage a car (`Damage` in `Ubi.ini`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DamageMode {
    /// No damage.
    #[default]
    Off,
    /// Every hit spread over all six zones.
    Global,
    /// Only the zones that hit (`Sector`).
    Local,
}

impl DamageMode {
    /// Every mode, mildest first.
    pub const ALL: [Self; 3] = [Self::Off, Self::Global, Self::Local];

    /// Its value in the game's memory: 0, 1, 2.
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Global => 1,
            Self::Local => 2,
        }
    }

    /// The mode of a value; `None` for none of them.
    #[must_use]
    pub const fn from_code(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Off),
            1 => Some(Self::Global),
            2 => Some(Self::Local),
            _ => None,
        }
    }

    /// The mode a race uses: the difficulty overrides the setting at load. Off stays off only on
    /// easy, global becomes local on hard.
    #[must_use]
    pub fn for_difficulty(self, difficulty: Difficulty) -> Self {
        match (self, difficulty) {
            (Self::Off, Difficulty::Easy) => Self::Off,
            (Self::Off, _) | (Self::Global, Difficulty::Hard) => Self::Local,
            (mode, _) => mode,
        }
    }

    /// The mode a run races with: a race the difficulty's, Time Attack none, whatever the setting.
    #[must_use]
    pub fn for_run(self, difficulty: Difficulty, kind: RunKind) -> Self {
        match kind {
            RunKind::Race => self.for_difficulty(difficulty),
            RunKind::TimeAttack | RunKind::FreePractice => Self::Off,
        }
    }
}

/// A body piece: its state and what is left of its hit points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    /// 0 intact, 1 dented, 2 wrecked: the mesh shown.
    pub state: u8,
    /// Hit points left in this state.
    pub hit_points: i32,
}

/// A zone hit at least once: the HUD's mark, its level the states it went through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    /// Its zone.
    pub zone: Zone,
    /// 0 to 2.
    pub level: u8,
}

/// A wheel's grip and drag as set up, which repair goes back to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WheelBase {
    /// Longitudinal grip.
    pub grip_x: Fixed,
    /// Lateral grip.
    pub grip_y: Fixed,
    /// Rolling resistance.
    pub friction: Fixed,
}

/// Whether hits count: the `CRASH` code turns them off, for a race. The race then also leaves out
/// the car and object collisions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Collisions {
    /// Hits count.
    #[default]
    On,
    /// No hit counts: `CRASH`.
    Off,
}

/// A car's damage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Damage {
    /// How hits count.
    pub mode: DamageMode,
    /// Off: no hit counts.
    pub collisions: Collisions,
    /// The pieces, by [`Zone::index`].
    pub pieces: [Piece; ZONES],
    /// Marks in the order the HUD keeps them.
    pub marks: Vec<Mark>,
    /// The wheels as set up.
    pub base: [WheelBase; 4],
    /// Mending in a repair zone this tick.
    pub repairing: bool,
    /// The repair zone's pulse: the sound and the car's flashing.
    pub pulse: crate::repair::RepairPulse,
}

impl Default for Damage {
    fn default() -> Self {
        Self {
            mode: DamageMode::Off,
            collisions: Collisions::On,
            pieces: [Piece {
                state: 0,
                hit_points: PIECE_HIT_POINTS,
            }; ZONES],
            marks: Vec::new(),
            base: [WheelBase::default(); 4],
            repairing: false,
            pulse: crate::repair::RepairPulse::default(),
        }
    }
}

/// What a hit changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Hit {
    /// Zones that went to their next state.
    pub broken: Zones,
}

impl Damage {
    /// A hit of strength `j` on `zones`. Gives the zones that broke, whose wheels the caller then
    /// wears.
    pub(crate) fn hit(&mut self, zones: Zones, j: Fixed) -> Option<Hit> {
        let half = j.raw() >> 1;
        if self.mode == DamageMode::Off || self.collisions == Collisions::Off || half < SMALLEST_HIT
        {
            return None;
        }
        if zones.is_empty() {
            return None;
        }
        let zones = if self.mode == DamageMode::Global {
            Zones::ALL
        } else {
            zones
        };
        let share = half / zones.len() as i32;
        let mut broken = Zones::NONE;
        for zone in zones.iter() {
            let piece = &mut self.pieces[zone.index()];
            piece.hit_points -= share;
            if piece.hit_points >= 0 {
                continue;
            }
            if piece.state < WRECKED {
                let over = piece.hit_points;
                piece.state += 1;
                piece.hit_points = (PIECE_HIT_POINTS + over).max(0);
                broken.insert(zone);
            } else {
                piece.hit_points = 0;
            }
        }
        self.mark(zones, broken);
        Some(Hit { broken })
    }

    /// `HOLIGAN`: every zone marked twice as broken, so at its last level, and its piece wrecked
    /// with no hit points left.
    pub(crate) fn wreck(&mut self) {
        self.marks.clear();
        self.mark(Zones::ALL, Zones::ALL);
        self.mark(Zones::ALL, Zones::ALL);
        self.pieces = [Piece {
            state: WRECKED,
            hit_points: 0,
        }; ZONES];
    }

    /// `GARAG`: no marks, every piece intact *(its hit points full, inferred: the original swaps
    /// the meshes back)*.
    pub(crate) fn mend(&mut self) {
        self.marks.clear();
        self.pieces = [Piece {
            state: 0,
            hit_points: PIECE_HIT_POINTS,
        }; ZONES];
    }

    /// New marks for zones first hit, levels up for zones that broke.
    fn mark(&mut self, hit: Zones, broken: Zones) {
        for zone in MARK_ORDER.into_iter().filter(|&z| hit.contains(z)) {
            let index = match self.marks.iter().position(|m| m.zone == zone) {
                Some(index) => index,
                None if self.marks.len() < MOST_MARKS => {
                    self.marks.push(Mark { zone, level: 0 });
                    self.marks.len() - 1
                }
                None => continue,
            };
            let entry = &mut self.marks[index];
            if broken.contains(zone) && entry.level < TOP_LEVEL {
                entry.level += 1;
            }
        }
    }

    /// The marks' levels summed for the front and the rear: above 3 a shadow half shows damaged.
    #[must_use]
    pub fn shadow_levels(&self) -> (u8, u8) {
        let sum = |zones: [Zone; 2]| -> u8 {
            self.marks
                .iter()
                .filter(|m| zones.contains(&m.zone))
                .map(|m| m.level)
                .sum()
        };
        (
            sum([Zone::FrontRight, Zone::FrontLeft]),
            sum([Zone::RearRight, Zone::RearLeft]),
        )
    }
}

/// What a broken zone does to its wheels: `(wheel, grip factor, drag factor)`.
pub(crate) fn wear(broken: Zones) -> impl Iterator<Item = (usize, Fixed, Fixed)> {
    WEAR.into_iter()
        .filter(move |&(zone, _)| broken.contains(zone))
        .flat_map(|(_, wear)| match wear {
            Wear::Corner(w) => vec![(w, CORNER_GRIP, CORNER_DRAG)],
            Wear::Side(a, b) => vec![(a, SIDE_GRIP, SIDE_DRAG), (b, SIDE_GRIP, SIDE_DRAG)],
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Time Attack races without damage, whatever the setting.
    #[test]
    fn time_attack_has_no_damage() {
        use crate::RunKind;
        for kind in [RunKind::TimeAttack, RunKind::FreePractice] {
            assert_eq!(
                DamageMode::Local.for_run(Difficulty::Hard, kind),
                DamageMode::Off
            );
        }
        assert_eq!(
            DamageMode::Off.for_run(Difficulty::Hard, RunKind::Race),
            DamageMode::Local
        );
    }

    fn damage(mode: DamageMode) -> Damage {
        Damage {
            mode,
            ..Damage::default()
        }
    }

    #[test]
    fn the_difficulty_overrides_the_setting() {
        use DamageMode::{Global, Local, Off};
        assert_eq!(Off.for_difficulty(Difficulty::Easy), Off);
        assert_eq!(Off.for_difficulty(Difficulty::Normal), Local);
        assert_eq!(Global.for_difficulty(Difficulty::Normal), Global);
        assert_eq!(Global.for_difficulty(Difficulty::Hard), Local);
        assert_eq!(Local.for_difficulty(Difficulty::Easy), Local);
    }

    #[test]
    fn small_hits_and_no_damage_do_nothing() {
        let mut d = damage(DamageMode::Local);
        assert_eq!(
            d.hit(Zone::FrontRight.into(), Fixed::from_raw(99_999)),
            None
        );
        let mut off = damage(DamageMode::Off);
        assert_eq!(
            off.hit(Zone::FrontRight.into(), Fixed::from_raw(10_000_000)),
            None
        );
    }

    #[test]
    fn a_piece_breaks_with_its_overflow_carried() {
        let mut d = damage(DamageMode::Local);
        // j/2 = 2,500,000: 500,000 past the first state.
        let hit = d
            .hit(Zone::FrontRight.into(), Fixed::from_raw(5_000_000))
            .unwrap();
        assert_eq!(hit.broken, Zone::FrontRight.into());
        assert_eq!(
            d.pieces[4],
            Piece {
                state: 1,
                hit_points: 1_500_000
            }
        );
        assert_eq!(
            d.marks,
            [Mark {
                zone: Zone::FrontRight,
                level: 1
            }]
        );
    }

    #[test]
    fn global_damage_shares_a_hit_out() {
        let mut d = damage(DamageMode::Global);
        let _ = d.hit(Zone::FrontRight.into(), Fixed::from_raw(1_200_000));
        assert!(
            d.pieces
                .iter()
                .all(|p| p.hit_points == PIECE_HIT_POINTS - 100_000)
        );
        assert_eq!(d.marks.len(), ZONES);
    }

    /// The hits of the HUD vectors' `damage` scenario give the marks the original made.
    #[test]
    fn marks_keep_the_games_order_and_levels() {
        use Zone::{FrontLeft, FrontRight, LeftSide, RearRight, RightSide};
        let mut d = damage(DamageMode::Local);
        let front_right = Zones::from(FrontRight);
        for (hit, broken) in [
            (front_right, front_right),
            (front_right, front_right),
            (Zones::from(RearRight) | RightSide, Zones::from(RearRight)),
            (Zones::from(RightSide) | LeftSide, Zones::NONE),
            (front_right | FrontLeft, Zones::from(FrontLeft)),
        ] {
            d.mark(hit, broken);
        }
        let marks: Vec<(Zone, u8)> = d.marks.iter().map(|m| (m.zone, m.level)).collect();
        assert_eq!(
            marks,
            [
                (FrontRight, 2),
                (RearRight, 1),
                (RightSide, 0),
                (LeftSide, 0),
                (FrontLeft, 1)
            ]
        );
    }

    #[test]
    fn a_wrecked_piece_stays() {
        let mut d = damage(DamageMode::Local);
        for _ in 0..3 {
            let _ = d.hit(Zone::RearLeft.into(), Fixed::from_raw(8_000_000));
        }
        assert_eq!(
            d.pieces[1],
            Piece {
                state: WRECKED,
                hit_points: 0
            }
        );
        assert_eq!(d.marks[0].level, TOP_LEVEL);
    }

    /// With collisions off no hit counts (`CRASH`).
    #[test]
    fn no_hit_counts_with_collisions_off() {
        let mut damage = Damage {
            mode: DamageMode::Local,
            collisions: Collisions::Off,
            ..Damage::default()
        };
        assert_eq!(damage.hit(Zones::ALL, Fixed::from_int(1000)), None);
        damage.collisions = Collisions::On;
        assert!(damage.hit(Zones::ALL, Fixed::from_int(1000)).is_some());
    }

    /// Wrecked: every zone at its last level in the marks' order, every piece wrecked;
    /// mended: none.
    #[test]
    fn wreck_and_mend() {
        let mut damage = Damage::default();
        damage.wreck();
        let marks: Vec<(Zone, u8)> = damage.marks.iter().map(|m| (m.zone, m.level)).collect();
        assert_eq!(marks, MARK_ORDER.map(|zone| (zone, TOP_LEVEL)));
        assert!(
            damage
                .pieces
                .iter()
                .all(|p| p.state == WRECKED && p.hit_points == 0)
        );

        damage.mend();
        assert_eq!(damage.marks, []);
        assert_eq!(damage.pieces, Damage::default().pieces);
    }
}
