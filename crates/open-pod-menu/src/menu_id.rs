// SPDX-License-Identifier: GPL-3.0-or-later
//! The menus by the menu file's ids: one table, both ways.

/// Declares [`MenuId`] from `id Name "doc"` rows: the variants, and the id of each.
macro_rules! menus {
    ($($id:literal $name:ident $doc:literal,)*) => {
        /// A menu of the menu file.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum MenuId {
            $(
                #[doc = $doc]
                $name,
            )*
            /// One the port has no name for.
            Shipped(i32),
        }

        impl MenuId {
            /// Its id in the menu file.
            #[must_use]
            pub const fn id(self) -> i32 {
                match self {
                    $(Self::$name => $id,)*
                    Self::Shipped(id) => id,
                }
            }
        }

        impl From<i32> for MenuId {
            fn from(id: i32) -> Self {
                match id {
                    $($id => Self::$name,)*
                    _ => Self::Shipped(id),
                }
            }
        }
    };
}

menus! {
    0 Main "The main menu.",
    1 Exit "The quit question.",
    3 ThreeLapsMore "Time Attack's three-lap results, their second page.",
    4 Results "A race's results.",
    5 GhostResults "Time Attack's results against a ghost.",
    6 FreeResults "Free practice's results.",
    7 ThreeLapsResults "Time Attack's three-lap results.",
    10 Options "The options.",
    13 Controls "The controls.",
    16 RaceMode "Single race, championship or Time Attack.",
    17 Tracks "The track menu.",
    18 TimeAttack "Time Attack's modes.",
    20 NextTrack "A championship's next track.",
    21 FirstTrack "A championship's first track.",
    24 Cars "The car menu.",
    25 CarSwap "The car swap.",
    26 Setup "The car setup.",
    32 Pause "The pause.",
    35 Records "The records.",
    40 ChampionshipStart "A championship's new or loaded start.",
    45 ChampionshipSave "A championship's save.",
    51 Lobby "The lobby.",
    53 Connection "The multiplayer connection.",
    54 Sessions "The network sessions.",
    60 Standings "A championship's standings.",
    70 Graphics "*Port:* the graphics settings.",
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every id comes back from its menu.
    #[test]
    fn ids_round_trip() {
        for id in -1..=1000 {
            assert_eq!(MenuId::from(id).id(), id);
        }
        assert_eq!(MenuId::from(17), MenuId::Tracks);
        assert_eq!(MenuId::from(2), MenuId::Shipped(2));
    }
}
