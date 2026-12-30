//! What an expedition can find: the closed set of places on the map and how
//! rare each is. The world decides what a sector holds, the picture draws
//! it, and both read the kind from here.

use super::content::stations::StationId;

/// A kind of place. One picture family each (`picture::draw`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SiteKind {
    /// A barren world of rock and craters.
    Rock,
    /// A frozen world.
    Ice,
    /// A banded gas giant.
    Gas,
    /// A field of drifting rock with no world in it.
    Belt,
    /// A world under water, with cloud.
    Ocean,
    /// A world with rings.
    Ringed,
    /// A world under one great storm.
    Storm,
    /// Two worlds turning around each other.
    Twin,
    /// A living world, green and blue.
    Garden,
    /// A dead ship, adrift.
    Wreck,
    /// Something built, on a world nobody lives on.
    Ruin,
    /// A thing that should not be there.
    Anomaly,
    /// A place where somebody keeps a counter. Which one is for the picture
    /// and the rules: what a captain may be told of it is
    /// `voyage::station::known`.
    Station(StationId),
}

/// How often a kind turns up. Ordered, rarest last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
    Singular,
}

impl SiteKind {
    /// The ones a sector gets by luck. A station is put where it is
    /// (`World::new`).
    pub const WILD: [SiteKind; 12] = [
        SiteKind::Rock,
        SiteKind::Ice,
        SiteKind::Gas,
        SiteKind::Belt,
        SiteKind::Ocean,
        SiteKind::Ringed,
        SiteKind::Storm,
        SiteKind::Twin,
        SiteKind::Garden,
        SiteKind::Wreck,
        SiteKind::Ruin,
        SiteKind::Anomaly,
    ];

    pub fn rarity(self) -> Rarity {
        match self {
            SiteKind::Rock | SiteKind::Ice | SiteKind::Gas | SiteKind::Belt => Rarity::Common,
            SiteKind::Ocean | SiteKind::Ringed | SiteKind::Storm | SiteKind::Twin => {
                Rarity::Uncommon
            }
            SiteKind::Garden | SiteKind::Wreck | SiteKind::Ruin => Rarity::Rare,
            // There is one of each kind of station in a world, or none.
            SiteKind::Anomaly | SiteKind::Station(_) => Rarity::Singular,
        }
    }

    /// The words on the find card under the name.
    pub fn label(self) -> &'static str {
        match self {
            SiteKind::Rock => "barren world",
            SiteKind::Ice => "ice world",
            SiteKind::Gas => "gas giant",
            SiteKind::Belt => "drift field",
            SiteKind::Ocean => "ocean world",
            SiteKind::Ringed => "ringed world",
            SiteKind::Storm => "storm world",
            SiteKind::Twin => "twin worlds",
            SiteKind::Garden => "garden world",
            SiteKind::Wreck => "wreck",
            SiteKind::Ruin => "ruin",
            SiteKind::Anomaly => "anomaly",
            SiteKind::Station(_) => "station",
        }
    }
}

impl Rarity {
    pub fn label(self) -> &'static str {
        match self {
            Rarity::Common => "common",
            Rarity::Uncommon => "uncommon",
            Rarity::Rare => "rare",
            Rarity::Singular => "singular",
        }
    }
}
