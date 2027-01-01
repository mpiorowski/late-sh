//! What waits on you, as the `now` tile lists it under the backtick stops
//! (`now.rs`). Every row is a thing the session already knows about (the
//! house's news you have not read, a daily match with a result you have
//! not looked at, a DM or a mention unread, a companion uncared for
//! today), and each row clears on the act that answers it: the care rows
//! on the UTC day, so they come back each morning, the rest on the read. A daily match on your move is not here:
//! it is a stop on the backtick cycle, listed with the others. Nothing here
//! fetches or decides what is unread: `items` orders what the glue hands it
//! (`App::attention_items`, which asks chat and the daily board). Pure, so
//! the renderer and the keys read the same rows: the row a key names is
//! the row that opens.

use uuid::Uuid;

use super::state::HouseKey;

/// One row of the list, in the order `items` puts them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    /// The bulletin (`app/bulletin`) holds `unread` items new to you.
    Bulletin { unread: usize },
    /// A finished daily match whose result you have not looked at.
    Result {
        game: &'static str,
        opponent: String,
    },
    /// A DM with unread messages; `peer` is the other person's name.
    Dm {
        room_id: Uuid,
        peer: String,
        unread: i64,
    },
    /// An unread mention; `room` is `None` for a room with no name.
    Mention {
        room_id: Uuid,
        message_id: Uuid,
        actor: String,
        room: Option<String>,
    },
    /// The tank has not eaten today (owners only).
    FeedTank,
    /// The tree has not been watered today.
    WaterTree,
    /// The pet has not been petted today (owners only, while it is out).
    PetPet,
}

impl Item {
    /// The row's words. A companion's is the one word the tile's care row
    /// lists it by (`now.rs` folds the three into one row).
    pub fn label(&self) -> String {
        match self {
            Item::Bulletin { unread } => format!("bulletin · {unread} new"),
            Item::Result { game, opponent } => format!("result: {game} vs {opponent}"),
            Item::Dm { peer, unread, .. } => format!("@{peer} · {unread} new"),
            Item::Mention { actor, room, .. } => match room {
                Some(room) => format!("@{actor} in #{room}"),
                None => format!("@{actor} mentioned you"),
            },
            Item::FeedTank => "tank".to_string(),
            Item::WaterTree => "tree".to_string(),
            Item::PetPet => "pet".to_string(),
        }
    }

    /// The glyph before the words.
    pub fn glyph(&self) -> &'static str {
        match self {
            Item::Bulletin { .. } => "▤",
            Item::Result { .. } => "■",
            Item::Dm { .. } => "✉",
            Item::Mention { .. } => "@",
            Item::FeedTank | Item::WaterTree | Item::PetPet => "∘",
        }
    }

    /// The Home key that opens a companion's own modal, where its chore is
    /// done: the reef's `a`, the bonsai's `w`, the pet's `p`. `None` for a
    /// row that is not a chore; the tile folds the chores into one care row
    /// that names each one's key.
    pub fn care_key(&self) -> Option<HouseKey> {
        match self {
            Item::FeedTank => Some(HouseKey::Reef),
            Item::WaterTree => Some(HouseKey::Tend),
            Item::PetPet => Some(HouseKey::Care),
            Item::Bulletin { .. }
            | Item::Result { .. }
            | Item::Dm { .. }
            | Item::Mention { .. } => None,
        }
    }
}

/// A daily match as the list needs it: the game's label and the other
/// player's name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    pub game: &'static str,
    pub opponent: String,
}

/// What the session knows, gathered by the glue each frame and each key.
/// The care flags are already gated on ownership: an unowned tank or pet
/// is never due, nor is a pet its owner put away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inputs {
    /// How many of the bulletin's items are new to you; no row at zero.
    pub bulletin_unread: usize,
    /// Finished matches you have not looked at, newest finish first.
    pub results: Vec<Match>,
    /// The unread DMs, then the unread mentions, each in chat's order
    /// (`ChatState::unread_dms`, `ChatState::unread_mentions`).
    pub unread: Vec<Item>,
    pub tank_due: bool,
    pub tree_due: bool,
    pub pet_due: bool,
}

/// The list, in the order a glance wants: the house's news, what
/// finished, then people (DMs, mentions), then the companions: the tree,
/// the pet, the tank. Empty when nothing waits.
pub fn items(inputs: Inputs) -> Vec<Item> {
    let mut rows: Vec<Item> = Vec::new();
    match inputs.bulletin_unread {
        0 => {}
        unread => rows.push(Item::Bulletin { unread }),
    }
    rows.extend(inputs.results.into_iter().map(|m| Item::Result {
        game: m.game,
        opponent: m.opponent,
    }));
    rows.extend(inputs.unread);
    if inputs.tree_due {
        rows.push(Item::WaterTree);
    }
    if inputs.pet_due {
        rows.push(Item::PetPet);
    }
    if inputs.tank_due {
        rows.push(Item::FeedTank);
    }
    rows
}

/// Today's care for one companion: tended, still due, or not asked for
/// (`NotOwned`: a pet its owner put away, `App::pet_out`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chore {
    Done,
    Due,
    NotOwned,
}

impl Chore {
    pub fn of(owned: bool, done_today: bool) -> Self {
        match (owned, done_today) {
            (false, _) => Chore::NotOwned,
            (true, true) => Chore::Done,
            (true, false) => Chore::Due,
        }
    }
}

/// The three once-a-day chores, read off the session by the glue
/// (`App::care_today`): what the care row and the status line's Care
/// count come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Care {
    pub bonsai: Chore,
    pub tank: Chore,
    pub pet: Chore,
}

impl Care {
    /// How many owned companions still wait on today's care.
    pub fn due_count(&self) -> usize {
        [self.bonsai, self.tank, self.pet]
            .into_iter()
            .filter(|chore| *chore == Chore::Due)
            .count()
    }
}

#[cfg(test)]
#[path = "attention_test.rs"]
mod attention_test;
