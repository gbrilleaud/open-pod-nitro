// SPDX-License-Identifier: GPL-3.0-or-later
//! The functions an option runs, by the menu file's ids: one table, both ways.

/// Declares [`Function`] from `id Name "SHIPPED_NAME"` rows: the variants, and the id of each.
macro_rules! functions {
    ($($(#[doc = $doc:literal])* $id:literal $name:ident $shipped:literal,)*) => {
        /// A function an option runs.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum Function {
            $(
                $(#[doc = $doc])*
                #[doc = concat!("`", $shipped, "` (", $id, ").")]
                $name,
            )*
            /// One the port has no name for.
            Shipped(u16),
        }

        impl Function {
            /// Its id in the menu file.
            pub(crate) const fn id(self) -> u16 {
                match self {
                    $(Self::$name => $id,)*
                    Self::Shipped(id) => id,
                }
            }
        }

        impl From<u16> for Function {
            fn from(id: u16) -> Self {
                match id {
                    $($id => Self::$name,)*
                    _ => Self::Shipped(id),
                }
            }
        }
    };
}

functions! {
    0 Nothing "RIEN",
    1 Quit "SORTIE",
    3 Resume "REPRISE_DU_JEU",
    4 SubMenu "SOUS_MENU",
    5 Back "MENU_PREC",
    12 BackToMainMenu "BACK_TO_MAIN_MENU",
    13 SingleRace "CHOIX_COURSE_SIMPLE",
    14 TimeAttackFree "CHOIX_TIME_ATTACK_FREE",
    15 TimeAttackThreeLaps "CHOIX_TIME_ATTACK_3LAPS",
    16 DifficultyEasy "DIFFICULTE_FACILE",
    17 DifficultyNormal "DIFFICULTE_MEDIUM",
    18 DifficultyHard "DIFFICULTE_DIFFICILE",
    19 ChampionshipSimple "CHOIX_MODE_COURSE_CHAMPIONNAT_SIMPLE",
    20 ChampionshipCustom "CHOIX_MODE_COURSE_CHAMPIONNAT_CUSTOM",
    21 ChampionshipRandom "CHOIX_MODE_COURSE_CHAMPIONNAT_RANDOM",
    25 OpenQuitConfirmation "INSTALLE_CONFIRMATION_SORTIE",
    36 OnePlayer "CHOIX_1_JOUEUR",
    41 SecondPlayerCar "CHOIX_VOITURE_JOUEUR2",
    42 OpenCarChoice "INSTALLE_INIT_CHOIX_VOITURES",
    43 InitMainMenu "INIT_MENU_0",
    44 InitCarSwap "INIT_REGLAGES_VOITURE",
    49 StartRace "LANCEMENT_COURSE",
    56 NextCar "CHOIX_VOITURE_SUIVANTE",
    57 PreviousCar "CHOIX_VOITURE_PRECEDENTE",
    64 CarsBack "MENU20_MENU_PREC",
    65 ChooseSingleRaceTrack "CHOIX_CIRCUIT_POUR_SINGLE_RACE",
    66 MirrorTrack "MIRROR_TRACK",
    /// Named the other way round in the file: it takes an opponent away.
    67 RemoveOpponent "INC_CONC",
    68 TimeAttackTwoPlayers "CHOIX_TIME_ATTACK_2_JOUEURS",
    69 LobbyMirrorTrack "MJ_MIRROR_TRACK",
    70 LobbyTracks17To32 "MJ_CIRCUITS_1732",
    73 Gearbox "CONDUITE_MANUAUTO",
    76 OpenTrackPreview "INSTALLE_AFFICHE_GRAPHIQUE_CIRCUIT",
    77 TimeAttackGhost "CHOIX_TIME_ATTACK_GHOST",
    78 PauseWithoutResume "INACTIVE_RESUME_GAME_DS_PAUSE_LINK",
    88 LobbyInit "MJ_INIT_ECRAN",
    89 LobbySingle "MJ_CHOIX_SINGLE",
    90 LobbyChampionship "MJ_CHOIX_CHAMP",
    91 LobbyDuel "MJ_CHOIX_DUEL",
    92 LobbyEasy "MJ_CHOIX_EASY",
    93 LobbyNormal "MJ_CHOIX_MEDIUM",
    94 LobbyHard "MJ_CHOIX_HARD",
    95 LobbySelectRace "MJ_SUPPRESSION_CIRCUIT",
    96 LobbyQuit "MJ_SORTIE",
    97 LobbyConnect "MJ_INSTALLE_COMM_MAITRE_ESCLAVES",
    98 LobbyNormalTracks "MJ_CHOIX_CLASSIQUE_ON",
    99 LobbyRandom "MJ_CHOIX_RANDOM_ON",
    100 LobbyCustom "MJ_CHOIX_CUSTOM_ON",
    101 LobbyPointsOrTime "MJ_CHOIX_POINTSTEMPS",
    102 LobbyDamageOff "MJ_CHOIX_DEGATSOFF",
    103 LobbyDamageGlobal "MJ_CHOIX_DEGATSGLOB",
    104 LobbyDamageLocal "MJ_CHOIX_DEGATSSECT",
    105 LobbyAddRace "MJ_EMPILE_CIRCUIT",
    106 LobbyDeleteRace "MJ_DEPILE_CIRCUIT",
    107 LobbyMoreCarTime "MJ_INC_TEMPS_VOITURE",
    108 LobbyLessCarTime "MJ_DEC_TEMPS_VOITURE",
    109 LobbyConfirmTrack "MJ_VALIDATION_CIRCUIT",
    111 LobbyNew "MJ_CHOIX_NEW",
    112 LobbyContinue "MJ_CHOIX_CONT",
    113 LobbyRandomTracks "MJ_CHOIX_TRACKS_ON",
    114 LobbyRandomCars "MJ_CHOIX_CARS_ON",
    115 LobbyRandomBoth "MJ_CHOIX_BOTH_ON",
    117 LobbyReady "MJ_OK_POUR_JOUER",
    118 LobbyName "MJ_NOM_COMMUNICATION",
    119 LobbySendMessage "MJ_ENVOIE_MESSAGE",
    120 LobbyEndList "MJ_FIN_EMPILEMENT",
    123 SplitScreenToggle "MJ_SPLIT_ONOFF",
    125 NetworkToggle "MJ_NETWORK_ONOFF",
    126 InternetToggle "MJ_INTERNET_ONOFF",
    /// Ubi Online's browser.
    127 UbiOnline "BROWSER_GENERAL",
    133 ChangePort "MJ_CHANGE_SOCKET_NUMBER",
    136 InitConnection "INIT_MENU_53",
    137 ConnectionBack "MJ_SORTIE_CHOIX_MODE_CONNEXION",
    140 ConnectionOk "MJ_VALIDE_MODECONNEXION",
    142 InitSessions "MJ_INIT_MENU54",
    143 JoinGame "MJ_JOIN_GAME",
    144 CreateGame "MJ_CREATE_GAME",
    145 EditSession "MJ_EDIT_SESSION",
    146 InitRaceResults "FC_INIT_SINGLERACE",
    147 InitGhostResults "FC_INIT_GHOST",
    148 InitFreeResults "FC_INIT_TAFREE",
    149 InitThreeLapsResults "FC_INIT_TA3LAPS",
    150 RaceResultsOk "FC_SINGLERACE_OK",
    151 GhostResultsOk "FC_GHOST_OK",
    152 FreeResultsOk "FC_TAFREE_OK",
    153 ThreeLapsResultsOk "FC_TA3LAPS_OK",
    154 TimeAttackMenu "CHOIX_MENU_TIME_ATTACK",
    155 GhostMode "TIME_ATTACK_GHOST_MODE",
    156 ChooseGhost "TIME_ATTACK_CHOIX_GHOST",
    157 ChampionshipRandomCars "CHOIX_MODE_COURSE_RANDOMCARS",
    158 ChampionshipRandomTracks "CHOIX_MODE_COURSE_RANDOMTRACK",
    159 TrackChosen "CHOIX_SELECTION_CAR_OU_TYPE",
    160 PauseAskConfirmation "PA_DEMANDE_CONFIRMATION",
    161 PauseYes "PA_YOU_SAY_YES",
    162 PauseNo "PA_YOU_SAY_NO",
    163 ChampionshipRestart "FCCHAMP_RESTART",
    164 ShowDriversRace "FCCHAMP_SHOW_PILOTSRANKINGS",
    165 ShowDriversOverall "FCCHAMP_SHOW_PILOTSGENERAL",
    166 ShowTeamsRace "FCCHAMP_SHOW_TEAMSRANKINGS",
    167 ShowTeamsOverall "FCCHAMP_SHOW_TEAMSGENERAL",
    168 StandingsOk "FCCHAMP_OK",
    169 TrackPreviewOk "VISUCIRCUIT_OK",
    170 InitStandings "INIT_MENU_FCCHAMP",
    171 StandingsContinue "FCCHAMP_CONTINUE",
    172 StandingsQuitToMainMenu "FCCHAMP_QUITMAINMENU",
    173 StandingsTrackPreview "FCCHAMP_INSTALLE_AFFICHE_GRAPHIQUE_CIRCUIT",
    174 OpenChampionshipLoad "INSTALLE_CHARGEMENT_CHAMPIONNAT",
    175 ChooseLoadSlot "CHOIX_SLOT_CHARGEMENT",
    176 SaveChampionship "SAUVE_CHAMPIONNAT",
    177 OpenChampionshipSave "INSTALLE_SAUVEGARDE_CHAMPIONNAT",
    178 InitSetup "INIT_ADVANCED_SETTINGS",
    179 SetupEditBox "AS_GERE_EDIT_BOX",
    180 SetupUp "AS_GERE_UP",
    181 SetupDown "AS_GERE_DOWN",
    182 SetupDefault "AS_MODELE_DEFAUT",
    183 SetupLoad "AS_PARAM_LOAD",
    184 SetupSave "AS_PARAM_SAVE",
    185 SetupTestTrack "AS_TEST_TRACK",
    186 SetupFiles "AS_FILE_MANAGE",
    187 SessionsBack "MJ_SORTIE_SESSIONS",
    188 LoadChampionship "CHARGE_CHAMPIONNAT",
    189 ChooseTrack "CHOIX_CIRCUIT",
    190 CustomDelete "CUSTOM_DELETE",
    191 CustomAdd "CUSTOM_ADD",
    192 TimeAttackBack "TIME_ATTACK_MENU_PREC",
    193 OpenTimeAttack "INSTALLE_CHOIX_TIME_ATTACK",
    194 GhostLoad "TIME_ATTACK_GHOST_LOAD",
    195 GhostExport "TIME_ATTACK_GHOST_EXPORT",
    196 GhostResultsLap "FC_GHOST_LAP",
    197 GhostResultsContinue "FC_GHOST_CONTINUE",
    199 InitOptions "INIT_MENU_OPTIONS",
    200 OptionsDifficulty "OP_DIFFICULTY_LEVEL",
    201 OptionsDamage "OP_DAMAGE_LEVEL",
    202 Music "OP_MUSIC",
    203 SoundEffects "OP_SOUND_FX",
    204 MusicPlay "OP_MANAGE_PLAY",
    205 MusicStop "OP_MANAGE_NOPLAY",
    /// Adds an opponent.
    206 AddOpponent "DEC_CONC",
    207 Volume "OP_VOLUME",
    208 SurroundOn "OP_DOLBY_ON",
    209 SurroundOff "OP_DOLBY_OFF",
    210 StereoNormal "OP_MANAGE_NORMAL_STEREO",
    211 StereoReversed "OP_MANAGE_REVERSE_STEREO",
    212 OptionsPlayer1 "OP_PLAYER_1",
    213 OptionsPlayer2 "OP_PLAYER_2",
    214 VolumeUp "OP_VOLUME_PLUS",
    215 VolumeDown "OP_VOLUME_MOINS",
    216 OptionsBack "OP_MENU_PREC",
    220 CarSwapQuit "QUITTER_LOAD_VOITURES",
    221 CarSwapSelect "SELECTION_NOUVELLE_VOITURE",
    222 CarSwapLeft "NLC_FLECHE_GAUCHE",
    223 CarSwapRight "NLC_FLECHE_DROITE",
    224 CarSwapReplace "NLC_BOUTON_REPLACE",
    225 CarSwapReset "NLC_BOUTON_RESET",
    226 LobbyTeamWord "MJ_CHANGE_PASSWORD",
    229 ControlsPlayer "OC_PLAYER",
    230 InitControls "INIT_CONFIG_CONTROLE",
    231 ControlsSecondPlayerBack "CC_BACK_PLAYER2",
    232 ControlsBack "CC_BACK_OPTIONS",
    236 BindAccelerate "CC_ACCELERATE",
    237 BindBrake "CC_BRAKE",
    238 BindGearUp "CC_GEAR_UP",
    239 BindGearDown "CC_GEAR_DOWN",
    240 BindTurnLeft "CC_TURN_LEFT",
    241 BindTurnRight "CC_TURN_RIGHT",
    242 InitRecords "INIT_ECRAN_RECORDS",
    243 RecordsQuit "QUIT_ECRAN_RECORDS",
    244 RecordsNext "MENU_RECORDS_NEXT",
    245 NewChampionshipTracks "PASSER_AU_MENU_17",
    246 NewChampionshipCars "PASSER_AU_MENU_24",
    247 RecordsFromTimeAttack "ACCES_AU_RECORDS_TA",
    248 RecordsFromMainMenu "ACCES_AU_RECORDS_MAIN",
    249 NewChampionship "FAIT_INIT_NEW_CHAMP",
    250 StandingsBackToMain "FCCHAMP_BACK2MAIN",
    251 Credits "VIEW_CREDITS",
    252 NextTracks "CHOIX_CIRCUITS_SUIVANTS",
    253 PreviousTracks "CHOIX_CIRCUITS_PRECEDENTS",
    254 ChampionshipTrackPreview "GOTO_CIRCUIT_VERT",
    255 SetupSplit "AS_SPECIAL_SPLIT",
    256 TimeAttackGo "TIME_ATTACK_GO",
    257 OpenRaceMode "INSTALLE_CHOIX_MODE_COURSE",
    259 ThreeLapsResultsContinue "FC_TA3LAPS_CONTINUE",
    /// *Port:* the graphics screen opens.
    300 InitGraphics "GR_INIT",
    /// *Port.*
    301 GraphicsLess "GR_LESS",
    /// *Port.*
    302 GraphicsMore "GR_MORE",
    /// *Port.*
    303 GraphicsOk "GR_OK",
    /// *Port.*
    304 GraphicsBack "GR_BACK",
    /// *Open-Pod Nitro:* the HD textures' button.
    305 NitroHd "GR_NITRO_HD",
    /// *Port:* copies the internet host's key again.
    310 CopyKey "LB_COPY_KEY",
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every id comes back from its function.
    #[test]
    fn ids_round_trip() {
        for id in 0..=u16::MAX {
            assert_eq!(Function::from(id).id(), id);
        }
        assert_eq!(Function::from(5), Function::Back);
        assert_eq!(Function::from(7), Function::Shipped(7));
    }
}
