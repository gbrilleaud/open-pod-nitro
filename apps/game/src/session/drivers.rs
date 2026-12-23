// SPDX-License-Identifier: GPL-3.0-or-later
//! The computer drivers and the autopilots: their cars, their moves and what they see of the race.

use open_pod_formats::track::{Competitor, GridSlot, Track};
use open_pod_math::{Fixed, FixedVec3};
use open_pod_physics::{
    Action, AiDriver, AiShared, AiTrack, Car, CollisionWorld, Controller, Difficulty, Race,
    RaceView, Racer, Scripting, Standing, TICK_DT, WHEELS,
};

use super::{PLAYER, Session, car_pose};
use crate::rivals::{AiState, Rival};

/// After the race, the computer drivers race on at most this long (300 s).
const RACE_ON: Fixed = Fixed::from_int(300);

impl Session {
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
            if self.start.counting_down() {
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
    pub(super) fn hand_overs(&mut self) {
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
    pub(super) fn hand_over(&mut self, human: usize, to: Controller) {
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
    pub(super) fn pilot_controls(&mut self) -> Vec<Option<open_pod_physics::Input>> {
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
    pub(super) fn pilots_follow(&mut self, before: &[FixedVec3]) {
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
    pub(super) fn moment(&self) -> Moment {
        Moment {
            standings: self.standings(),
            laps: self.laps(),
            countdown: self.start.counting_down(),
            shortcut_reveals: self.script_state.shortcut_reveals(),
        }
    }

    /// Each racer's rank and lap, as the rubber band reads them.
    pub(super) fn standings(&self) -> Vec<Standing> {
        (0..self.cars.len())
            .map(|r| Standing {
                rank: self.ranking.rank(r),
                lap: self.race_of(r).map_or(0, |race| race.progress.lap),
            })
            .collect()
    }

    pub(super) fn drive_rivals(&mut self, drivers: Drivers) {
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
    pub(super) fn answer_pushes(&mut self) {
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

    pub(super) fn field(&self) -> Field {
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

    /// The drivers' stuck timers, cleared on every countdown tick as the game does every
    /// countdown frame: held on the grid, they would reverse after 2 s.
    pub(super) fn clear_stuck_timers(&mut self) {
        for rival in &mut self.rivals {
            rival.driver.clear_stuck();
        }
        for pilot in self.humans.iter_mut().filter_map(|h| h.pilot.as_mut()) {
            pilot.clear_stuck();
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
}

/// Which computer drivers drive this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Drivers {
    All,
    /// Those not finished: the race is over.
    StillRacing,
}

/// What the computer drivers read of the race at a tick, owned so the session can lend its
/// parts apart.
pub(super) struct Moment {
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
pub(super) struct Field {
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
