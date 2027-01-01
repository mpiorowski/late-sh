//! The short lists a captain has thought out for the source. While nothing one is
//! made of has changed it is the same list, and nobody thinks it out again.

use super::chronicle::Day;
use super::kit::{Job, Rig};
use super::trials::brings;
use crate::app::atlas::content::stations::Kept;
use crate::app::atlas::expedition::Salvage;
use crate::app::atlas::ship::model::Ship;

/// Salvage that a purse may differ by and still be good for the same list.
const A_BAND: u32 = 10;

/// All that a list is made of.
pub(super) struct MadeOf {
    /// As [`brings`] has it, with nothing in its slots.
    boat: Ship,
    have: Vec<Kept>,
    band: u32,
    job: Job,
    /// What the house has won with.
    winners: Vec<Rig>,
}

impl MadeOf {
    pub(super) fn new(
        boat: &Ship,
        have: &[Kept],
        purse: Salvage,
        job: &Job,
        winners: Vec<Rig>,
    ) -> MadeOf {
        let bare = Rig {
            guns: Vec::new(),
            parts: Vec::new(),
        };
        MadeOf {
            boat: Ship {
                spikes: boat.spikes,
                ..brings(boat, &bare)
            },
            have: have.to_vec(),
            band: purse.0 / A_BAND,
            job: job.clone(),
            winners,
        }
    }

    fn is_the_same(&self, other: &MadeOf) -> bool {
        self.band == other.band
            && self.job == other.job
            && self.boat == other.boat
            && self.winners == other.winners
            && are_alike(&self.have, &other.have)
    }
}

/// Whether there is as much of everything, in whatever order.
fn are_alike(have: &[Kept], other: &[Kept]) -> bool {
    let count = |all: &[Kept], one: &Kept| all.iter().filter(|kept| *kept == one).count();
    have.len() == other.len() && have.iter().all(|one| count(have, one) == count(other, one))
}

struct Listed {
    made_of: MadeOf,
    /// The last day it was of use.
    on: Day,
    list: Vec<Rig>,
}

/// The lists of one captain. Whenever a new one is thought out, those that were of
/// no use since the day before are thrown away.
#[derive(Default)]
pub(super) struct Lists(Vec<Listed>);

impl Lists {
    /// The list they have for this, or the one they `think` out from what the house
    /// has won with. As the purse may be a little smaller than it was, something on
    /// it may be a little too dear.
    pub(super) fn ask(
        &mut self,
        day: Day,
        made_of: MadeOf,
        think: impl FnOnce(&[Rig]) -> Vec<Rig>,
    ) -> Vec<Rig> {
        let mut known = self.0.iter();
        match known.position(|one| one.made_of.is_the_same(&made_of)) {
            Some(at) => {
                let one = &mut self.0[at];
                one.on = day;
                one.list.clone()
            }
            None => {
                self.0.retain(|one| one.on.0 + 1 >= day.0);
                let list = think(&made_of.winners);
                self.0.push(Listed {
                    made_of,
                    on: day,
                    list: list.clone(),
                });
                list
            }
        }
    }
}
