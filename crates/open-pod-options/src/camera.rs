// SPDX-License-Identifier: GPL-3.0-or-later

/// The modes the keys reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CameraMode {
    /// Mode 1: chase, far; single player.
    ChaseFar,
    /// Mode 3: on the bonnet.
    Bonnet,
    /// Mode 6: chase, near; single player.
    ChaseNear,
    /// Mode 4: chase, low; split screen, its start.
    SplitNear,
    /// Mode 5: chase, far and higher; split screen.
    SplitFar,
}

/// How many views the screen has: the camera keys cycle other modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Views {
    /// One player's.
    Single,
    /// Split screen's two.
    Split,
}

impl CameraMode {
    /// The mode a race starts with.
    #[must_use]
    pub const fn first(views: Views) -> Self {
        match views {
            Views::Single => Self::ChaseFar,
            Views::Split => Self::SplitNear,
        }
    }

    /// The mode kept from an earlier race on `views`: one of the other cycle starts it.
    #[must_use]
    pub const fn within(self, views: Views) -> Self {
        match (views, self) {
            (_, Self::Bonnet)
            | (Views::Single, Self::ChaseFar | Self::ChaseNear)
            | (Views::Split, Self::SplitNear | Self::SplitFar) => self,
            _ => Self::first(views),
        }
    }

    /// The next mode on the view's key, F2 or Insert: single player 1 → 3 → 6, split screen 3 → 4 →
    /// 5; a mode of the other cycle goes to the bonnet.
    #[must_use]
    pub const fn next(self, views: Views) -> Self {
        match (views, self) {
            (Views::Single, Self::Bonnet) => Self::ChaseNear,
            (Views::Single, Self::ChaseNear) => Self::ChaseFar,
            (Views::Split, Self::Bonnet) => Self::SplitNear,
            (Views::Split, Self::SplitNear) => Self::SplitFar,
            // 1 → 3, 5 → 3, and a mode of the other cycle.
            _ => Self::Bonnet,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::CameraMode::{Bonnet, ChaseFar, ChaseNear, SplitFar, SplitNear};
    use super::*;

    /// F2 and Insert cycle 1 → 3 → 6 alone, 3 → 4 → 5 in split screen; a mode of the other cycle
    /// goes to the bonnet.
    #[test]
    fn the_camera_keys_cycle_the_screens_modes() {
        let cycle = |views, from: CameraMode| {
            let mut modes = vec![from];
            for _ in 0..3 {
                modes.push(modes[modes.len() - 1].next(views));
            }
            modes
        };
        assert_eq!(
            cycle(Views::Single, ChaseFar),
            [ChaseFar, Bonnet, ChaseNear, ChaseFar]
        );
        assert_eq!(
            cycle(Views::Split, SplitNear),
            [SplitNear, SplitFar, Bonnet, SplitNear]
        );
        assert_eq!(ChaseNear.next(Views::Split), Bonnet);
        assert_eq!(SplitFar.next(Views::Single), Bonnet);
        assert_eq!(CameraMode::first(Views::Split), SplitNear);
    }

    /// A kept mode of the other cycle starts the screen's own; the bonnet is in both.
    #[test]
    fn a_kept_mode_of_the_other_cycle_starts_the_screens_own() {
        assert_eq!(SplitFar.within(Views::Single), ChaseFar);
        assert_eq!(ChaseNear.within(Views::Split), SplitNear);
        assert_eq!(ChaseNear.within(Views::Single), ChaseNear);
        assert_eq!(Bonnet.within(Views::Split), Bonnet);
    }
}
