//! The expedition: a trip the ship makes on its own, by the same encounters
//! and the same fights, played by the autopilot. Pure.
//!
//! `atlas/expedition.rs` is the first rules' file of the same name. What
//! stands there and stays is `Chart`, `Bases`, `Sky`, `Flight` (how long a
//! distance takes), `check_ground` and the units.
//!
//! Leaving on one is `flight::act` with `HelmOrder::SendOut`. Crew who fell
//! come home badly hurt and a hull at zero comes home at one, because on
//! autopilot nobody dies and nothing is wrecked.

use chrono::{DateTime, Utc};

use super::encounter::Belt;
use super::event::{self, Scene};
use super::model::{Cargo, ChoiceId, Encounter, ExpeditionEnd, ExpeditionReport, Shade};
use super::rumour;
use super::spoils::{self, Came};
use super::{encounter, flight};
use crate::app::atlas::base::outpost;
use crate::app::atlas::content::conditions::ConditionId;
use crate::app::atlas::content::events::EventId;
use crate::app::atlas::content::foes::FoeId;
use crate::app::atlas::content::signal::HEART_FOE;
use crate::app::atlas::expedition::RollSeed;
use crate::app::atlas::fight::autopilot;
use crate::app::atlas::fight::model::{FightEnd, FightSetup};
use crate::app::atlas::house::bearing;
use crate::app::atlas::house::model::{Deed, HouseMap, WorldPhase};
use crate::app::atlas::ship::captain::{Captain, Whereabouts};
use crate::app::atlas::ship::model::{CrewMember, Ship};
use crate::app::atlas::unit::{CaptainId, Health, HullPoints};
use crate::app::atlas::world::{Coord, Dice, SiteSlot, Stream};

/// How well somebody is who would have died with a captain at the helm.
const BADLY_HURT: Health = Health(10);

/// Land an expedition whose time has come, against the map as it stands
/// now: whoever lands first is the finder. The ship is docked where it left
/// from, worse for wear, and what it brought is banked. `None` when the ship
/// is not on one or it is not due.
pub fn land(
    captain: &mut Captain,
    me: CaptainId,
    map: &HouseMap,
    now: DateTime<Utc>,
) -> Option<(ExpeditionReport, Vec<Deed>)> {
    let flown = match &captain.whereabouts {
        Whereabouts::Expedition(flown) if flown.lands_at <= now => flown.clone(),
        Whereabouts::Expedition(_)
        | Whereabouts::Docked { .. }
        | Whereabouts::Voyage(_)
        | Whereabouts::Homeward(_)
        | Whereabouts::Adrift(_) => return None,
    };
    let knew = captain.rumours.clone();
    let mut trip = Trip {
        me,
        map,
        at: flown.target,
        dice: Dice::new(flown.luck.0, Stream::Errand),
        hold: Cargo::EMPTY,
        captain,
    };
    let (end, mut came) = trip.meet();
    trip.listen(&end, &came.deeds);
    // The day is the one it was there, however late the landing is worked out.
    let day = flown.lands_at.date_naive();
    came.deeds.extend(bearing::taken(map, &came.deeds, day));
    let brought = trip.hold;
    let finds = came
        .deeds
        .iter()
        .filter_map(|deed| {
            if let Deed::Found { slot, .. } = deed {
                Some(*slot)
            } else {
                None
            }
        })
        .collect::<Vec<SiteSlot>>();
    flight::moor(captain, outpost::shelter(map, flown.from), brought.clone());
    let report = ExpeditionReport {
        flown,
        end,
        brought,
        finds,
        heard: rumour::news(&knew, &captain.rumours),
    };
    Some((report, came.deeds))
}

struct Trip<'a> {
    me: CaptainId,
    map: &'a HouseMap,
    at: Coord,
    dice: Dice,
    hold: Cargo,
    captain: &'a mut Captain,
}

impl Trip<'_> {
    fn meet(&mut self) -> (ExpeditionEnd, Came) {
        match self.map.phase {
            WorldPhase::Open => {}
            // Nothing on a finished map moves: the ship turns round.
            WorldPhase::Closed { .. } => return (ExpeditionEnd::AlreadyLit, Came::nothing()),
        }
        if let Some(shade) = encounter::shade(self.map, self.at) {
            return self.face(shade);
        }
        if self.map.chart.is_lit(self.at) {
            let ship = &self.captain.ship;
            let (_, mut came) =
                spoils::search(self.map, self.at, ship, &mut self.hold, &mut self.dice);
            came.gained
                .add(spoils::glean(self.map, self.at, ship, &mut self.hold));
            came.add(spoils::recover(
                self.map,
                self.me,
                self.at,
                ship,
                &mut self.hold,
            ));
            return (ExpeditionEnd::AlreadyLit, came);
        }
        let holds = encounter::holds(&self.map.world, self.at);
        match holds.encounter {
            Encounter::Nest(foe) => match self.fight(foe, holds.condition) {
                FightEnd::Won => (ExpeditionEnd::Won { foe }, self.clear_of(foe)),
                FightEnd::Left | FightEnd::FoeLeft | FightEnd::HullLost | FightEnd::CrewLost => {
                    self.turn_back(foe)
                }
            },
            // The autopilot looks and says what it saw. The sector waits,
            // scouted, for a captain to make up their mind there, and what
            // the safe choice gives is given the first time alone.
            Encounter::Event(event) => {
                let mut came = Came::nothing();
                if let Some(scouted) = event::scouted(self.map, self.at) {
                    came = self.safely(event);
                    came.deeds.push(scouted);
                }
                (ExpeditionEnd::Event { event }, came)
            }
            Encounter::Still => (ExpeditionEnd::Still, self.light()),
            Encounter::OldSignal if encounter::is_static(self.map, self.at) => {
                (ExpeditionEnd::Static, Came::nothing())
            }
            // It takes a captain, and more than one. The ship finds out how
            // hard and says where.
            Encounter::OldSignal => {
                self.fight(HEART_FOE, holds.condition);
                self.turn_back(HEART_FOE)
            }
        }
    }

    /// What the ship heard out there: in the log of a wreck it took in, and
    /// by luck where few have been. One that was turned back heard nothing:
    /// it never got to where there is something to hear. Nor did one that
    /// heard only static.
    fn listen(&mut self, end: &ExpeditionEnd, deeds: &[Deed]) {
        match self.map.phase {
            WorldPhase::Open => {}
            WorldPhase::Closed { .. } => return,
        }
        let rumours = &mut self.captain.rumours;
        rumour::read_logs(rumours, self.map, self.me, deeds, self.at, &mut self.dice);
        let was_there = match end {
            ExpeditionEnd::Won { .. }
            | ExpeditionEnd::Held { .. }
            | ExpeditionEnd::TookBack { .. }
            | ExpeditionEnd::Event { .. }
            | ExpeditionEnd::Still
            | ExpeditionEnd::AlreadyLit => true,
            ExpeditionEnd::TurnedBack { .. } | ExpeditionEnd::Static => false,
        };
        let is_far = match encounter::belt(self.at) {
            Belt::Near | Belt::Mid => false,
            Belt::Far | Belt::Deep => true,
        };
        if was_there && is_far && self.dice.chance(rumour::HEARD_FAR_OUT) {
            rumour::hear(rumours, self.map, self.at, &mut self.dice);
        }
    }

    /// What came with the dark, on a sector that is dim or one it took.
    fn face(&mut self, shade: Shade) -> (ExpeditionEnd, Came) {
        let foe = shade.foe;
        match self.fight(foe, shade.condition) {
            FightEnd::Won if self.map.chart.is_dim(self.at) => {
                let (map, at, ship) = (self.map, self.at, &self.captain.ship);
                let mut came = Came::nothing();
                came.gained = spoils::trophy(map, at, foe, ship, &mut self.hold, &mut self.dice);
                came.add(spoils::keep(map, self.me, at, ship, &mut self.hold));
                (ExpeditionEnd::Held { foe }, came)
            }
            FightEnd::Won => (ExpeditionEnd::TookBack { foe }, self.clear_of(foe)),
            FightEnd::Left | FightEnd::FoeLeft | FightEnd::HullLost | FightEnd::CrewLost => {
                self.turn_back(foe)
            }
        }
    }

    /// `foe` was in a dark sector and is beaten.
    fn clear_of(&mut self, foe: FoeId) -> Came {
        let mut came = Came::nothing();
        came.gained = spoils::loot(
            self.map,
            self.at,
            foe,
            &self.captain.ship,
            &mut self.hold,
            &mut self.dice,
        );
        came.add(self.light());
        came
    }

    fn light(&mut self) -> Came {
        spoils::clear(
            self.map,
            self.me,
            self.at,
            &self.captain.ship,
            &mut self.hold,
        )
    }

    fn turn_back(&self, foe: FoeId) -> (ExpeditionEnd, Came) {
        let came = Came {
            gained: Cargo::EMPTY,
            deeds: event::scouted(self.map, self.at).into_iter().collect(),
        };
        (ExpeditionEnd::TurnedBack { foe }, came)
    }

    /// The safe choice of an event, none of whose outcomes is a fight.
    fn safely(&mut self, event: EventId) -> Came {
        let ship = &mut self.captain.ship;
        let outcome = event::outcome(event, ChoiceId::Safe, ship, &self.hold, &mut self.dice)
            .expect("the safe choice is open to every ship");
        let (came, _) = event::apply(
            outcome.effects,
            &mut Scene {
                map: self.map,
                at: self.at,
                ship,
                designs: &mut self.captain.designs,
                rumours: &mut self.captain.rumours,
                cargo: &mut self.hold,
                dice: &mut self.dice,
            },
        );
        came
    }

    /// Fight it, and bring the ship and everybody aboard out of it.
    fn fight(&mut self, foe: FoeId, condition: Option<ConditionId>) -> FightEnd {
        let before = &self.captain.ship;
        let report = autopilot::autoplay(&FightSetup {
            ship: before.clone(),
            foe,
            condition,
            luck: RollSeed(self.dice.next()),
        });
        let after = report.ship;
        let crew: Vec<CrewMember> = before
            .crew
            .iter()
            .map(
                |hand| match after.crew.iter().find(|back| back.id == hand.id) {
                    Some(back) => back.clone(),
                    None => CrewMember {
                        health: BADLY_HURT.min(hand.health),
                        ..hand.clone()
                    },
                },
            )
            .collect();
        self.captain.ship = Ship {
            hull: after.hull.max(HullPoints(1)),
            crew,
            ..after
        };
        report.end
    }
}
