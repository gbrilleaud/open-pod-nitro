// SPDX-License-Identifier: GPL-3.0-or-later
use glam::{Mat4, Vec3};
mod hud_view;

use open_pod_formats::car::DamageState;
use open_pod_formats::track::{Competitor, Environment, GridSlot, Track};
use open_pod_hud::GapRequests;
use open_pod_math::{Fixed, FixedMat3, FixedVec3};
use open_pod_mesh::{BodyDamage, CarPose, ShadowPose, WheelPose};
use open_pod_physics::{
    Action, AiDriver, AiShared, AiTrack, CHASSIS, Camera, CameraEvent, CameraMode, Car,
    CollisionWorld, Collisions, Controller, Difficulty, FrameClock, Gear, GraphPosition, Progress,
    Race, RaceMessage, RaceView, Racer, RacerKind, RankView, Ranking, RunKind, START_PHASE, Script,
    ScriptState, Scripting, Standing, TICK_DT, TrackObject, TrackObjects, TrackSound, Views,
    WHEELS, Way, collide_all,
};

use crate::audio::RaceAudio;
use crate::correction::{Correction, Fading};
use crate::countdown::{Beat, Countdown};
use crate::ghosts::{GhostCar, Ghosts};
use crate::human::{Driving, Human};
use crate::rivals::{AiState, Rival};
use crate::viewer::Viewer;
use open_pod_formats::records::Records;
use open_pod_menu::{BestLap, Finish, RaceResults, ResultRow, SecondResult};

/// Checks of the graph the wrong way before the sign shows.
const WRONG_WAY_SHOWN: u32 = 6;
/// How long "GO!" stays: a second. The game draws it once, as its countdown then ends.
const GO_TICKS: u32 = 60;
/// Player 1: the first human, the first racer and car. Ghosts and the autopilot are theirs.
pub(crate) const PLAYER: usize = 0;
/// km/h per unit/s, the game's factor for most languages.
const KMH: f32 = 3.6;
/// What the race start simulates of the camera before showing it: 2 s in steps of 3 ticks.
pub(crate) const SETTLE_STEPS: u32 = 40;
pub(crate) const SETTLE_DT: Fixed = Fixed::from_raw(TICK_DT.raw() * 3);
/// After the race, the computer drivers race on at most this long (300 s).
const RACE_ON: Fixed = Fixed::from_int(300);
/// A network race ends this long after its first human finished.
const NETWORK_END: Fixed = Fixed::from_int(60);

/// What a network race tells the views, beside the race messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Notice {
    /// These humans left, together: one machine's (`PQUIT1`, `PQUIT2`).
    Left(Vec<String>),
    /// A human of another machine finished, at this rank (`PRANKED`).
    Arrived { name: String, rank: u8 },
}

/// How the race ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Ending {
    /// Each human's 3 s after their finish; over when all are.
    #[default]
    Alone,
    /// 60 s after the first human's finish, for everyone: the seconds left.
    Network(Option<Fixed>),
}

/// A tick run for the first time, or again after a rollback (`net_race.rs`): then silent, and
/// what it tells is dropped, as its first run told it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TickRun {
    First,
    Again,
}

/// A car's place on the track graph as the rank update last saw it, and where it was checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GraphSeen {
    place: GraphPosition,
    checked_at: FixedVec3,
}

/// The race as of a tick, for a rollback to restore. The rest of the session stays: the race's
/// for good (track, world, scripts, AI lines) or the display's (sound, ghosts, frame clock, and
/// what the views have still to take).
#[derive(Clone)]
pub(crate) struct Snapshot {
    cars: Vec<Car>,
    humans: Vec<Human>,
    viewers: Vec<Viewer>,
    retired: Vec<usize>,
    ending: Ending,
    rivals: Vec<Rival>,
    ai: Option<AiShared>,
    ranking: Ranking,
    graph_places: Vec<Option<GraphSeen>>,
    objects: TrackObjects,
    object_poses: Vec<(Option<Mat4>, Option<Mat4>)>,
    object_sectors: Vec<Option<usize>>,
    ticks: u32,
    phase: StartMode,
    countdown: Countdown,
    go_shown: u32,
    race_time: Fixed,
    records: Records,
    ceilings: Vec<Option<Fixed>>,
    script_state: ScriptState,
}

impl Snapshot {
    /// As [`Session::checksum`].
    pub(crate) fn checksum(&self) -> u64 {
        digest(
            &self.cars,
            &self.objects,
            &self.ranking,
            &self.script_state,
            self.race_time,
            self.ticks,
        )
    }
}

/// What the views have still to take: a rollback keeps it.
struct Outbox {
    notices: Vec<Notice>,
    new_bests: Vec<NewBest>,
    /// By human: the announcements and gap requests.
    humans: Vec<(Vec<RaceMessage>, GapRequests)>,
}

/// The simulation's digest: the cars, the moving objects, the order, the chains' state and the
/// clock. It hashes their debug text, which holds every field, so nothing is left out by mistake.
fn digest(
    cars: &[Car],
    objects: &TrackObjects,
    ranking: &Ranking,
    script_state: &ScriptState,
    race_time: Fixed,
    ticks: u32,
) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    let text = format!("{cars:?}{objects:?}{ranking:?}{script_state:?}{race_time:?}{ticks}");
    text.hash(&mut hasher);
    hasher.finish()
}

/// Who sits in a racer's car. Racers are numbered humans first: with 2 humans, racer 3 is
/// `Rival(1)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Seat {
    Human(usize),
    Rival(usize),
}

impl Seat {
    fn of(racer: usize, humans: usize) -> Self {
        racer
            .checked_sub(humans)
            .map_or(Self::Human(racer), Self::Rival)
    }

    fn is_human(self) -> bool {
        matches!(self, Self::Human(_))
    }
}

/// A racer's race, if it has one.
fn race_in<'a>(humans: &'a [Human], rivals: &'a [Rival], racer: usize) -> Option<&'a Race> {
    match Seat::of(racer, humans.len()) {
        Seat::Human(k) => humans[k].race.as_ref(),
        Seat::Rival(k) => rivals.get(k)?.race.as_ref(),
    }
}

/// Whether a race's times are saved to the records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RecordsLock {
    Open,
    /// The `RACE` cheat's: nothing is saved.
    Locked,
}

/// Which computer drivers drive this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drivers {
    All,
    /// Those not finished: the race is over.
    StillRacing,
}

/// A record or best that fell, and whose name blinks for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum NewBest {
    Sector(String),
    Lap(String),
    /// The player's best lap of the session.
    Session(String),
    Total(String),
}

/// A time a racer ran in a tick, for the records.
enum Timed {
    Sector(usize, Fixed),
    Lap(Fixed, Vec<Fixed>),
    SessionBest,
    Total(Fixed, Vec<Fixed>, Vec<Vec<Fixed>>),
}

/// Whether one of `viewers` is `racer`'s own.
fn owns_view(viewers: &[Viewer], racer: usize) -> bool {
    viewers.iter().any(|v| v.owner == Some(racer))
}

/// Where a camera is, as floats in POD axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct View {
    pub(crate) pos: Vec3,
    pub(crate) right: Vec3,
    pub(crate) forward: Vec3,
    pub(crate) up: Vec3,
}

impl View {
    fn lerp(&self, next: &Self, blend: f32) -> Self {
        Self {
            pos: self.pos.lerp(next.pos, blend),
            right: self.right.lerp(next.right, blend).normalize_or_zero(),
            forward: self.forward.lerp(next.forward, blend).normalize_or_zero(),
            up: self.up.lerp(next.up, blend).normalize_or_zero(),
        }
    }
}

/// Cars driving on a track. Time comes in as frame durations, so everything here runs
/// without a window.
///
/// ```text
///  racer  0 … humans−1        humans … cars−1
///  cars   humans' cars         computer drivers' cars
///         humans[racer]        rivals[racer − humans]
/// ```
pub(crate) struct Session {
    /// Every car of the race: the humans' first, then the computer drivers' in racer order.
    pub(crate) cars: Vec<Car>,
    /// The human players, by car from the first.
    pub(crate) humans: Vec<Human>,
    /// What this machine shows, by view: every human's, but in a network race its own.
    pub(crate) viewers: Vec<Viewer>,
    /// The humans the computer drivers pace on, the first: in a network race the host's;
    /// else every one.
    pacers: Option<usize>,
    /// The humans who left a network race: shown as `-------`.
    pub(crate) retired: Vec<usize>,
    /// What the views have still to tell.
    notices: Vec<Notice>,
    ending: Ending,
    /// The computer drivers, by car after the humans'.
    pub(crate) rivals: Vec<Rival>,
    ai: Option<AiState>,
    /// The race order.
    pub(crate) ranking: Ranking,
    /// Each car's place on the track graph at the last rank update.
    graph_places: Vec<Option<GraphSeen>>,
    /// The decorations that move when hit.
    objects: TrackObjects,
    /// Per placement of [`Self::objects`], where the last two ticks had it; `None` once gone.
    object_poses: Vec<(Option<Mat4>, Option<Mat4>)>,
    /// Per placement, the sector its object is in as of the newest tick (`spheres[0]`): the game
    /// draws it with that sector.
    object_sectors: Vec<Option<usize>>,
    /// The track's event chains, the simulated track's.
    script: Script,
    /// What running them changed.
    script_state: ScriptState,
    /// The sounds of the race's start phase, for the audio to play with the first tick.
    start_sounds: Vec<TrackSound>,
    world: CollisionWorld,
    clock: FrameClock,
    pub(crate) ticks: u32,
    /// Counting down, or racing once the countdown is over.
    phase: StartMode,
    countdown: Countdown,
    /// Ticks "GO!" still shows.
    go_shown: u32,
    /// The car's sounds, if there are any to play.
    pub(crate) audio: Option<RaceAudio>,
    /// The race clock since the start: the HUD's without beacons.
    race_time: Fixed,
    /// The track's records for the race's difficulty, every racer's laps entered as they are run.
    pub(crate) records: Records,
    /// Whether the race's times are saved to the records: the `RACE` cheat locks them.
    pub(crate) records_lock: RecordsLock,
    /// The `CRASH` code's: off, no collisions and no damage, for this race.
    collisions: Collisions,
    /// The records and bests that fell since the HUD last took them.
    new_bests: Vec<NewBest>,
    /// A ghost run's ghosts and recording.
    pub(crate) ghosts: Ghosts,
    /// One player, or two taking turns: the HUD lowers its lap list.
    pub(crate) players: open_pod_hud::Players,
    /// Each car's camera ceiling from the track's events.
    ceilings: Vec<Option<Fixed>>,
    /// The lone view's camera moved per tick by its keys, distance and height (Ctrl+F / V,
    /// Ctrl+G / B).
    nudge: (Fixed, Fixed),
    /// By racer, the steps a rollback moved the cars by, fading as they are drawn
    /// (`correction.rs`): the display's, kept over a restore.
    corrections: Vec<Option<Correction>>,
}

/// How a view takes another racer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ViewSwitch {
    /// Ctrl+E: the camera takes the new car's ceiling.
    ByCar,
    /// Ctrl+R: the racer written straight, the camera left as it is.
    Direct,
}

/// How a session begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StartMode {
    /// With the start countdown, the car held until "GO!".
    Countdown,
    /// Racing at once.
    Racing,
}

impl Session {
    /// Player 1's car on its grid place: the session's first.
    #[cfg(test)]
    pub(crate) fn new(
        car: Car,
        world: CollisionWorld,
        grid: FixedVec3,
        forward: FixedVec3,
        start: StartMode,
    ) -> Self {
        let mut session = Self::without_humans(world, start);
        session.add_human(car, grid, forward);
        session
    }

    /// No car yet: the humans' and the computer drivers' come next. The demo's race has none of
    /// the humans'.
    pub(crate) fn without_humans(world: CollisionWorld, start: StartMode) -> Self {
        Self {
            cars: Vec::new(),
            humans: Vec::new(),
            viewers: Vec::new(),
            pacers: None,
            retired: Vec::new(),
            notices: Vec::new(),
            ending: Ending::Alone,
            rivals: Vec::new(),
            ai: None,
            ranking: Ranking::new(1),
            graph_places: Vec::new(),
            objects: TrackObjects::default(),
            object_poses: Vec::new(),
            object_sectors: Vec::new(),
            script: Script::default(),
            script_state: ScriptState::default(),
            start_sounds: Vec::new(),
            world,
            clock: FrameClock::default(),
            ticks: 0,
            phase: start,
            countdown: Countdown::default(),
            go_shown: 0,
            audio: None,
            race_time: Fixed::ZERO,
            records: Records::default(),
            records_lock: RecordsLock::Open,
            collisions: Collisions::On,
            new_bests: Vec::new(),
            ghosts: Ghosts::default(),
            players: open_pod_hud::Players::One,
            ceilings: Vec::new(),
            nudge: (Fixed::ZERO, Fixed::ZERO),
            corrections: Vec::new(),
        }
    }

    /// Another human's car on its grid place, before the computer drivers are added.
    pub(crate) fn add_human(&mut self, mut car: Car, grid: FixedVec3, forward: FixedVec3) {
        debug_assert!(self.rivals.is_empty(), "humans come first");
        car.place(grid, forward, &self.world);
        if self.phase == StartMode::Countdown {
            car.hold_for_countdown();
        }
        let human = self.humans.len();
        (self.viewers).push(Viewer::new(Some(human), human, &car, &self.world));
        self.humans.push(Human::new(&car, &self.world));
        self.cars.push(car);
    }

    /// A view of nobody's watching `racer`: the demo's.
    pub(crate) fn watch(&mut self, racer: usize) {
        let viewer = Viewer::new(None, racer, &self.cars[racer], &self.world);
        self.viewers.push(viewer);
    }

    /// Humans leave a network race together, a machine's: `-------` in the ranking, their race
    /// over, a notice of their names. Every machine retires them at the same tick.
    pub(crate) fn retire(&mut self, racers: &[usize]) {
        let mut names = Vec::new();
        for &racer in racers {
            if self.retired.contains(&racer) || racer >= self.humans.len() {
                continue;
            }
            self.retired.push(racer);
            let human = &mut self.humans[racer];
            if let Some(race) = &mut human.race {
                race.over = true;
            }
            names.push(human.name.clone());
        }
        if !names.is_empty() {
            self.notices.push(Notice::Left(names));
        }
    }

    /// A network race's end: 60 s after the first human's finish, everyone's race is over.
    fn end_network_race(&mut self) {
        let Ending::Network(left) = &mut self.ending else {
            return;
        };
        let finished = |race: &Race| race.progress.finish_time.is_some();
        match left {
            None => {
                let races = self.humans.iter().filter_map(|h| h.race.as_ref());
                if races.clone().any(finished) {
                    *left = Some(NETWORK_END);
                }
            }
            Some(seconds) => {
                *seconds -= TICK_DT;
                if *seconds <= Fixed::ZERO {
                    for race in self.humans.iter_mut().filter_map(|h| h.race.as_mut()) {
                        race.over = true;
                    }
                }
            }
        }
    }

    /// The first computer driver's racer.
    fn first_rival(&self) -> usize {
        self.humans.len()
    }

    fn seat(&self, racer: usize) -> Seat {
        Seat::of(racer, self.humans.len())
    }

    /// The humans this machine drives, by view.
    pub(crate) fn locals(&self) -> Vec<usize> {
        self.viewers.iter().filter_map(|v| v.owner).collect()
    }

    /// Whether this machine drives `racer`.
    fn is_local(&self, racer: usize) -> bool {
        owns_view(&self.viewers, racer)
    }

    /// Takes this frame's controls, by view, and duration, and runs the ticks that are due.
    pub(crate) fn frame(&mut self, driving: &[Driving], frame_micros: u64) {
        for (human, &driving) in self.locals().into_iter().zip(driving) {
            self.humans[human].drive(driving);
        }
        for _ in 0..self.clock.advance(frame_micros) {
            self.tick(TickRun::First);
        }
    }

    /// A network race's frame: how many ticks its duration makes due. The lockstep runs them
    /// with [`Self::step_tick`] once every human's controls are in.
    pub(crate) fn due_ticks(&mut self, frame_micros: u64) -> u32 {
        self.clock.advance(frame_micros)
    }

    /// One tick from every human's controls, by racer, after `leaving` retire.
    pub(crate) fn step_tick(&mut self, driving: &[Driving], leaving: &[usize], run: TickRun) {
        let told = (run == TickRun::Again).then(|| self.take_outbox());
        self.retire(leaving);
        for (human, &driving) in self.humans.iter_mut().zip(driving) {
            human.drive(driving);
        }
        self.tick(run);
        if let Some(told) = told {
            self.put_outbox(told);
        }
    }

    /// The race as of now.
    pub(crate) fn snapshot(&self) -> Snapshot {
        Snapshot {
            cars: self.cars.clone(),
            humans: self.humans.clone(),
            viewers: self.viewers.clone(),
            retired: self.retired.clone(),
            ending: self.ending,
            rivals: self.rivals.clone(),
            ai: self.ai.as_ref().map(|ai| ai.shared),
            ranking: self.ranking.clone(),
            graph_places: self.graph_places.clone(),
            objects: self.objects.clone(),
            object_poses: self.object_poses.clone(),
            object_sectors: self.object_sectors.clone(),
            ticks: self.ticks,
            phase: self.phase,
            countdown: self.countdown,
            go_shown: self.go_shown,
            race_time: self.race_time,
            records: self.records.clone(),
            ceilings: self.ceilings.clone(),
            script_state: self.script_state.clone(),
        }
    }

    /// The race back as of `snapshot`; what the views have still to take is kept.
    pub(crate) fn restore(&mut self, snapshot: &Snapshot) {
        let told = self.take_outbox();
        let snapshot = snapshot.clone();
        self.cars = snapshot.cars;
        self.humans = snapshot.humans;
        self.viewers = snapshot.viewers;
        self.retired = snapshot.retired;
        self.ending = snapshot.ending;
        self.rivals = snapshot.rivals;
        if let (Some(ai), Some(shared)) = (&mut self.ai, snapshot.ai) {
            ai.shared = shared;
        }
        self.ranking = snapshot.ranking;
        self.graph_places = snapshot.graph_places;
        self.objects = snapshot.objects;
        self.object_poses = snapshot.object_poses;
        self.object_sectors = snapshot.object_sectors;
        self.ticks = snapshot.ticks;
        self.phase = snapshot.phase;
        self.countdown = snapshot.countdown;
        self.go_shown = snapshot.go_shown;
        self.race_time = snapshot.race_time;
        self.records = snapshot.records;
        self.ceilings = snapshot.ceilings;
        self.script_state = snapshot.script_state;
        self.put_outbox(told);
    }

    fn take_outbox(&mut self) -> Outbox {
        Outbox {
            notices: std::mem::take(&mut self.notices),
            new_bests: std::mem::take(&mut self.new_bests),
            humans: (self.humans.iter_mut())
                .map(|h| {
                    let told = std::mem::take(&mut h.announcements);
                    (told, std::mem::take(&mut h.gap_requests))
                })
                .collect(),
        }
    }

    fn put_outbox(&mut self, told: Outbox) {
        self.notices = told.notices;
        self.new_bests = told.new_bests;
        for (human, (announcements, gaps)) in self.humans.iter_mut().zip(told.humans) {
            human.announcements = announcements;
            human.gap_requests = gaps;
        }
    }

    /// A digest of the simulation ([`digest`]): two machines in lockstep agree on it, tick for
    /// tick.
    #[cfg(test)]
    pub(crate) fn checksum(&self) -> u64 {
        digest(
            &self.cars,
            &self.objects,
            &self.ranking,
            &self.script_state,
            self.race_time,
            self.ticks,
        )
    }

    /// One tick of the race, in the game's order: the countdown, the cars, the camera
    /// events, the cameras, the sounds, the poses drawn.
    fn tick(&mut self, run: TickRun) {
        // The countdown runs on ticks, not on the PC's clock as the game's: the same start
        // everywhere.
        self.tick_countdown();
        for (human, car) in self.humans.iter_mut().zip(&self.cars) {
            human.keep_trails(car);
        }

        self.drive_cars();
        self.camera_events();
        self.update_cameras();
        if run == TickRun::First {
            self.update_audio();
        }
        self.advance_poses(run);
        self.place_objects();
        self.ticks += 1;
    }

    /// The race frame's order: every racer's tick, the repairs, the collisions; then the race's
    /// state.
    fn drive_cars(&mut self) {
        let humans = self.humans.len();
        let before: Vec<FixedVec3> = (self.cars[..humans].iter())
            .map(|car| car.parts[CHASSIS].pos)
            .collect();
        let steered = self.pilot_controls();
        for (racer, steered) in steered.into_iter().enumerate() {
            let human = &mut self.humans[racer];
            let (input, analog) = (human.latch.take(), human.latch.analog());
            match steered {
                Some(controls) => self.cars[racer].tick_steered(controls, &self.world, TICK_DT),
                None => self.cars[racer].tick_with(input, analog, &self.world, TICK_DT),
            }
            self.run_crossings(racer);
        }
        self.pilots_follow(&before);
        self.drive_rivals(Drivers::All);
        for car in &mut self.cars {
            let _ = car.repair(&self.world, TICK_DT);
        }
        // `CRASH` leaves out the cars' and the objects' collisions.
        if self.collisions == Collisions::On {
            collide_all(&mut self.cars, &self.world, TICK_DT);
            self.objects.update(&mut self.cars, &self.world, TICK_DT);
        }
        // The beacons the collisions pushed cars over: their chains run too.
        for racer in 0..self.cars.len() {
            self.run_crossings(racer);
        }
        self.answer_pushes();
        self.hand_overs();
        self.update_race();
    }

    /// The track's event chains, and the start phase's (`Depart`) run for the first racer: its
    /// sounds play with the first tick. The game runs it right after the start sound.
    pub(crate) fn set_script(&mut self, track: &Track) {
        self.script = Script::new(track);
        self.script_state = ScriptState::new(&self.script);
        let racer = Racer {
            kind: RacerKind::Human,
            lap: 0,
        };
        let start = (self.script).phase(START_PHASE, racer, &mut self.script_state);
        self.start_sounds = (start.into_iter())
            .filter_map(|action| match action {
                Action::Sound(sound) => Some(sound),
                _ => None,
            })
            .collect();
    }

    /// The sounds of the race's start phase.
    pub(crate) fn start_sounds(&self) -> &[TrackSound] {
        &self.start_sounds
    }

    /// The track's event chains: what the computer drivers' lines are wired to.
    pub(crate) fn script(&self) -> &Script {
        &self.script
    }

    /// The chains of a racer's crossings not run yet, as that racer.
    fn run_crossings(&mut self, racer: usize) {
        let as_racer = self.racer(racer);
        let mut scripting = Scripting {
            script: &self.script,
            state: &mut self.script_state,
        };
        let graph = self.world.graph.as_ref();
        scripting.run_crossings(&mut self.cars[racer], as_racer, graph);
    }

    /// A racer as the chains' conditions read it: human or not, and its lap.
    fn racer(&self, racer: usize) -> Racer {
        let kind = if self.seat(racer).is_human() {
            RacerKind::Human
        } else {
            RacerKind::Computer
        };
        let lap = self.race_of(racer).map_or(0, |race| race.progress.lap);
        Racer { kind, lap }
    }

    /// The events ran during the car's tick, before the camera's update: the car's ceiling, and the
    /// cameras watching it.
    fn camera_events(&mut self) {
        self.ceilings.resize(self.cars.len(), None);
        for (racer, car) in self.cars.iter().enumerate() {
            for effect in &car.effects {
                let Action::Camera(event) = effect.action else {
                    continue;
                };
                self.ceilings[racer] = match event {
                    CameraEvent::Ceiling(ceiling) => Some(ceiling),
                    CameraEvent::Free => None,
                };
                for viewer in self.viewers.iter_mut().filter(|v| v.watched == racer) {
                    viewer.camera.apply(event);
                }
            }
        }
    }

    /// The cameras follow their cars; the camera keys move a lone view's.
    fn update_cameras(&mut self) {
        if let [viewer] = &mut self.viewers[..] {
            viewer
                .camera
                .nudge(self.nudge, self.ceilings[viewer.watched]);
        }
        for viewer in &mut self.viewers {
            let car = &self.cars[viewer.watched];
            // A put-back cuts the view behind the car.
            if car.put_backs() != viewer.put_backs_seen {
                viewer.put_backs_seen = car.put_backs();
                viewer.camera.put_behind(car);
            }
            viewer.camera.update(car, &self.world, TICK_DT);
        }
    }

    /// The sounds, heard from the views' cameras: on a tick's first run only.
    fn update_audio(&mut self) {
        if let Some(audio) = self.audio.as_mut() {
            let (humans, rivals) = self.cars.split_at(self.humans.len());
            let listeners: Vec<(&Car, &Camera)> = (self.viewers.iter())
                .map(|viewer| (&self.cars[viewer.watched], &viewer.camera))
                .collect();
            audio.update(humans, &listeners, rivals);
        }
    }

    /// The humans' poses and views, the ghosts, the rivals' poses: what the frames blend.
    fn advance_poses(&mut self, run: TickRun) {
        for (human, car) in self.humans.iter_mut().zip(&self.cars) {
            advance_pose(car, &self.world, &mut human.roll, &mut human.pose);
        }
        for viewer in &mut self.viewers {
            viewer.view = (viewer.view.1, camera_view(&viewer.camera));
            let watched = &self.cars[viewer.watched];
            viewer.rear = (
                viewer.rear.1,
                pose_view(&open_pod_physics::rear_pose(watched)),
            );
        }
        if let Some(player) = self.humans.get(PLAYER)
            && run == TickRun::First
        {
            let lap = player.race.as_ref().map_or(0, |race| race.progress.lap);
            self.ghosts
                .tick(&self.cars[PLAYER], player.roll[0], lap, TICK_DT);
        }
        let first_rival = self.first_rival();
        for (rival, car) in self.rivals.iter_mut().zip(&self.cars[first_rival..]) {
            advance_pose(car, &self.world, &mut rival.roll, &mut rival.pose);
        }
    }

    /// The track's decorations that move when hit, at rest where they stand.
    pub(crate) fn add_objects(&mut self, environment: &Environment) {
        self.objects = TrackObjects::new(environment, &self.world);
        self.object_poses = vec![(None, None); self.objects.objects.len()];
        self.object_sectors = vec![None; self.objects.objects.len()];
        self.place_objects();
        for pose in &mut self.object_poses {
            pose.0 = pose.1;
        }
    }

    /// The newest tick's place of each object, by placement.
    fn place_objects(&mut self) {
        for pose in &mut self.object_poses {
            *pose = (pose.1, None);
        }
        self.object_sectors.fill(None);
        for object in &self.objects.objects {
            if let Some(pose) = self.object_poses.get_mut(object.placement) {
                pose.1 = Some(object_transform(object));
            }
            if let Some(sector) = self.object_sectors.get_mut(object.placement) {
                *sector = object.spheres.first().map(|sphere| sphere.sector);
            }
        }
    }

    /// The moving decorations to draw now, by placement: between the last two ticks, or
    /// `None` once off the track.
    pub(crate) fn object_transforms(&self) -> impl Iterator<Item = Option<Mat4>> + '_ {
        let blend = self.clock.blend();
        self.object_poses.iter().map(move |&(before, now)| {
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

    /// The sector each moving decoration is drawn with, by placement; `None` once gone.
    pub(crate) fn object_sectors(&self) -> &[Option<usize>] {
        &self.object_sectors
    }

    /// The computer drivers and their cars, each on its grid slot and with its `race`.
    pub(crate) fn add_rivals<'g>(
        &mut self,
        track: AiTrack,
        difficulty: Difficulty,
        entries: Vec<(Car, &Competitor)>,
        grid: impl IntoIterator<Item = &'g GridSlot>,
        race: Option<&Race>,
    ) {
        for ((mut car, competitor), slot) in entries.into_iter().zip(grid) {
            car.place(slot.position, slot.forward, &self.world);
            if self.phase == StartMode::Countdown {
                car.hold_for_countdown();
            }
            let driver = AiDriver::new(competitor, &car, &track, self.world.graph.as_ref());
            let pose = car_pose(&car, &self.world, &[0.0; WHEELS]);
            self.rivals.push(Rival {
                name: competitor.name.clone(),
                driver,
                race: race.cloned(),
                roll: [0.0; WHEELS],
                pose: (pose, pose),
                answered: 0,
            });
            self.cars.push(car);
        }
        self.ai = Some(AiState {
            track,
            shared: AiShared::default(),
            difficulty,
        });
    }

    /// The tick's hand-overs: humans' cars change driver.
    fn hand_overs(&mut self) {
        let humans = &self.cars[..self.humans.len()];
        let hand_overs: Vec<(usize, Controller)> = (humans.iter().enumerate())
            .flat_map(|(human, car)| {
                car.effects
                    .iter()
                    .filter_map(move |effect| match effect.action {
                        Action::HandOver(to) => Some((human, to)),
                        _ => None,
                    })
            })
            .collect();
        for (human, to) in hand_overs {
            self.hand_over(human, to);
        }
    }

    /// `Fin Dep L` gives a human's car back to the player; `Fin Course` hands it to a computer
    /// driver without level or attacks, if the race has driving lines.
    fn hand_over(&mut self, human: usize, to: Controller) {
        match to {
            Controller::Human => {
                // The car goes on from the computer driver's place, as from the original's one.
                if let Some(pilot) = self.humans[human].pilot.take()
                    && let Some(place) = pilot.graph_position()
                {
                    self.cars[human].graph_position = Some(place);
                }
            }
            Controller::Computer => {
                let Some(ai) = &self.ai else { return };
                if self.humans[human].pilot.is_some() {
                    return;
                }
                let bare = Competitor {
                    name: String::new(),
                    level: 0,
                    behaviour: 0,
                    car: None,
                    attacks: Vec::new(),
                };
                let graph = self.world.graph.as_ref();
                let pilot = AiDriver::new(&bare, &self.cars[human], &ai.track, graph);
                self.humans[human].pilot = Some(pilot);
            }
        }
    }

    /// Puts a computer driver at player 1's wheel: the level's first competitor, along the
    /// track's driving line. `false` when the track has none.
    pub(crate) fn engage_autopilot(&mut self, track: &Track, difficulty: Difficulty) -> bool {
        if self.humans.is_empty() {
            return false;
        }
        let level = difficulty.track_level();
        let lines = track
            .forward
            .difficulties
            .get(level)
            .and_then(|level| level.driving_lines.as_ref());
        let competitor = track.competitors.get(level).and_then(|list| list.first());
        let (Some(lines), Some(competitor)) = (lines, competitor) else {
            return false;
        };
        let ai = self.ai.get_or_insert_with(|| AiState {
            track: AiTrack::new(&self.script, lines),
            shared: AiShared::default(),
            difficulty,
        });
        self.humans[PLAYER].pilot = Some(AiDriver::new(
            competitor,
            &self.cars[PLAYER],
            &ai.track,
            self.world.graph.as_ref(),
        ));
        true
    }

    /// Per human, the controls of the computer driver at the wheel for this tick, its wheels
    /// steered.
    fn pilot_controls(&mut self) -> Vec<Option<open_pod_physics::Input>> {
        let moment = self.moment();
        let mut controls = vec![None; self.humans.len()];
        let Some(ai) = self.ai.as_mut() else {
            return controls;
        };
        let view = moment.view(&self.world, &ai.track, ai.difficulty);
        for (racer, human) in self.humans.iter_mut().enumerate() {
            if let Some(pilot) = &mut human.pilot {
                let input = pilot.steer(racer, &mut self.cars, &view, &mut ai.shared, TICK_DT);
                controls[racer] = Some(input);
            }
        }
        controls
    }

    /// The computer drivers at humans' wheels follow the line past the tick's crossings; the
    /// humans' cars began the tick at `before`.
    fn pilots_follow(&mut self, before: &[FixedVec3]) {
        let moment = self.moment();
        let Some(ai) = self.ai.as_ref() else { return };
        let view = moment.view(&self.world, &ai.track, ai.difficulty);
        for (racer, human) in self.humans.iter_mut().enumerate() {
            if let Some(pilot) = &mut human.pilot {
                pilot.follow(racer, &self.cars, &view, before[racer], TICK_DT);
            }
        }
    }

    /// The race now, as the computer drivers read it.
    fn moment(&self) -> Moment {
        Moment {
            standings: self.standings(),
            laps: self.laps(),
            countdown: self.phase == StartMode::Countdown,
            shortcut_reveals: self.script_state.shortcut_reveals(),
        }
    }

    /// Each racer's rank and lap, as the rubber band reads them.
    fn standings(&self) -> Vec<Standing> {
        (0..self.cars.len())
            .map(|r| Standing {
                rank: self.ranking.rank(r),
                lap: self.race_of(r).map_or(0, |race| race.progress.lap),
            })
            .collect()
    }

    /// A racer's progress in the race.
    pub(crate) fn progress_of(&self, racer: usize) -> Option<&open_pod_physics::Progress> {
        self.race_of(racer).map(|race| &race.progress)
    }

    fn race_of(&self, racer: usize) -> Option<&Race> {
        race_in(&self.humans, &self.rivals, racer)
    }

    /// The first racer's race, player 1's: the run's kind, laps and records.
    pub(crate) fn race(&self) -> Option<&Race> {
        self.race_of(PLAYER)
    }

    fn laps(&self) -> u8 {
        self.race()
            .map_or(open_pod_physics::DEFAULT_LAPS, Race::laps)
    }

    fn drive_rivals(&mut self, drivers: Drivers) {
        let moment = self.moment();
        let field = self.field();
        let racers: Vec<Racer> = (0..self.cars.len()).map(|r| self.racer(r)).collect();
        let Some(AiState {
            track,
            shared,
            difficulty,
        }) = &mut self.ai
        else {
            return;
        };
        let humans = self.humans.len();
        let order = self.ranking.order();
        let view = moment.view(&self.world, track, *difficulty);
        for (k, rival) in self.rivals.iter_mut().enumerate() {
            let me = humans + k;
            if drivers == Drivers::StillRacing && rival_finished(rival) {
                continue;
            }
            // The reveals as of now: an earlier car's chains may have made one this tick.
            let view = RaceView {
                reference: reference(k, field, order),
                shortcut_reveals: self.script_state.shortcut_reveals(),
                ..view
            };
            let driven = (rival.driver).drive(me, &mut self.cars, &view, shared, TICK_DT);
            let mut scripting = Scripting {
                script: &self.script,
                state: &mut self.script_state,
            };
            let graph = self.world.graph.as_ref();
            scripting.run_crossings(&mut self.cars[me], racers[me], graph);
            let view = RaceView {
                shortcut_reveals: self.script_state.shortcut_reveals(),
                ..view
            };
            (rival.driver).follow(me, &self.cars, &view, driven.before, driven.dt);
            rival.answered = self.cars[me].effects.len();
        }
    }

    /// The beacons a collision pushed a computer driver's car over: their events run too.
    fn answer_pushes(&mut self) {
        let moment = self.moment();
        let Some(ai) = &self.ai else { return };
        let humans = self.humans.len();
        let field = self.field();
        let order = self.ranking.order();
        let view = moment.view(&self.world, &ai.track, ai.difficulty);
        for (k, (rival, car)) in self.rivals.iter_mut().zip(&self.cars[humans..]).enumerate() {
            let pushed = &car.effects[rival.answered.min(car.effects.len())..];
            let view = RaceView {
                reference: reference(k, field, order),
                ..view
            };
            rival.driver.on_crossings(humans + k, car, pushed, &view);
        }
    }

    fn field(&self) -> Field {
        let humans = self.humans.len();
        Field {
            humans,
            rivals: self.rivals.len(),
            pacers: self.pacers.unwrap_or(humans),
            watched: match &self.viewers[..] {
                [] => [PLAYER; 2],
                [one] => [one.watched; 2],
                [first, second, ..] => [first.watched, second.watched],
            },
        }
    }

    /// The world, for tests that need its beacons.
    #[cfg(test)]
    pub(crate) fn world_for_tests(&self) -> CollisionWorld {
        self.world.clone()
    }

    fn tick_countdown(&mut self) {
        if self.phase == StartMode::Racing {
            return;
        }
        self.clear_stuck_timers();

        let Some(beat) = self.countdown.tick() else {
            return;
        };
        if let Some(audio) = &mut self.audio {
            audio.countdown(beat);
        }
        if beat == Beat::Go {
            self.go();
        }
    }

    /// "GO!": the cars are free, their stuck timers and the drivers' cleared, and the race clock
    /// starts.
    fn go(&mut self) {
        self.phase = StartMode::Racing;
        for car in &mut self.cars {
            car.go();
        }
        self.clear_stuck_timers();
        self.go_shown = GO_TICKS;
    }

    /// The drivers' stuck timers, cleared on every countdown tick as the game does every
    /// countdown frame: held on the grid, they would reverse after 2 s.
    fn clear_stuck_timers(&mut self) {
        for rival in &mut self.rivals {
            rival.driver.clear_stuck();
        }
        for pilot in self.humans.iter_mut().filter_map(|h| h.pilot.as_mut()) {
            pilot.clear_stuck();
        }
    }

    /// The test drive's start: racing at once, without countdown and "GO!".
    pub(crate) fn start_at_once(&mut self) {
        self.go();
        self.go_shown = 0;
    }

    fn update_race(&mut self) {
        self.go_shown = self.go_shown.saturating_sub(1);
        if self.phase == StartMode::Countdown {
            return;
        }
        self.race_time += TICK_DT;
        let humans = self.humans.len();
        let mut counted = Vec::new();
        let mut times = Vec::new();
        let mut arrived = Vec::new();
        for (racer, car) in self.cars.iter().enumerate() {
            let seat = Seat::of(racer, humans);
            let (race, heard) = match seat {
                Seat::Human(k) => {
                    let human = &mut self.humans[k];
                    (human.race.as_mut(), Some(&mut human.announcements))
                }
                Seat::Rival(k) => (self.rivals[k].race.as_mut(), None),
            };
            let Some(race) = race else { continue };
            let before = (race.progress.lap, race.progress.sector);
            let laps_before = race.progress.lap_times.len();
            let splits_before: usize = race.progress.splits.iter().map(Vec::len).sum();
            let best_before = race.best_lap;
            let finished_before = race.progress.finish_time.is_some();
            race.update(&car.effects, TICK_DT);
            if (race.progress.lap, race.progress.sector) != before {
                counted.push(racer);
            }
            let p = &race.progress;
            let splits = p
                .splits
                .iter()
                .flat_map(|lap| lap.iter().copied().enumerate())
                .skip(splits_before);
            times.extend(splits.map(|(sector, time)| (racer, Timed::Sector(sector, time))));
            for (k, &lap) in p.lap_times.iter().enumerate().skip(laps_before) {
                let splits = p.splits.get(k).cloned().unwrap_or_default();
                times.push((racer, Timed::Lap(lap, splits)));
            }
            if seat.is_human() && race.best_lap != best_before {
                times.push((racer, Timed::SessionBest));
            }
            if let Some(total) = p.finish_time.filter(|_| !finished_before) {
                if seat.is_human() && !owns_view(&self.viewers, racer) {
                    arrived.push(racer);
                }
                times.push((
                    racer,
                    Timed::Total(total, p.lap_times.clone(), p.splits.clone()),
                ));
            }
            if let Some(heard) = heard {
                heard.extend(race.messages.iter().copied());
            }
        }
        // Every racer's sectors, laps and total enter the records as they are run; a new first
        // place blinks its holder on the HUD.
        for (racer, time) in times {
            let name = self.name_of(racer).to_owned();
            let (rank, best) = match time {
                Timed::Sector(sector, split) => (
                    self.records.insert_sector(sector, &name, split),
                    NewBest::Sector(name),
                ),
                Timed::Lap(lap, splits) => (
                    self.records.insert_lap(&name, lap, &splits),
                    NewBest::Lap(name),
                ),
                Timed::SessionBest => (Some(1), NewBest::Session(name)),
                Timed::Total(total, laps, splits) => (
                    self.records.insert_total(&name, total, &laps, &splits),
                    NewBest::Total(name),
                ),
            };
            if rank == Some(1) {
                self.new_bests.push(best);
            }
        }
        self.end_network_race();
        self.update_ranks_on_the_graph();
        // Ranks change at counted crossings.
        for racer in counted {
            // Borrows the humans and rivals beside the ranking: no copy of every car's progress.
            let progress: Option<Vec<&Progress>> = (0..self.cars.len())
                .map(|r| race_in(&self.humans, &self.rivals, r).map(|race| &race.progress))
                .collect();
            if let Some(progress) = progress {
                self.ranking.counted(racer, &progress);
            }
            // The gap messages: a human's to the car ahead, and the car just behind a human's.
            if Seat::of(racer, humans).is_human() && self.attack_gap_due(racer) {
                let asked = &mut self.humans[racer].gap_requests;
                (asked.ahead, asked.behind) = (true, self.ghosts.ghost_run());
            }
            let rank = usize::from(self.ranking.rank(racer));
            if Seat::of(racer, humans).is_human() && rank > 1 {
                self.humans[racer].gap_requests.ahead = true;
            }
            if let Some(ahead) = rank.checked_sub(2).map(|k| self.ranking.order()[k])
                && Seat::of(ahead, humans).is_human()
            {
                self.humans[ahead].gap_requests.behind = true;
            }
        }
        self.tell_arrivals(arrived);
    }

    /// Another machine's humans home: every view hears of it, with their rank.
    fn tell_arrivals(&mut self, racers: Vec<usize>) {
        if !matches!(self.ending, Ending::Network(_)) {
            return;
        }
        for racer in racers {
            let name = self.name_of(racer).to_owned();
            let rank = self.ranking.rank(racer);
            self.notices.push(Notice::Arrived { name, rank });
        }
    }

    /// Whether a human's crossing just counted asks for Time Attack's gap message: every
    /// checkpoint, and the line once a lap is done.
    fn attack_gap_due(&self, human: usize) -> bool {
        let Some(race) = &self.humans[human].race else {
            return false;
        };
        let p = &race.progress;
        match race.kind() {
            RunKind::Race => false,
            _ if p.sector > 0 => true,
            RunKind::TimeAttack => p.lap > 1,
            RunKind::FreePractice => race.practice_lap().is_some_and(|lap| lap > 1),
        }
    }

    /// The gap messages the race asked for a human since the last call: to the car ahead,
    /// behind.
    pub(crate) fn take_gap_requests(&mut self, human: usize) -> GapRequests {
        std::mem::take(&mut self.humans[human].gap_requests)
    }

    /// The running rank update at each unfinished racer's check of the track graph: a step on,
    /// against those ahead; a step back, against those behind. A check that does not step on
    /// also runs the update for a human and for the car just behind one, as places alone may
    /// leave a side-by-side overtake unseen. So an overtake shows at once.
    fn update_ranks_on_the_graph(&mut self) {
        let Some(graph) = &self.world.graph else {
            return;
        };
        self.graph_places.resize(self.cars.len(), None);
        let humans = self.humans.len();
        let finished = |s: &Self, r: usize| {
            s.race_of(r)
                .is_some_and(|race| race.progress.finish_time.is_some())
        };
        for racer in 0..self.cars.len() {
            let now = self.graph_seen(racer);
            let before = std::mem::replace(&mut self.graph_places[racer], now);
            let (Some(now), Some(before)) = (now, before) else {
                continue;
            };
            if now.checked_at == before.checked_at || finished(self, racer) {
                continue;
            }
            let way = (now.place != before.place).then(|| Way::of(graph, before.place, now.place));
            let near_human = Seat::of(racer, humans).is_human() || {
                let rank = usize::from(self.ranking.rank(racer));
                rank > 1 && {
                    let ahead = self.ranking.order()[rank - 2];
                    Seat::of(ahead, humans).is_human() && !finished(self, ahead)
                }
            };
            if way.is_none() && !near_human {
                continue;
            }
            let progress: Option<Vec<Progress>> = (0..self.cars.len())
                .map(|r| self.race_of(r).map(|race| race.progress.clone()))
                .collect();
            let Some(progress) = progress else { return };
            let views: Vec<RankView<'_>> = progress
                .iter()
                .zip(&self.cars)
                .enumerate()
                .map(|(r, (progress, car))| RankView {
                    progress,
                    at: self.graph_seen(r).map(|seen| seen.place),
                    position: car.pos,
                })
                .collect();
            let mut passes = Vec::new();
            if way == Some(Way::Back) {
                passes = self.ranking.update_back(racer, &views, graph, 0..humans);
            }
            if way == Some(Way::Forward) || near_human {
                passes.extend(self.ranking.update(racer, &views, graph, 0..humans));
            }
            // A pass drops the moving racer's request for the gap ahead and the other's for the
            // gap behind, whichever way it went.
            for (moving, other) in passes {
                if let Some(human) = self.humans.get_mut(moving) {
                    human.gap_requests.ahead = false;
                }
                if let Some(human) = self.humans.get_mut(other) {
                    human.gap_requests.behind = false;
                }
            }
        }
    }

    /// A racer's place on the track graph as the ranking reads it, and where it was checked. A
    /// computer driver at the wheel, a human's too, keeps its own, as the original's single place,
    /// looked at every tick: the car's lags behind (`Graph::follow` at the wrong-way checks).
    fn graph_seen(&self, racer: usize) -> Option<GraphSeen> {
        let car = &self.cars[racer];
        let driver = match self.seat(racer) {
            Seat::Rival(k) => self.rivals.get(k).map(|rival| &rival.driver),
            Seat::Human(k) => self.humans[k].pilot.as_ref(),
        };
        match driver {
            Some(driver) => Some(GraphSeen {
                place: driver.graph_position()?,
                checked_at: car.pos,
            }),
            None => Some(GraphSeen {
                place: car.graph_position?,
                checked_at: car.graph_checked_at(),
            }),
        }
    }

    /// What the race announced to a human since the last call: for the HUD's messages.
    pub(crate) fn take_announcements(&mut self, human: usize) -> Vec<RaceMessage> {
        std::mem::take(&mut self.humans[human].announcements)
    }

    /// The cameras the race starts with, by view, settled behind their cars as the first.
    pub(crate) fn start_cameras(&mut self, modes: &[CameraMode]) {
        for (viewer, &mode) in self.viewers.iter_mut().zip(modes) {
            let car = &self.cars[viewer.watched];
            if mode == viewer.camera.mode {
                continue;
            }
            let ceiling = self.ceilings.get(viewer.watched).copied().flatten();
            viewer.camera.set_mode(mode, ceiling);
            viewer.camera.whole_units();
            for _ in 0..SETTLE_STEPS {
                viewer.camera.update(car, &self.world, SETTLE_DT);
            }
            let view = camera_view(&viewer.camera);
            viewer.view = (view, view);
        }
    }

    /// The racer a view watches: its owner's, or another the view keys chose.
    pub(crate) fn watched(&self, view: usize) -> usize {
        self.viewers[view].watched
    }

    /// A view watches the next racer, after the last the first.
    pub(crate) fn watch_next(&mut self, view: usize, switch: ViewSwitch) {
        if let Some(viewer) = self.viewers.get(view) {
            let racer = (viewer.watched + 1) % self.cars.len();
            self.watch_racer(view, racer, switch);
        }
    }

    /// A view watches `racer`.
    pub(crate) fn watch_racer(&mut self, view: usize, racer: usize, switch: ViewSwitch) {
        self.ceilings.resize(self.cars.len(), None);
        let Some(viewer) = self.viewers.get_mut(view) else {
            return;
        };
        let from = viewer.watched;
        viewer.watched = racer;
        viewer.put_backs_seen = self.cars[viewer.watched].put_backs();
        if switch == ViewSwitch::ByCar {
            viewer
                .camera
                .follow(self.ceilings[from], self.ceilings[viewer.watched]);
        }
    }

    /// A view's camera.
    pub(crate) fn camera(&self, view: usize) -> &Camera {
        &self.viewers[view].camera
    }

    /// A view's next camera in the cycle of `views`.
    pub(crate) fn next_camera(&mut self, view: usize, views: Views) {
        let next: CameraMode = self.viewers[view].camera.mode.next(views);
        self.set_camera(view, next);
    }

    /// A view's camera in `mode`, under the watched car's ceiling.
    pub(crate) fn set_camera(&mut self, view: usize, mode: CameraMode) {
        let viewer = &mut self.viewers[view];
        let ceiling = self.ceilings.get(viewer.watched).copied().flatten();
        viewer.camera.set_mode(mode, ceiling);
    }

    /// A human's car back on the track. The display does not blend across the jump.
    pub(crate) fn respawn(&mut self, human: usize) {
        self.cars[human].respawn(&self.world);
        let player = &mut self.humans[human];
        let pose = car_pose(&self.cars[human], &self.world, &player.roll);
        player.pose = (pose, pose);
    }

    /// The quads of a human's skid marks to draw, in POD axes.
    pub(crate) fn skid_mark_quads(&self, human: usize) -> &[[[f32; 3]; 4]] {
        &self.humans[human].shown_marks
    }

    /// The quads of a human's smoke to draw, in POD axes, corners with their alpha.
    pub(crate) fn smoke_quads(&self, human: usize) -> &[[([f32; 3], u8); 4]] {
        &self.humans[human].shown_smoke
    }

    /// Whether the watched car shows from a view's camera.
    pub(crate) fn shows_car(&self, view: usize) -> bool {
        !self.viewers[view].camera.hides_car()
    }

    /// A human's car to draw now, between the last two ticks.
    pub(crate) fn car_pose(&self, human: usize) -> CarPose {
        let pose = &self.humans[human].pose;
        self.corrected_pose(human, pose.0.lerp(&pose.1, self.clock.blend()))
    }

    /// `pose` of `racer` moved by what is left of its correction.
    fn corrected_pose(&self, racer: usize, pose: CarPose) -> CarPose {
        match self.corrections.get(racer) {
            Some(Some(correction)) => correction.apply(&pose),
            _ => pose,
        }
    }

    /// Every car as drawn now, by racer.
    pub(crate) fn shown_poses(&self) -> Vec<CarPose> {
        let humans = (0..self.humans.len()).map(|h| self.car_pose(h));
        humans
            .chain(self.rival_poses().map(|(pose, _)| pose))
            .collect()
    }

    /// After a rollback: each car not driven here glides from `shown`, where it was drawn
    /// before, to where it is now (`correction.rs`). Ours follow their cameras.
    pub(crate) fn correct(&mut self, shown: &[CarPose]) {
        let blend = self.clock.blend();
        let humans = self.humans.iter().map(|h| h.pose);
        let fresh: Vec<CarPose> = (humans.chain(self.rivals.iter().map(|r| r.pose)))
            .map(|pose| pose.0.lerp(&pose.1, blend))
            .collect();
        self.corrections = (fresh.iter().zip(shown).enumerate())
            .map(|(racer, (fresh, shown))| {
                if self.is_local(racer) {
                    None
                } else {
                    Correction::between(shown, fresh)
                }
            })
            .collect();
    }

    /// The racers whose cars are drawn corrected.
    #[cfg(test)]
    pub(crate) fn corrected(&self) -> Vec<usize> {
        (self.corrections.iter().enumerate())
            .filter(|(_, correction)| correction.is_some())
            .map(|(racer, _)| racer)
            .collect()
    }

    /// The corrections `micros` later.
    pub(crate) fn fade_corrections(&mut self, micros: u64) {
        for slot in &mut self.corrections {
            if let Some(correction) = slot
                && correction.fade(micros) == Fading::Gone
            {
                *slot = None;
            }
        }
    }

    /// The same as of the newest tick.
    pub(crate) fn latest_car_pose(&self, human: usize) -> CarPose {
        self.humans[human].pose.1
    }

    /// Every car as of the newest tick, by racer.
    pub(crate) fn latest_poses(&self) -> impl Iterator<Item = CarPose> + '_ {
        let humans = (0..self.humans.len()).map(|h| self.latest_car_pose(h));
        humans.chain(self.latest_rival_poses().map(|(pose, _)| pose))
    }

    /// A view's camera direction as of the newest tick, in POD axes.
    pub(crate) fn latest_view_forward(&self, view: usize) -> [f32; 3] {
        self.viewers[view].view.1.forward.to_array()
    }

    /// The sector a view's draw loop starts from: the watched car's stored one, the
    /// rear right wheel's.
    pub(crate) fn viewed_sector(&self, view: usize) -> Option<usize> {
        self.cars[self.watched(view)].parts[1].sector
    }

    /// A view's camera to draw from now.
    pub(crate) fn view(&self, view: usize) -> View {
        let view = &self.viewers[view].view;
        view.0.lerp(&view.1, self.clock.blend())
    }

    /// The watched car's heading for a view's wrong-way sign.
    pub(crate) fn heading(&self, view: usize) -> open_pod_mesh::Heading {
        if self.cars[self.watched(view)].wrong_way >= WRONG_WAY_SHOWN {
            open_pod_mesh::Heading::Wrong
        } else {
            open_pod_mesh::Heading::Right
        }
    }

    /// A racer's body as damage left it: each piece's mesh state, and the shadow halves, which show
    /// damaged once their zones' mark levels sum above 3.
    pub(crate) fn body_damage(&self, racer: usize) -> BodyDamage {
        body_damage(&self.cars[racer])
    }

    /// The racers `LABEL` names in a view watching `watched`: every other one, with the place of
    /// its chassis now.
    pub(crate) fn others(&self, watched: usize) -> Vec<(&str, Vec3)> {
        let humans = (0..self.humans.len()).map(|h| self.car_pose(h));
        let poses = humans.chain(self.rival_poses().map(|(pose, _)| pose));
        poses
            .enumerate()
            .filter(|&(racer, _)| racer != watched)
            .map(|(racer, pose)| (self.name_of(racer), Vec3::from(pose.chassis)))
            .collect()
    }

    /// A racer's name in the ranking.
    fn name_of(&self, racer: usize) -> &str {
        match self.seat(racer) {
            Seat::Human(k) => &self.humans[k].name,
            Seat::Rival(k) => &self.rivals[k].name,
        }
    }

    /// The computer drivers' cars to draw now: pose and body.
    pub(crate) fn rival_poses(&self) -> impl Iterator<Item = (CarPose, BodyDamage)> + '_ {
        let blend = self.clock.blend();
        let first = self.first_rival();
        (self.rivals.iter().zip(&self.cars[first..]).enumerate()).map(move |(k, (rival, car))| {
            let pose = self.corrected_pose(first + k, rival.pose.0.lerp(&rival.pose.1, blend));
            (pose, body_damage(car))
        })
    }

    /// The ghosts between the last two ticks.
    pub(crate) fn ghost_poses(&self) -> impl Iterator<Item = CarPose> + '_ {
        self.ghosts.poses(self.clock.blend())
    }

    /// The same as of the newest tick.
    pub(crate) fn latest_rival_poses(&self) -> impl Iterator<Item = (CarPose, BodyDamage)> + '_ {
        self.rivals
            .iter()
            .zip(&self.cars[self.first_rival()..])
            .map(|(rival, car)| (rival.pose.1, body_damage(car)))
    }
}

/// The body as damage left it: each piece's mesh state, and the shadow halves, which show damaged
/// once their zones' mark levels sum above 3.
fn body_damage(car: &Car) -> BodyDamage {
    /// A shadow half shows damaged above this.
    const SHADOW_LEVELS: u8 = 3;
    let damage = &car.damage;
    let (front, rear) = damage.shadow_levels();
    BodyDamage {
        pieces: damage.pieces.map(|p| match p.state {
            0 => DamageState::Intact,
            1 => DamageState::Damaged,
            _ => DamageState::Wrecked,
        }),
        front_shadow: front > SHADOW_LEVELS,
        rear_shadow: rear > SHADOW_LEVELS,
    }
}

impl Session {
    /// The records and bests that fell since the last call.
    pub(crate) fn take_new_bests(&mut self) -> Vec<NewBest> {
        std::mem::take(&mut self.new_bests)
    }

    /// The notices raised since the last call.
    pub(crate) fn take_notices(&mut self) -> Vec<Notice> {
        std::mem::take(&mut self.notices)
    }

    /// A network race: the racers this machine drives, by view, the host's `pacers` humans
    /// first; it ends as the network says.
    pub(crate) fn join_network(&mut self, mine: &[usize], pacers: usize) {
        self.show(mine);
        self.pacers = Some(pacers);
        self.ending = Ending::Network(None);
    }

    /// Only `mine`'s views, in that order: the humans this machine drives.
    pub(crate) fn show(&mut self, mine: &[usize]) {
        let owned = |human| {
            self.viewers
                .iter()
                .find(|v| v.owner == Some(human))
                .cloned()
        };
        self.viewers = mine.iter().filter_map(|&human| owned(human)).collect();
    }

    /// The lone camera's move per tick this frame: distance and height.
    pub(crate) fn set_nudge(&mut self, nudge: (Fixed, Fixed)) {
        self.nudge = nudge;
    }

    /// The result for the results screen: the racers by rank, the rows of the humans viewed here
    /// marked, the race's best lap and player 1's, and the track's best totals, which took this
    /// race's finishers as they finished.
    pub(crate) fn results(&self) -> RaceResults {
        let rows = self
            .ranking
            .order()
            .iter()
            .map(|&racer| ResultRow {
                racer,
                name: self.name_of(racer).to_owned(),
                player: self.is_local(racer),
                finish: self
                    .race_of(racer)
                    .and_then(|race| race.progress.finish_time)
                    .map_or(Finish::Running, Finish::Finished),
                best_lap: self.race_of(racer).and_then(|race| race.best_lap),
            })
            .collect();

        // The best lap: a later lap takes it only when faster.
        let mut best_lap: Option<BestLap> = None;
        for racer in 0..self.cars.len() {
            let Some(time) = self.race_of(racer).and_then(|race| race.best_lap) else {
                continue;
            };
            if best_lap.as_ref().is_none_or(|best| time < best.time) {
                best_lap = Some(BestLap {
                    name: self.name_of(racer).to_owned(),
                    time,
                    player: racer == PLAYER,
                });
            }
        }

        let player = &self.humans[PLAYER];
        RaceResults {
            rows,
            best_lap,
            player_best: player.race.as_ref().and_then(|race| race.best_lap),
            second: self.humans.get(PLAYER + 1).map(|human| SecondResult {
                name: human.name.clone(),
                best_lap: human.race.as_ref().and_then(|race| race.best_lap),
            }),
            records: self
                .records
                .totals
                .iter()
                .map(|entry| (entry.name.clone(), entry.total))
                .collect(),
            lap_record: self.records.laps.first().map(|entry| entry.lap),
            player: player.name.clone(),
            laps: self.laps(),
            attack: player.race.as_ref().and_then(|race| {
                let p = &race.progress;
                (race.kind() != RunKind::Race).then(|| open_pod_menu::AttackResult {
                    kind: race.kind(),
                    lap_times: p.lap_times.clone(),
                    splits: p
                        .splits
                        .iter()
                        .filter(|lap| !lap.is_empty())
                        .cloned()
                        .collect(),
                    // Alone, unfinished counts 0.
                    total: p.finish_time.unwrap_or_default(),
                    records: self.records.clone(),
                    ghosts: self
                        .ghosts
                        .cars
                        .iter()
                        .filter_map(GhostCar::times)
                        .collect(),
                })
            }),
        }
    }

    /// The race left with the humans finished: the computer drivers still racing run on, unseen and
    /// alone, until they finish or 300 s have passed. The game steps them three ticks at a time;
    /// the port tick by tick.
    pub(crate) fn finish_rivals(&mut self) {
        let until = self.race_time + RACE_ON;
        // Only the drivers' cars move: no crossing of the last tick counts again.
        for car in &mut self.cars {
            car.clear_crossings();
        }
        let first_rival = self.first_rival();
        while self.race_time < until && !self.rivals.iter().all(rival_finished) {
            self.drive_rivals(Drivers::StillRacing);
            self.answer_pushes();
            self.update_race();
            for (rival, car) in self.rivals.iter().zip(&mut self.cars[first_rival..]) {
                if rival_finished(rival) {
                    car.clear_crossings();
                }
            }
        }
    }

    /// The `RACE` cheat: `racer` first, those ahead of it one down; every racer finished, a racer
    /// still driving at the time its lap began; the race over and the
    /// records locked.
    pub(crate) fn win_race(&mut self, racer: usize) {
        self.ranking.lead(racer);
        let all = self
            .humans
            .iter_mut()
            .filter_map(|human| human.race.as_mut())
            .chain(
                self.rivals
                    .iter_mut()
                    .filter_map(|rival| rival.race.as_mut()),
            );
        for race in all {
            let progress = &mut race.progress;
            progress.finish_time.get_or_insert(progress.lap_start);
        }
        for human in &mut self.humans {
            if let Some(race) = &mut human.race {
                race.over = true;
            }
        }
        self.records_lock = RecordsLock::Locked;
    }

    /// The `CRASH` code: collisions and damage off, or on again.
    pub(crate) fn toggle_collisions(&mut self) {
        self.collisions = match self.collisions {
            Collisions::On => Collisions::Off,
            Collisions::Off => Collisions::On,
        };
        for car in &mut self.cars {
            car.damage.collisions = self.collisions;
        }
    }

    /// The `HOLIGAN` code: every racer's car wrecked.
    pub(crate) fn wreck_all(&mut self) {
        self.cars.iter_mut().for_each(Car::wreck);
    }

    /// The `GARAG` code: every racer's car as new.
    pub(crate) fn mend_all(&mut self) {
        self.cars.iter_mut().for_each(Car::mend);
    }

    /// `RETRO`'s mirror of a view, between the last two ticks.
    pub(crate) fn rear_view(&self, view: usize) -> View {
        let rear = &self.viewers[view].rear;
        rear.0.lerp(&rear.1, self.clock.blend())
    }

    /// The race is over: 3 s of race time after the last human finished. Each human's race counts
    /// its own 3 s from its finish: the last one's end last.
    /// Without humans, never: the demo ends it.
    pub(crate) fn race_over(&self) -> bool {
        !self.humans.is_empty()
            && (self.humans.iter()).all(|human| human.race.as_ref().is_some_and(|race| race.over))
    }

    pub(crate) fn speed_kmh(&self) -> f32 {
        self.cars[PLAYER].rot[0]
            .dot(self.cars[PLAYER].vel)
            .to_f32()
            .abs()
            * KMH
    }

    pub(crate) fn gear_name(&self) -> String {
        match self.cars[PLAYER].gear {
            Gear::Neutral => "N".into(),
            Gear::Forward(n) => n.to_string(),
            Gear::Reverse => "R".into(),
        }
    }
}

/// What the computer drivers read of the race at a tick, owned so the session can lend its
/// parts apart.
struct Moment {
    standings: Vec<Standing>,
    laps: u8,
    countdown: bool,
    shortcut_reveals: u32,
}

impl Moment {
    /// The drivers' view, the rubber band measured against player 1.
    fn view<'a>(
        &'a self,
        world: &'a CollisionWorld,
        track: &'a AiTrack,
        difficulty: Difficulty,
    ) -> RaceView<'a> {
        RaceView {
            world,
            track,
            standings: &self.standings,
            reference: PLAYER,
            countdown: self.countdown,
            difficulty,
            laps: self.laps,
            shortcut_reveals: self.shortcut_reveals,
        }
    }
}

/// The racers, as the rubber band pairs them.
#[derive(Clone, Copy, Debug)]
struct Field {
    humans: usize,
    rivals: usize,
    /// The humans on the computer drivers' machine, the first: every one, but in a network
    /// race the host's.
    pacers: usize,
    /// The racers the first two views watch, the lone view's twice: the reference without humans.
    watched: [usize; 2],
}

impl Field {
    #[cfg(test)]
    fn alone(humans: usize, rivals: usize) -> Self {
        Self {
            humans,
            rivals,
            pacers: humans,
            watched: [PLAYER; 2],
        }
    }
}

/// The human computer driver `k` measures its rubber band against: the first human on its machine;
/// of two, the one of its racer number `& 1`. Alone, player 1; in split screen,
/// `k & 1`. With more humans than drivers, the human at place `humans + k − racers / 2` among the
/// humans in `order`, the race order: e.g. two humans and one driver, the human behind. Without
/// humans, the racer view `k & 1` watches.
fn reference(k: usize, field: Field, order: &[usize]) -> usize {
    let Field {
        humans,
        rivals,
        pacers,
        watched,
    } = field;
    // The demo: the view table's cars, the game's player slots.
    if humans == 0 {
        return watched[k % 2];
    }
    if humans <= rivals {
        return match pacers {
            2 => (humans + k) % 2,
            _ => PLAYER,
        };
    }
    let place = humans + k - usize::midpoint(humans, rivals);
    (order.iter())
        .filter(|&&racer| racer < humans)
        .nth(place)
        .copied()
        .unwrap_or(PLAYER)
}

/// A computer driver past the line, or without a race.
fn rival_finished(rival: &Rival) -> bool {
    rival
        .race
        .as_ref()
        .is_none_or(|race| race.progress.finish_time.is_some())
}

/// A tick on: the wheels rolled by their spin, the newest pose moved back one and the car's
/// taken.
fn advance_pose(
    car: &Car,
    world: &CollisionWorld,
    roll: &mut [f32; WHEELS],
    pose: &mut (CarPose, CarPose),
) {
    for (roll, part) in roll.iter_mut().zip(&car.parts) {
        *roll += part.spin.to_f32() * TICK_DT.to_f32();
    }
    *pose = (pose.1, car_pose(car, world, roll));
}

pub(crate) fn car_pose(car: &Car, world: &CollisionWorld, roll: &[f32; WHEELS]) -> CarPose {
    CarPose {
        shadow: car.shadow(world).map(|shadow| ShadowPose {
            position: shadow.position.to_f32_array(),
            rows: [shadow.forward, shadow.left, shadow.up].map(FixedVec3::to_f32_array),
        }),
        ..shadowless_pose(car, roll)
    }
}

/// A car's pose without its shadow.
pub(crate) fn shadowless_pose(car: &Car, roll: &[f32; WHEELS]) -> CarPose {
    CarPose {
        shadow: None,
        chassis: car.parts[CHASSIS].pos.to_f32_array(),
        rows: car.rot.map(FixedVec3::to_f32_array),
        wheels: std::array::from_fn(|i| WheelPose {
            travel: car.parts[i].offset.z.to_f32(),
            steer: car.parts[i].steer.to_f32(),
            roll: roll[i],
        }),
    }
}

pub(crate) fn camera_view(camera: &Camera) -> View {
    pose_view(&camera.pose)
}

/// A camera's place and axes as the display takes them.
pub(crate) fn pose_view(pose: &open_pod_physics::CameraPose) -> View {
    View {
        pos: Vec3::from(pose.pos.to_f32_array()),
        right: Vec3::from(pose.right.to_f32_array()),
        forward: Vec3::from(pose.forward.to_f32_array()),
        up: Vec3::from(pose.up.to_f32_array()),
    }
}

/// Where an object is drawn: its matrix's columns are its axes (`coords::decoration`).
fn object_transform(object: &TrackObject) -> Mat4 {
    open_pod_mesh::coords::decoration(object.pos, FixedMat3 { rows: object.rot })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::fixtures::FRAME;
    use open_pod_formats::car::{CAR_PARAMS_SIZE, CarParams};
    use open_pod_physics::RunKind;

    fn session() -> Session {
        let car = Car::new(
            &CarParams::from_bytes([0; CAR_PARAMS_SIZE]),
            &[],
            FixedVec3::ZERO,
        );
        let world = CollisionWorld {
            sectors: Vec::new(),
            graph: None,
            beacons: Vec::new(),
            repair_zones: Vec::new(),
            repair_time: Fixed::ZERO,
        };
        let mut s = Session::new(
            car,
            world,
            FixedVec3::ZERO,
            FixedVec3::new(Fixed::ONE, Fixed::ZERO, Fixed::ZERO),
            StartMode::Countdown,
        );
        s.viewers[PLAYER].view = (
            View {
                pos: Vec3::ZERO,
                right: Vec3::Y,
                forward: Vec3::X,
                up: Vec3::Z,
            },
            View {
                pos: Vec3::X,
                right: Vec3::Y,
                forward: Vec3::X,
                up: Vec3::Z,
            },
        );
        s
    }

    /// No shipped track has a "Fin Course" event, the only hand-over to the AI: The race over, the
    /// computer drivers race on unseen to the line: the original shows every racer finished, none
    /// with the penalty time.
    #[test]
    fn the_computer_drivers_finish_after_the_race() {
        let Some(data) = crate::fixtures::game_data() else {
            return;
        };
        let car = crate::fixtures::car(&data, crate::fixtures::TEST_CAR);
        let track = crate::fixtures::track(&data, crate::fixtures::TEST_TRACK);
        let (rivals, _) = crate::race_start::load_rivals(
            &data,
            open_pod_menu::Style::Voodoo,
            &track,
            Difficulty::Easy,
            &["AV1"],
            3,
        )
        .expect("rivals");
        let player = crate::race_start::Player {
            car: &car,
            settings: &car.settings,
            gearbox: open_pod_physics::Gearbox::Automatic,
        };
        let mut s = crate::race_start::start_session(
            &track,
            &[player],
            &rivals,
            Difficulty::Easy,
            open_pod_physics::DamageMode::Local,
            crate::race_start::Run::race(1),
        )
        .expect("session");
        s.go();

        s.finish_rivals();
        let finished: Vec<bool> = s
            .rivals
            .iter()
            .map(|rival| {
                rival
                    .race
                    .as_ref()
                    .is_some_and(|r| r.progress.finish_time.is_some())
            })
            .collect();
        assert_eq!(finished, [true; 3]);
        let rows = s.results().rows;
        let rivals_finished = rows
            .iter()
            .filter(|row| row.racer != PLAYER)
            .all(|row| matches!(row.finish, Finish::Finished(_)));
        assert!(rivals_finished, "{rows:?}");
    }

    /// `RACE3`: racer 2 wins, every racer finishes, the race is over and the records locked.
    #[test]
    fn the_race_cheat_puts_a_racer_first() {
        let Some(data) = crate::fixtures::game_data() else {
            return;
        };
        let car = crate::fixtures::car(&data, crate::fixtures::TEST_CAR);
        let track = crate::fixtures::track(&data, crate::fixtures::TEST_TRACK);
        let (rivals, _) = crate::race_start::load_rivals(
            &data,
            open_pod_menu::Style::Voodoo,
            &track,
            Difficulty::Easy,
            &["AV1"],
            3,
        )
        .expect("rivals");
        let player = crate::race_start::Player {
            car: &car,
            settings: &car.settings,
            gearbox: open_pod_physics::Gearbox::Automatic,
        };
        let mut s = crate::race_start::start_session(
            &track,
            &[player],
            &rivals,
            Difficulty::Easy,
            open_pod_physics::DamageMode::Local,
            crate::race_start::Run::race(1),
        )
        .expect("session");
        s.go();
        let before = s.ranking.order().to_vec();

        s.win_race(2);
        assert!(s.race_over());
        assert_eq!(s.records_lock, RecordsLock::Locked);
        let rows = s.results().rows;
        let order: Vec<usize> = rows.iter().map(|row| row.racer).collect();
        let mut expected = before.clone();
        let k = before.iter().position(|&r| r == 2).unwrap();
        expected[..=k].rotate_right(1);
        assert_eq!(order, expected);
        assert!(
            rows.iter()
                .all(|row| row.finish == Finish::Finished(Fixed::ZERO)),
            "{rows:?}"
        );
    }

    /// A race of the player and three computer drivers, started.
    fn race_with_rivals() -> Option<Session> {
        let data = crate::fixtures::game_data()?;
        let car = crate::fixtures::car(&data, crate::fixtures::TEST_CAR);
        let track = crate::fixtures::track(&data, crate::fixtures::TEST_TRACK);
        let (rivals, _) = crate::race_start::load_rivals(
            &data,
            open_pod_menu::Style::Voodoo,
            &track,
            Difficulty::Easy,
            &["AV1"],
            3,
        )
        .expect("rivals");
        let player = crate::race_start::Player {
            car: &car,
            settings: &car.settings,
            gearbox: open_pod_physics::Gearbox::Automatic,
        };
        let mut s = crate::race_start::start_session(
            &track,
            &[player],
            &rivals,
            Difficulty::Easy,
            open_pod_physics::DamageMode::Local,
            crate::race_start::Run::race(1),
        )
        .expect("session");
        s.go();
        Some(s)
    }

    /// Three points along a grid arc, lap distances counting down: its first.
    fn arc_of_three_points(s: &Session) -> (usize, usize) {
        let graph = s.world.graph.as_ref().expect("graph");
        let place = |arc, index| GraphPosition { arc, index };
        let arcs: Vec<usize> = s
            .cars
            .iter()
            .filter_map(|car| Some(car.graph_position?.arc))
            .collect();
        arcs.into_iter()
            .flat_map(|arc| (0..64).map(move |index| (arc, index)))
            .find(|&(arc, index)| {
                let d = |k| graph.distance(place(arc, index + k));
                d(2) > Fixed::ZERO && d(2) < d(1) && d(1) < d(0)
            })
            .expect("an arc of three points")
    }

    /// Every racer's place on the track graph as last seen, with no check since.
    fn seen_unchecked(s: &Session) -> Vec<Option<GraphSeen>> {
        (0..s.cars.len()).map(|racer| s.graph_seen(racer)).collect()
    }

    /// Puts a computer driver's own place on the track graph at `place`, its car's too.
    fn place_driver(s: &mut Session, racer: usize, place: GraphPosition) {
        let competitor = open_pod_formats::track::Competitor {
            name: String::new(),
            level: 0,
            behaviour: 0,
            car: None,
            attacks: Vec::new(),
        };
        s.cars[racer].graph_position = Some(place);
        let track = &s.ai.as_ref().expect("drivers").track;
        let driver = AiDriver::new(&competitor, &s.cars[racer], track, s.world.graph.as_ref());
        s.rivals[racer - s.humans.len()].driver = driver;
    }

    /// A racer last seen at `place`, checked since.
    fn checked(s: &Session, racer: usize, place: GraphPosition) -> GraphSeen {
        let checked_at = s.graph_seen(racer).expect("a place").checked_at
            + FixedVec3::new(Fixed::ONE, Fixed::ZERO, Fixed::ZERO);
        GraphSeen { place, checked_at }
    }

    /// Two computer drivers on one arc: the one behind steps on past the other inside the arc and
    /// moves up at once.
    #[test]
    fn a_computer_driver_passing_inside_an_arc_moves_up_at_once() {
        let Some(mut s) = race_with_rivals() else {
            return;
        };
        let (arc, index) = arc_of_three_points(&s);
        let place = |arc, index| GraphPosition { arc, index };

        // The leading computer driver stays; the one behind it steps past.
        let order = s.ranking.order().to_vec();
        let k = order
            .iter()
            .position(|&r| r >= s.humans.len())
            .expect("a rival");
        let (ahead, behind) = (order[k], order[k + 1]);
        place_driver(&mut s, ahead, place(arc, index + 1));
        place_driver(&mut s, behind, place(arc, index + 2));
        s.graph_places = seen_unchecked(&s);
        s.graph_places[behind] = Some(checked(&s, behind, place(arc, index)));

        s.update_ranks_on_the_graph();
        let order = s.ranking.order();
        assert_eq!((order[k], order[k + 1]), (behind, ahead));
    }

    /// The ranking reads a computer driver's own place, not its car's: past the driver ahead on its
    /// own, it moves up while its car's place still lags.
    #[test]
    fn the_ranking_reads_a_computer_drivers_own_place() {
        let Some(mut s) = race_with_rivals() else {
            return;
        };
        let (arc, index) = arc_of_three_points(&s);
        let place = |index| GraphPosition { arc, index };

        let order = s.ranking.order().to_vec();
        let k = order
            .iter()
            .position(|&r| r >= s.humans.len())
            .expect("a rival");
        let (ahead, behind) = (order[k], order[k + 1]);
        place_driver(&mut s, ahead, place(index + 1));
        place_driver(&mut s, behind, place(index + 2));
        s.cars[behind].graph_position = Some(place(index));
        s.graph_places = seen_unchecked(&s);
        s.graph_places[behind] = Some(checked(&s, behind, place(index)));

        s.update_ranks_on_the_graph();
        let order = s.ranking.order();
        assert_eq!((order[k], order[k + 1]), (behind, ahead));
    }

    /// With a computer driver at the player's wheel, the ranking reads that driver's place; handed
    /// back, the car goes on from it.
    #[test]
    fn a_pilot_at_the_wheel_ranks_by_its_own_place() {
        let Some(mut s) = race_with_rivals() else {
            return;
        };
        let (arc, index) = arc_of_three_points(&s);
        let place = |index| GraphPosition { arc, index };

        // A computer driver ranked first, behind the pilot's place but ahead of the car's.
        let rival = s.humans.len();
        let mut slots: Vec<usize> = (0..s.cars.len()).collect();
        slots.swap(PLAYER, rival);
        s.ranking = Ranking::on_grid(&slots);
        place_driver(&mut s, rival, place(index + 1));
        s.cars[rival].pos =
            s.cars[PLAYER].pos + FixedVec3::new(Fixed::from_int(500), Fixed::ZERO, Fixed::ZERO);
        s.cars[PLAYER].graph_position = Some(place(index + 2));
        s.hand_over(PLAYER, Controller::Computer);
        s.cars[PLAYER].graph_position = Some(place(index));
        s.graph_places = seen_unchecked(&s);
        s.graph_places[PLAYER] = Some(checked(&s, PLAYER, place(index + 2)));

        s.update_ranks_on_the_graph();
        assert_eq!(&s.ranking.order()[..2], [PLAYER, rival]);

        s.hand_over(PLAYER, Controller::Human);
        assert_eq!(s.cars[PLAYER].graph_position, Some(place(index + 2)));
    }

    /// The player, checked without a new place, is already further along than the computer
    /// driver ahead: the check alone moves it up.
    #[test]
    fn a_human_checked_in_place_moves_up() {
        let Some(mut s) = race_with_rivals() else {
            return;
        };
        let (arc, index) = arc_of_three_points(&s);
        let place = |index| GraphPosition { arc, index };

        // A computer driver ranked first, behind the player on the arc and well apart.
        let rival = s.humans.len();
        let mut slots: Vec<usize> = (0..s.cars.len()).collect();
        slots.swap(PLAYER, rival);
        s.ranking = Ranking::on_grid(&slots);
        place_driver(&mut s, rival, place(index));
        s.cars[PLAYER].graph_position = Some(place(index + 2));
        s.cars[rival].pos =
            s.cars[PLAYER].pos + FixedVec3::new(Fixed::from_int(500), Fixed::ZERO, Fixed::ZERO);
        s.graph_places = seen_unchecked(&s);
        s.graph_places[PLAYER] = Some(checked(&s, PLAYER, place(index + 2)));

        s.update_ranks_on_the_graph();
        assert_eq!(&s.ranking.order()[..2], [PLAYER, rival]);
    }

    /// `CRASH` turns hits off on every car and back on; `HOLIGAN` wrecks every car,
    /// `GARAG` mends it.
    #[test]
    fn crash_wreck_and_mend_act_on_every_car() {
        let mut s = session();
        s.toggle_collisions();
        assert_eq!(s.collisions, Collisions::Off);
        assert!(
            s.cars
                .iter()
                .all(|c| c.damage.collisions == Collisions::Off)
        );
        s.toggle_collisions();
        assert!(s.cars.iter().all(|c| c.damage.collisions == Collisions::On));

        s.wreck_all();
        assert!(
            s.cars
                .iter()
                .all(|c| c.damage.marks.len() == open_pod_physics::damage::ZONES)
        );
        s.mend_all();
        assert!(s.cars.iter().all(|c| c.damage.marks.is_empty()));
    }

    /// A race of one lap with a rival, "Ann" one sector from the finish.
    fn ann_before_the_finish(data: &open_pod_data::GameData<open_pod_data::DirSource>) -> Session {
        let car = crate::fixtures::car(data, crate::fixtures::TEST_CAR);
        let track = crate::fixtures::track(data, crate::fixtures::TEST_TRACK);
        // A rival, so that the session has its AI.
        let (rivals, _) = crate::race_start::load_rivals(
            data,
            open_pod_menu::Style::Voodoo,
            &track,
            Difficulty::Normal,
            &["AV1"],
            1,
        )
        .expect("rivals");
        let player = crate::race_start::Player {
            car: &car,
            settings: &car.settings,
            gearbox: open_pod_physics::Gearbox::Automatic,
        };
        let mut s = crate::race_start::start_session(
            &track,
            &[player],
            &rivals,
            Difficulty::Normal,
            open_pod_physics::DamageMode::Local,
            crate::race_start::Run::race(1),
        )
        .expect("session");
        s.go();
        s.humans[PLAYER].name = "Ann".into();
        let race = s.humans[PLAYER].race.as_mut().expect("race");
        race.progress.lap = 1;
        race.progress.sector = race.best_sectors.len() - 1;
        // The sectors before, done.
        race.progress
            .splits
            .push(vec![Fixed::ONE; race.progress.sector]);
        s
    }

    /// After the finish the player keeps the car. Let go, it rolls to a stop on its line.
    #[test]
    fn a_finished_player_keeps_the_car() {
        let Some(data) = crate::fixtures::game_data() else {
            return;
        };
        let mut s = ann_before_the_finish(&data);

        let finished = |s: &Session| {
            s.race()
                .is_some_and(|race| race.progress.finish_time.is_some())
        };
        for _ in 0..10 * 60 {
            if finished(&s) {
                break;
            }
            s.frame(&[Driving::held(open_pod_physics::Input::ACCELERATE)], FRAME);
        }
        assert!(finished(&s), "the line was not crossed");
        assert!(!s.race_over(), "over at the finish");

        // The lap entered the race's records at the line, the first one: a new record, the HUD's
        // best lap.
        let lap = s
            .race()
            .and_then(|race| race.progress.lap_times.last().copied());
        assert_eq!(s.records.laps.first().map(|best| best.lap), lap);
        // The last sector, the lap and the total took the empty tables' first places, live.
        let ann = || "Ann".to_owned();
        assert_eq!(
            s.take_new_bests(),
            [
                NewBest::Sector(ann()),
                NewBest::Lap(ann()),
                NewBest::Session(ann()),
                NewBest::Total(ann()),
            ]
        );
        assert_eq!(s.hud_state(PLAYER).race.lap_record, lap);
        let total = s.race().and_then(|race| race.progress.finish_time);
        assert_eq!(s.hud_state(PLAYER).race.total_record, total);
        let last = s
            .records
            .sectors
            .len()
            .min(s.race().map_or(0, Race::sectors))
            - 1;
        assert!(s.hud_state(PLAYER).race.sector_records[last].is_some());

        let heading = s.cars[PLAYER].rot[0];
        for _ in 0..3 * 60 {
            s.frame(&[], FRAME);
        }
        let car = &s.cars[PLAYER];
        assert!(car.rot[0].dot(heading) > Fixed::from_f32(0.9), "turned");
        // 3 s of race time after the finish the race is left.
        for _ in 0..30 {
            s.frame(&[], FRAME);
        }
        assert!(s.race_over(), "not over 3.5 s after the finish");

        // The results: the player's finished row, the best lap, the total entered.
        let results = s.results();
        let row = results.rows.iter().find(|row| row.player).expect("player");
        assert_eq!(row.name, "Ann");
        let open_pod_menu::Finish::Finished(total) = row.finish else {
            panic!("not finished");
        };
        assert_eq!(results.records, [("Ann".to_owned(), total)]);
        assert!(results.best_lap.is_some() || results.player_best.is_none());
    }

    /// `Fin Course` puts a computer driver at a human's wheel, `Fin Dep L` takes it away.
    #[test]
    fn hand_over_switches_the_driver() {
        let Some(data) = crate::fixtures::game_data() else {
            return;
        };
        let car = crate::fixtures::car(&data, crate::fixtures::TEST_CAR);
        let track = crate::fixtures::track(&data, crate::fixtures::TEST_TRACK);
        let player = crate::race_start::Player {
            car: &car,
            settings: &car.settings,
            gearbox: open_pod_physics::Gearbox::Automatic,
        };
        let mut s = crate::race_start::start_session(
            &track,
            &[player],
            &[],
            Difficulty::Normal,
            open_pod_physics::DamageMode::Off,
            crate::race_start::Run::race(3),
        )
        .expect("session");

        // Without driving lines there is no one to hand over to.
        s.hand_over(PLAYER, Controller::Computer);
        assert!(s.humans[PLAYER].pilot.is_none());

        assert!(s.engage_autopilot(&track, Difficulty::Normal));
        s.hand_over(PLAYER, Controller::Human);
        assert!(s.humans[PLAYER].pilot.is_none());
        s.hand_over(PLAYER, Controller::Computer);
        assert!(s.humans[PLAYER].pilot.is_some());
    }

    /// The autopilot drives the player along the line: a lap of BELTANE alone, which takes the
    /// track's best lap.
    #[test]
    fn the_autopilot_drives_a_lap() {
        const MOST_FRAMES: usize = 150 * 60;

        let Some(data) = crate::fixtures::game_data() else {
            return;
        };
        let car = crate::fixtures::car(&data, crate::fixtures::TEST_CAR);
        let track = crate::fixtures::track(&data, crate::fixtures::TEST_TRACK);
        let player = crate::race_start::Player {
            car: &car,
            settings: &car.settings,
            gearbox: open_pod_physics::Gearbox::Automatic,
        };
        let mut s = crate::race_start::start_session(
            &track,
            &[player],
            &[],
            Difficulty::Normal,
            open_pod_physics::DamageMode::Off,
            crate::race_start::Run::race(3),
        )
        .expect("session");
        assert!(s.engage_autopilot(&track, Difficulty::Normal));
        s.start_at_once();

        let lapped = |s: &Session| s.race().is_some_and(|r| !r.progress.lap_times.is_empty());
        for _ in 0..MOST_FRAMES {
            if lapped(&s) {
                break;
            }
            s.frame(&[], FRAME);
        }
        assert!(lapped(&s), "no lap in {} s", MOST_FRAMES / 60);
        assert!(
            s.take_new_bests()
                .contains(&NewBest::Lap(s.humans[PLAYER].name.clone()))
        );
        assert!(s.hud_state(PLAYER).race.lap_record.is_some());
    }

    /// The autopilot waits for "GO!" and then drives off forward: the countdown holds its
    /// throttle, and its standstill is not taken for being stuck, as for the computer drivers.
    #[test]
    fn the_autopilot_drives_off_forward_after_the_countdown() {
        /// Frames after "GO!": past the stuck time and a reverse's start.
        const AFTER_GO: usize = 4 * 60;

        let Some(data) = crate::fixtures::game_data() else {
            return;
        };
        let car = crate::fixtures::car(&data, crate::fixtures::TEST_CAR);
        let track = crate::fixtures::track(&data, crate::fixtures::TEST_TRACK);
        let player = crate::race_start::Player {
            car: &car,
            settings: &car.settings,
            gearbox: open_pod_physics::Gearbox::Automatic,
        };
        let session = || {
            crate::race_start::start_session(
                &track,
                &[player],
                &[],
                Difficulty::Easy,
                open_pod_physics::DamageMode::Off,
                crate::race_start::Run::race(1),
            )
            .expect("session")
        };
        // How far a car goes in the countdown: it settles on its wheels, nothing more.
        let countdown_drift = |s: &mut Session| {
            let start = s.cars[PLAYER].parts[open_pod_physics::CHASSIS].pos;
            while s.phase == StartMode::Countdown {
                s.frame(&[], FRAME);
            }
            (s.cars[PLAYER].parts[open_pod_physics::CHASSIS].pos - start).length()
        };

        let settled = countdown_drift(&mut session());
        let mut s = session();
        assert!(s.engage_autopilot(&track, Difficulty::Easy));
        // As a computer driver's, its gear may show reverse while it waits: the hold keeps it.
        let moved = countdown_drift(&mut s);
        // Its steered wheels may shift it a little; a reverse ran off 23 units.
        let most = Fixed::ONE / Fixed::from_int(10);
        assert!(
            (moved - settled).abs() < most,
            "the autopilot moved {moved:?} in the countdown, an idle car {settled:?}"
        );
        for _ in 0..AFTER_GO {
            s.frame(&[], FRAME);
            let car = &s.cars[PLAYER];
            assert_ne!(car.gear, Gear::Reverse, "reversing at tick {}", s.ticks);
        }
        let car = &s.cars[PLAYER];
        assert!(car.vel.dot(car.rot[0]) > Fixed::ZERO, "not driving forward");
    }

    /// A ghost run records the player at 10 frames a second; replayed, the ghost drives the same
    /// path from the line on, between the frames blended (§5).
    #[test]
    fn a_recorded_run_replays_as_a_ghost() {
        const SECONDS: usize = 12;
        // The last 0.1 s lies past the recording's last frame, where the ghost stops.
        const LAST_FRAME_TICKS: usize = 6;
        use open_pod_menu::GhostChoice;

        let Some(data) = crate::fixtures::game_data() else {
            return;
        };
        let car = crate::fixtures::car(&data, crate::fixtures::TEST_CAR);
        let track = crate::fixtures::track(&data, crate::fixtures::TEST_TRACK);
        let player = crate::race_start::Player {
            car: &car,
            settings: &car.settings,
            gearbox: open_pod_physics::Gearbox::Automatic,
        };
        let session = |ghosts: &[(
            open_pod_formats::sequence::Sequence,
            open_pod_formats::car::Car,
        )]| {
            let mut s = crate::race_start::start_session(
                &track,
                &[player],
                &[],
                Difficulty::Normal,
                open_pod_physics::DamageMode::Off,
                crate::race_start::Run {
                    kind: RunKind::TimeAttack,
                    laps: 3,
                    play: crate::race_start::Play::Alone,
                },
            )
            .expect("session");
            let mut setup = crate::tests::setup(crate::RaceMode::Race, RunKind::TimeAttack);
            setup.car = "AV1".into();
            setup.ghosts = GhostChoice::Ranks(Vec::new());
            s.ghosts = crate::ghosts::Ghosts::start(
                ghosts,
                &setup,
                Difficulty::Normal,
                open_pod_physics::DamageMode::Off,
            );
            s
        };

        let lap = |s: &Session| s.race().map_or(0, |race| race.progress.lap);
        let mut s = session(&[]);
        assert!(s.engage_autopilot(&track, Difficulty::Normal));
        let mut path = Vec::new();
        for _ in 0..SECONDS * 60 {
            s.frame(&[], FRAME);
            if lap(&s) > 0 {
                path.push(s.cars[PLAYER].pos);
            }
        }
        let run = s.ghosts.finish(None).expect("recording");
        assert!(
            run.frame_count() >= SECONDS * 10 - 2,
            "{}",
            run.frame_count()
        );

        // The same drive again: from the player's line crossing the ghost runs beside it.
        let mut s = session(&[(run, car.clone())]);
        assert!(s.engage_autopilot(&track, Difficulty::Normal));
        while lap(&s) == 0 {
            s.frame(&[], FRAME);
        }
        let mut worst = Fixed::ZERO;
        for &at in &path[..path.len() - LAST_FRAME_TICKS] {
            let ghost = s.ghosts.cars[0].car().pos;
            worst = worst.max((ghost - at).length());
            s.frame(&[], FRAME);
        }
        let travelled = (path[path.len() - 1] - path[0]).length();
        assert!(travelled > Fixed::from_int(50), "travelled {travelled:?}");
        assert!(worst < Fixed::from_int(3), "worst {worst:?}");
    }

    /// The test drive: the TEST track has no beacons and no driving lines. The race starts at once
    /// (no countdown), its clock runs, and the position is not shown.
    #[test]
    fn a_test_drive_starts_at_once_with_the_clock_running() {
        let Some(data) = crate::fixtures::game_data() else {
            return;
        };
        let car = crate::fixtures::car(&data, crate::fixtures::TEST_CAR);
        let track = crate::fixtures::track(&data, "TEST");
        let player = crate::race_start::Player {
            car: &car,
            settings: &car.settings,
            gearbox: open_pod_physics::Gearbox::Automatic,
        };
        let mut s = crate::race_start::start_session(
            &track,
            &[player],
            &[],
            Difficulty::Normal,
            open_pod_physics::DamageMode::Off,
            crate::race_start::Run::race(1),
        )
        .expect("session");
        s.start_at_once();
        assert!(s.humans[PLAYER].race.is_none());
        assert_eq!(s.hud_state(PLAYER).countdown, None);
        assert!(!s.cars[PLAYER].is_held());

        for _ in 0..60 {
            s.frame(&[], FRAME);
        }
        let race = s.hud_state(PLAYER).race;
        assert!(race.clock > Fixed::from_f32(0.9), "clock {:?}", race.clock);
        assert_eq!(race.driving_lines, open_pod_hud::DrivingLines::Absent);
    }

    /// Time Attack asks for its gap at each checkpoint, not at the start's line, and compares with
    /// the best race's sectors.
    #[test]
    fn time_attack_gives_the_gap_at_each_checkpoint() {
        const MOST_FRAMES: usize = 60 * 60;
        use open_pod_data::RecordTable;

        let Some(data) = crate::fixtures::game_data() else {
            return;
        };
        let car = crate::fixtures::car(&data, crate::fixtures::TEST_CAR);
        let track = crate::fixtures::track(&data, crate::fixtures::TEST_TRACK);
        let player = crate::race_start::Player {
            car: &car,
            settings: &car.settings,
            gearbox: open_pod_physics::Gearbox::Automatic,
        };
        let mut s = crate::race_start::start_session(
            &track,
            &[player],
            &[],
            Difficulty::Normal,
            open_pod_physics::DamageMode::Off,
            crate::race_start::Run {
                kind: RunKind::TimeAttack,
                laps: 3,
                play: crate::race_start::Play::Alone,
            },
        )
        .expect("session");
        s.records = data
            .load_records("BELTANE", RecordTable::TimeAttack)
            .expect("records")
            .expect("BELTANE.BRT");
        assert!(s.engage_autopilot(&track, Difficulty::Normal));

        let sector = |s: &Session| s.race().map_or(0, |r| r.progress.sector);
        for _ in 0..MOST_FRAMES {
            s.frame(&[], FRAME);
            if sector(&s) > 0 {
                break;
            }
            assert_eq!(
                s.take_gap_requests(PLAYER),
                GapRequests::default(),
                "before a checkpoint"
            );
        }
        assert_eq!(sector(&s), 1, "no checkpoint");
        assert_eq!(
            s.take_gap_requests(PLAYER),
            GapRequests {
                ahead: true,
                behind: false
            }
        );
        let crossed = s.race().expect("race").progress.sector_start;
        let expected = crossed - s.records.best_race_splits[0][0];
        let gap = s.hud_state(PLAYER).race.gap_ahead.expect("gap");
        assert_eq!(gap.time, expected);
        assert_ne!(gap.time, Fixed::ZERO);
    }

    /// Time Attack runs alone from grid slot 7, at once, timed from the line.
    #[test]
    fn a_time_attack_starts_alone_from_slot_seven() {
        let Some(data) = crate::fixtures::game_data() else {
            return;
        };
        let car = crate::fixtures::car(&data, crate::fixtures::TEST_CAR);
        let track = crate::fixtures::track(&data, crate::fixtures::TEST_TRACK);
        let player = crate::race_start::Player {
            car: &car,
            settings: &car.settings,
            gearbox: open_pod_physics::Gearbox::Automatic,
        };
        let s = crate::race_start::start_session(
            &track,
            &[player],
            &[],
            Difficulty::Normal,
            open_pod_physics::DamageMode::Off,
            crate::race_start::Run {
                kind: RunKind::TimeAttack,
                laps: 3,
                play: crate::race_start::Play::Alone,
            },
        )
        .expect("session");
        // No countdown: the clock starts at the line.
        assert_eq!(s.hud_state(PLAYER).countdown, None);
        assert!(!s.cars[PLAYER].is_held());
        // Above its slot, at the slot's place.
        let (at, slot) = (s.cars[PLAYER].pos, track.forward.grid[7].position);
        assert_eq!((at.x, at.y), (slot.x, slot.y));
        let race = s.race().expect("race");
        assert_eq!(race.kind(), RunKind::TimeAttack);
        assert_eq!(race.laps(), 3);
        // On Normal too, the full top speed.
        let hard = open_pod_physics::Setup::generate(&car.params, &car.settings, Difficulty::Hard);
        assert_eq!(s.cars[PLAYER].ratio[6], hard.ratios[5]);
    }

    /// The countdown runs on ticks: "GO!" frees the car on tick 330.
    #[test]
    fn the_countdown_holds_the_car_until_go() {
        let mut s = session();
        s.cars[PLAYER].hold_for_countdown();
        let shown = |s: &Session| s.hud_state(PLAYER).countdown;
        (0..61).for_each(|_| s.tick_countdown());
        assert_eq!(shown(&s), Some(open_pod_hud::Countdown::Number(4)));
        (61..329).for_each(|_| s.tick_countdown());
        assert!(s.cars[PLAYER].is_held());
        assert_eq!(shown(&s), None, "no 0 in the last half second");

        s.tick_countdown();
        assert!(!s.cars[PLAYER].is_held());
        assert_eq!(s.phase, StartMode::Racing);
        assert_eq!(shown(&s), Some(open_pod_hud::Countdown::Go));
    }

    #[test]
    fn the_display_blends_between_the_last_two_ticks() {
        let s = session();
        // Half a tick pending: halfway from the older to the newer view.
        let mut clock = FrameClock::default();
        assert_eq!(clock.advance(0), 0);
        let view = &s.viewers[PLAYER].view;
        assert_eq!(view.0.lerp(&view.1, 0.5).pos, Vec3::new(0.5, 0.0, 0.0));
    }

    /// Two humans on BELTANE, AV1 and SABER, with as many computer drivers as fit.
    pub(crate) fn two_humans() -> Option<(Session, Track)> {
        two_humans_on(None)
    }

    /// Two humans and six computer drivers, on `places` (by racer) or the usual grid.
    fn two_humans_on(places: Option<&[usize]>) -> Option<(Session, Track)> {
        let data = crate::fixtures::game_data()?;
        let first = crate::fixtures::car(&data, crate::fixtures::TEST_CAR);
        let second = crate::fixtures::car(&data, "SABER");
        let track = crate::fixtures::track(&data, crate::fixtures::TEST_TRACK);
        let (rivals, _) = crate::race_start::load_rivals(
            &data,
            open_pod_menu::Style::Voodoo,
            &track,
            Difficulty::Normal,
            &["AV1", "SABER"],
            usize::MAX,
        )
        .expect("rivals");
        let player = |car| crate::race_start::Player {
            car,
            settings: &car.settings,
            gearbox: open_pod_physics::Gearbox::Automatic,
        };
        let run = crate::race_start::Run::race(1);
        let humans = [player(&first), player(&second)];
        let usual = crate::grid::standard(run.kind, humans.len(), rivals.len());
        let s = crate::race_start::start_session_on(
            &track,
            crate::race_start::Field {
                humans: &humans,
                rivals: &rivals,
                places: places.unwrap_or(&usual),
            },
            Difficulty::Normal,
            open_pod_physics::DamageMode::Off,
            run,
        )
        .expect("session");
        Some((s, track))
    }

    /// A shortcut reveal is race state: the checksum tells it, a rollback takes it back.
    #[test]
    fn a_rollback_takes_a_reveal_back() {
        use open_pod_physics::{BeaconCrossing, CrossingDirection, Racer, RacerKind};
        let (Some(data), Some((mut session, _))) = (crate::fixtures::game_data(), two_humans())
        else {
            eprintln!("no game data: skipped");
            return;
        };
        // CANYON's beacon 8 runs `Pistes cachees` forward.
        let canyon = Script::new(&crate::fixtures::track(&data, "CANYON"));
        let mut revealed = ScriptState::new(&canyon);
        let crossing = BeaconCrossing {
            beacon: 8,
            direction: CrossingDirection::Forward,
        };
        let racer = Racer {
            kind: RacerKind::Computer,
            lap: 1,
        };
        let _ = canyon.crossing(crossing, racer, &mut revealed);
        assert_eq!(revealed.shortcut_reveals(), 1);

        let saved = session.snapshot();
        let before = session.checksum();
        session.script_state = revealed;
        assert_ne!(session.checksum(), before);

        session.restore(&saved);
        assert_eq!(session.script_state.shortcut_reveals(), 0);
        assert_eq!(session.checksum(), before);
    }

    /// A car put back on the track takes its watchers' views behind it at once, as the game's
    /// put-back resets player 1's and 2's view: no glide from where they were.
    #[test]
    fn a_put_back_cuts_the_view_behind_the_car() {
        use open_pod_math::Fixed;
        use open_pod_physics::Input;
        let Some((mut session, _)) = two_humans() else {
            eprintln!("no game data: skipped");
            return;
        };
        let driving = [Driving::held(Input::ACCELERATE); 2];
        for _ in 0..300 {
            session.step_tick(&driving, &[], TickRun::First);
        }
        // A view left ahead of the car, as after a spin or a fall.
        let car = &session.cars[PLAYER];
        let ahead =
            car.pos + car.rot[0].scale(Fixed::from_int(10)) + car.rot[2].scale(Fixed::from_int(3));
        session.viewers[PLAYER].camera.pose.pos = ahead;

        session.respawn(PLAYER);
        session.step_tick(&driving, &[], TickRun::First);
        let car = &session.cars[PLAYER];
        let gap = session.viewers[PLAYER].camera.pose.pos - car.pos;
        assert!(gap.dot(car.rot[0]) < Fixed::ZERO, "{gap:?}");
    }

    /// A rollback's ground: the state saved, ticks run on wrong controls, the state restored
    /// and the ticks run again on the right ones give the race of the right ones. What the
    /// ticks run again tell is dropped: their first run told it.
    #[test]
    fn a_restored_race_runs_on_as_never_left() {
        use open_pod_physics::Input;
        let (Some((mut a, _)), Some((mut b, _))) = (two_humans(), two_humans()) else {
            eprintln!("no game data: skipped");
            return;
        };
        let right = [
            Driving::held(Input::ACCELERATE | Input::LEFT),
            Driving::held(Input::ACCELERATE),
        ];
        let wrong = [right[0], Driving::held(Input::BRAKE | Input::RIGHT)];
        for _ in 0..600 {
            a.step_tick(&right, &[], TickRun::First);
            b.step_tick(&right, &[], TickRun::First);
        }

        let saved = a.snapshot();
        for _ in 0..30 {
            a.step_tick(&wrong, &[], TickRun::First);
            b.step_tick(&right, &[], TickRun::First);
        }
        assert_ne!(a.checksum(), b.checksum());
        a.humans[PLAYER].announcements = vec![RaceMessage::Lap(9)];
        a.notices = vec![Notice::Left(vec!["X".into()])];

        a.restore(&saved);
        for _ in 0..30 {
            a.step_tick(&right, &[], TickRun::Again);
        }
        assert_eq!(a.checksum(), b.checksum());
        assert_eq!(a.ticks, b.ticks);
        assert_eq!(a.humans[PLAYER].announcements, [RaceMessage::Lap(9)]);
        assert_eq!(a.notices, [Notice::Left(vec!["X".into()])]);
        assert_eq!(saved.checksum(), {
            let mut c = two_humans().expect("data").0;
            for _ in 0..600 {
                c.step_tick(&right, &[], TickRun::First);
            }
            c.checksum()
        });
    }

    /// Lockstep's ground: two races loaded apart and fed the same controls stay the same, tick
    /// for tick, computer drivers, collisions and objects included.
    #[test]
    fn the_same_controls_give_the_same_race() {
        const TICKS: u32 = 10_000;
        let (Some((mut a, _)), Some((mut b, _))) = (two_humans(), two_humans()) else {
            eprintln!("no game data: skipped");
            return;
        };
        // Full throttle, weaving: some seconds left, some right, some straight.
        let driving = |tick: u32| {
            use open_pod_physics::Input;
            let phase = (tick / 90 % 3) as usize;
            [
                Driving::held(Input::ACCELERATE | [Input::LEFT, Input::RIGHT, Input::NONE][phase]),
                Driving::held(Input::ACCELERATE | [Input::RIGHT, Input::NONE, Input::LEFT][phase]),
            ]
        };
        while a.ticks < TICKS {
            let controls = driving(a.ticks);
            a.frame(&controls, FRAME);
            b.frame(&controls, FRAME);
            assert_eq!(a.ticks, b.ticks);
            // Once a second, as the network compares them.
            if a.ticks % 60 == 0 {
                assert_eq!(a.checksum(), b.checksum(), "apart at tick {}", a.ticks);
            }
        }
        assert_eq!(a.phase, StartMode::Racing, "the race started");

        // A computer driver a little off: the checksum sees it.
        b.cars[2].parts[CHASSIS].pos.x += Fixed::from_raw(1);
        assert_ne!(a.checksum(), b.checksum());
    }

    /// A network race: a retired human's race is over at once and ranks as `-------`; the first
    /// finish leaves the others a minute.
    #[test]
    fn a_network_race_ends_a_minute_after_the_first_finish() {
        let Some((mut s, _)) = two_humans() else {
            eprintln!("no game data: skipped");
            return;
        };
        s.ending = Ending::Network(None);
        s.start_at_once();
        s.retire(&[1]);
        assert!(s.humans[1].race.as_ref().is_some_and(|race| race.over));
        assert_eq!(s.notices, [Notice::Left(vec![s.humans[1].name.clone()])]);
        let ranked = s.hud_state(PLAYER).race.ranking;
        assert!(
            ranked
                .iter()
                .any(|racer| racer.number == 2 && racer.retired)
        );

        let neutral = [Driving::default(); 2];
        s.step_tick(&neutral, &[], TickRun::First);
        let race = s.humans[PLAYER].race.as_mut().expect("race");
        race.progress.finish_time = Some(race.clock);
        for _ in 0..59 * 60 {
            s.step_tick(&neutral, &[], TickRun::First);
        }
        assert!(!s.race_over(), "a minute not passed");
        for _ in 0..2 * 60 {
            s.step_tick(&neutral, &[], TickRun::First);
        }
        assert!(s.race_over());
    }

    /// A network race's results tint only the humans viewed here.
    #[test]
    fn network_results_tint_this_machines_humans() {
        let Some((mut s, _)) = two_humans() else {
            eprintln!("no game data: skipped");
            return;
        };
        s.show(&[1]);
        let tinted: Vec<usize> = (s.results().rows.iter())
            .filter(|row| row.player)
            .map(|row| row.racer)
            .collect();
        assert_eq!(tinted, [1]);
    }

    /// Two humans leave six computer drivers (`8 − humans`) and start behind them, human `i` on
    /// slot `rivals + i`.
    #[test]
    fn two_humans_start_behind_the_computer_drivers() {
        let Some((s, track)) = two_humans() else {
            eprintln!("no game data: skipped");
            return;
        };
        assert_eq!((s.humans.len(), s.rivals.len(), s.cars.len()), (2, 6, 8));
        assert_eq!(s.ranking.order(), [2, 3, 4, 5, 6, 7, 0, 1]);
        for (human, slot) in [(0, 6), (1, 7)] {
            let (at, slot) = (s.cars[human].pos, track.forward.grid[slot].position);
            assert_eq!((at.x, at.y), (slot.x, slot.y), "human {human}");
            assert!(s.humans[human].race.is_some());
        }
    }

    /// A championship race after the first: every racer on its slot, ranked by it.
    #[test]
    fn every_racer_starts_on_its_slot() {
        let places = [1, 0, 7, 6, 5, 4, 3, 2];
        let Some((s, track)) = two_humans_on(Some(&places)) else {
            eprintln!("no game data: skipped");
            return;
        };
        assert_eq!(s.ranking.order(), [1, 0, 7, 6, 5, 4, 3, 2]);
        for (racer, &slot) in places.iter().enumerate() {
            let (at, slot) = (s.cars[racer].pos, track.forward.grid[slot].position);
            assert_eq!((at.x, at.y), (slot.x, slot.y), "racer {racer}");
        }
    }

    /// Ctrl+E: the view watches the next racer, round to its own; its camera follows that
    /// car.
    #[test]
    fn a_view_watches_the_next_racer() {
        let Some((mut s, _)) = two_humans() else {
            eprintln!("no game data: skipped");
            return;
        };
        // Racer 2 is the first computer driver, on the grid's first slot.
        for _ in 0..2 {
            s.watch_next(0, ViewSwitch::ByCar);
        }
        assert_eq!(s.watched(0), 2);
        let neutral = [Driving::default(); 2];
        for _ in 0..60 {
            s.step_tick(&neutral, &[], TickRun::First);
        }
        let from = |racer: usize| (s.camera(0).pose.pos - s.cars[racer].pos).length();
        assert!(from(2) < from(0), "{:?} {:?}", from(2), from(0));
        for _ in 0..6 {
            s.watch_next(0, ViewSwitch::Direct);
        }
        assert_eq!(s.watched(0), 0);
    }

    /// A view's HUD shows the racer it watches: the first computer driver starts first.
    #[test]
    fn the_hud_shows_the_watched_racer() {
        let Some((mut s, _)) = two_humans() else {
            eprintln!("no game data: skipped");
            return;
        };
        assert_eq!(s.view_hud_state(0).race.rank, 7);
        for _ in 0..2 {
            s.watch_next(0, ViewSwitch::ByCar);
        }
        assert_eq!(s.view_hud_state(0).race.rank, 1);
    }

    /// Ctrl+F / V / G / B move a lone view's camera every tick; two views' not.
    #[test]
    fn the_camera_keys_move_a_lone_view_per_tick() {
        const TICKS: i32 = 10;
        let step = Fixed::from_raw(3276);
        let Some((mut s, _)) = two_humans() else {
            eprintln!("no game data: skipped");
            return;
        };
        let neutral = [Driving::default(); 2];
        let before = s.camera(0).distance();
        s.nudge = (step, Fixed::ZERO);
        s.step_tick(&neutral, &[], TickRun::First);
        assert_eq!(s.camera(0).distance(), before, "two views");

        s.show(&[0]);
        for _ in 0..TICKS {
            s.step_tick(&neutral, &[], TickRun::First);
        }
        assert_eq!(
            s.camera(0).distance(),
            before + step * Fixed::from_int(TICKS)
        );
    }

    /// Each human drives with their own controls.
    #[test]
    fn each_human_drives_their_car() {
        let Some((mut s, _)) = two_humans() else {
            eprintln!("no game data: skipped");
            return;
        };
        s.start_at_once();
        let start = [s.cars[0].pos, s.cars[1].pos];
        // Player 2 starts behind: player 1 drives off, away from it. The grid slopes: player
        // 2 brakes, or the car would roll.
        let driving = [
            Driving::held(open_pod_physics::Input::ACCELERATE),
            Driving::held(open_pod_physics::Input::BRAKE),
        ];
        for _ in 0..2 * 60 {
            s.frame(&driving, FRAME);
        }
        // On the ground plane: a car settles onto the road at the start.
        let moved = |human: usize| {
            let by = s.cars[human].pos - start[human];
            FixedVec3::new(by.x, by.y, Fixed::ZERO).length()
        };
        assert!(
            moved(0) > Fixed::from_int(5),
            "player 1 moved {:?}",
            moved(0)
        );
        assert!(moved(1) < Fixed::ONE, "player 2 moved {:?}", moved(1));
    }

    /// The race is over once every human's is (all humans finished, then 3 s); the results mark
    /// both humans' rows.
    #[test]
    fn the_race_is_over_when_both_humans_are_done() {
        let Some((mut s, _)) = two_humans() else {
            eprintln!("no game data: skipped");
            return;
        };
        let over = |s: &mut Session, human: usize| {
            s.humans[human].race.as_mut().expect("race").over = true;
        };
        over(&mut s, 0);
        assert!(!s.race_over());
        over(&mut s, 1);
        assert!(s.race_over());

        let humans: Vec<usize> = s
            .results()
            .rows
            .iter()
            .filter(|row| row.player)
            .map(|row| row.racer)
            .collect();
        assert_eq!(humans, [0, 1]);
    }

    /// The results name player 2 with their best lap; the race's best is player 1's only if they
    /// drove it.
    #[test]
    fn the_results_hold_player_two() {
        let Some((mut s, _)) = two_humans() else {
            eprintln!("no game data: skipped");
            return;
        };
        let lap = Fixed::from_int(40);
        s.humans[1].name = "Second".to_owned();
        s.humans[1].race.as_mut().expect("race").best_lap = Some(lap);

        let results = s.results();
        let second = results.second.expect("player 2");
        assert_eq!(
            (second.name.as_str(), second.best_lap),
            ("Second", Some(lap))
        );
        let best = results.best_lap.expect("best lap");
        assert_eq!((best.name.as_str(), best.player), ("Second", false));
    }

    /// The rubber band: alone, every computer driver measures against player 1; with two humans,
    /// driver `k` against player `k & 1`.
    #[test]
    fn computer_drivers_measure_against_alternate_humans() {
        let order = [0, 1, 2, 3, 4, 5];
        let refs = |humans: usize, rivals: usize| -> Vec<usize> {
            (0..rivals)
                .map(|k| reference(k, Field::alone(humans, rivals), &order))
                .collect()
        };
        assert_eq!(refs(1, 4), [0; 4]);
        assert_eq!(refs(2, 4), [0, 1, 0, 1]);
    }

    /// More humans than computer drivers: driver `k` measures against the human at place
    /// `humans + k − racers / 2` among the humans, by rank.
    #[test]
    fn computer_drivers_few_measure_against_humans_by_rank() {
        // Two humans, one driver: the human behind, whoever it is.
        assert_eq!(reference(0, Field::alone(2, 1), &[2, 0, 1]), 1);
        assert_eq!(reference(0, Field::alone(2, 1), &[1, 2, 0]), 0);

        // Four humans, two drivers: places 1 and 2 among the humans.
        let order = [3, 4, 1, 5, 0, 2];
        assert_eq!(reference(0, Field::alone(4, 2), &order), 1);
        assert_eq!(reference(1, Field::alone(4, 2), &order), 0);
    }

    /// A network race: the drivers pace on the host's humans, as they run on its machine:
    /// of two, the one of the driver's racer number `& 1`.
    #[test]
    fn computer_drivers_pace_on_the_hosts_humans() {
        let order = [0, 1, 2, 3, 4, 5, 6];
        let refs = |pacers: usize| -> Vec<usize> {
            let field = Field {
                humans: 3,
                rivals: 4,
                pacers,
                watched: [PLAYER; 2],
            };
            (0..4).map(|k| reference(k, field, &order)).collect()
        };
        assert_eq!(refs(2), [1, 0, 1, 0]);
        assert_eq!(refs(1), [0; 4]);
    }

    /// The demo race, no human: the drivers pace on the cars the views watch, as the game's on its
    /// view table's: of two views, the one of the driver's racer number `& 1`.
    #[test]
    fn without_humans_the_drivers_pace_on_the_watched_cars() {
        let field = Field {
            humans: 0,
            rivals: 4,
            pacers: 0,
            watched: [2, 3],
        };
        let refs: Vec<usize> = (0..4).map(|k| reference(k, field, &[0, 1, 2, 3])).collect();
        assert_eq!(refs, [2, 3, 2, 3]);
    }

    /// Another racer for a view leaves its camera where it was, as the game's `set_view_car`: the
    /// chase swings round to the new car from there.
    #[test]
    fn a_new_racer_keeps_the_camera_where_it_was() {
        let Some((mut s, _)) = two_humans() else {
            return;
        };
        let before = s.camera(0).pose;
        s.watch_racer(0, 1, ViewSwitch::ByCar);
        assert_eq!(s.watched(0), 1);
        assert_eq!(s.camera(0).pose, before);
    }

    /// The demo's race: computer drivers only, a view of nobody's watching one of them.
    #[test]
    fn the_countdown_holds_the_drivers_out_of_reverse() {
        // The countdown's 5.5 s, less a little.
        const HELD_TICKS: usize = 320;

        let Some(data) = crate::fixtures::game_data() else {
            return;
        };
        let track = crate::fixtures::track(&data, crate::fixtures::TEST_TRACK);
        let (rivals, _) = crate::race_start::load_rivals(
            &data,
            open_pod_menu::Style::Voodoo,
            &track,
            Difficulty::Easy,
            &[],
            3,
        )
        .expect("rivals");
        let mut s = crate::race_start::start_session(
            &track,
            &[],
            &rivals,
            Difficulty::Easy,
            open_pod_physics::DamageMode::Local,
            crate::race_start::Run::race(1),
        )
        .expect("session");
        s.watch(0);

        for tick in 0..HELD_TICKS {
            s.step_tick(&[], &[], TickRun::First);
            assert_eq!(
                s.phase,
                StartMode::Countdown,
                "the countdown ended at tick {tick}"
            );
            assert!(
                s.cars.iter().all(|car| car.gear != Gear::Reverse),
                "a held car reversed at tick {tick}"
            );
        }
    }

    #[test]
    fn a_race_without_humans_runs_on_its_computer_drivers() {
        let Some(data) = crate::fixtures::game_data() else {
            return;
        };
        let track = crate::fixtures::track(&data, crate::fixtures::TEST_TRACK);
        let (rivals, _) = crate::race_start::load_rivals(
            &data,
            open_pod_menu::Style::Voodoo,
            &track,
            Difficulty::Easy,
            &[],
            3,
        )
        .expect("rivals");
        let mut s = crate::race_start::start_session(
            &track,
            &[],
            &rivals,
            Difficulty::Easy,
            open_pod_physics::DamageMode::Local,
            crate::race_start::Run::race(1),
        )
        .expect("session");
        s.watch(1);
        let start: Vec<FixedVec3> = s.cars.iter().map(|car| car.pos).collect();

        s.go();
        for _ in 0..300 {
            s.step_tick(&[], &[], TickRun::First);
        }

        assert_eq!(s.locals(), Vec::<usize>::new());
        assert_eq!(s.cars.len(), 3);
        for (car, start) in s.cars.iter().zip(start) {
            assert!(
                (car.pos - start).length() > Fixed::from_int(10),
                "a car stood"
            );
        }
        assert_eq!(s.watched(0), 1);
        let gap = (s.camera(0).pose.pos - s.cars[1].pos).length();
        assert!(gap < Fixed::from_int(30), "camera {gap:?} from the car");
        assert!(!s.race_over());
    }

    #[test]
    fn gears_have_their_names() {
        let mut s = session();
        assert_eq!(s.gear_name(), "N");
        s.cars[PLAYER].gear = Gear::Forward(3);
        assert_eq!(s.gear_name(), "3");
        s.cars[PLAYER].gear = Gear::Reverse;
        assert_eq!(s.gear_name(), "R");
    }
}
