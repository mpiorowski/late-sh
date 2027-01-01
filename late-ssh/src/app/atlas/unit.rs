//! Contract. The units and ids the atlas' folders pass to each other, each
//! its own type so the wrong one does not compile. The units the map and
//! the bank count in are older and live beside their rules: `Coord` and
//! `Distance` in `world.rs`, `Fuel`, `Salvage`, `Hours`, `RollSeed` and
//! `ShipPoints` (a ship's reactor) in `expedition.rs`.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Real time between two beats of a fight a person is flying.
pub const BEAT: Duration = Duration::from_millis(400);

/// Beats of a fight's clock: a moment on it, or how long something takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Beats(pub u32);

/// Power from the reactor, or what a system or a gun takes of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Power(pub u8);

/// How far a system is built, which is the most power it takes. Zero is a
/// system the ship has not got.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Level(pub u8);

/// A hull's strength, whole or left. A ship at zero does not fly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct HullPoints(pub u16);

/// How well a crew member or a mote is, up to [`Health::FULL`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Health(pub u8);

impl Health {
    pub const FULL: Health = Health(100);
}

/// Shield layers. One stops one shot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Layers(pub u8);

/// Spikes a spike gun fires, one a shot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Spikes(pub u8);

/// A share or a chance in a hundred.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Percent(pub u8);

/// Captains who must each win a shared fight once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Wins(pub u8);

/// A player, as the rules know them: their `users.id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CaptainId(pub Uuid);

/// A wreck's cargo on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WreckId(pub Uuid);

/// One siege of one outpost.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SiegeId(pub Uuid);

/// One expedition and the report it comes home with.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ExpeditionId(pub Uuid);
