//! Every number of the fight's rules in one place, for whoever balances it.
//! What a gun, a body or a part is worth is in `content/`; what they all run
//! on is here. The arena (`arena_test.rs`) measures what a change does.

use crate::app::atlas::ship::model::Mastery;
use crate::app::atlas::unit::{Health, Percent};

// Shields. The first power buys a layer and the second makes layers come
// back sooner, the third a layer again, and so on.

/// Power a layer takes.
pub(super) const POWER_PER_LAYER: u8 = 2;

/// Beats until the next layer is back, for shields working at `power`.
pub(super) fn regrow(power: u8) -> u32 {
    match power {
        0 | 1 => 70,
        2 | 3 => 60,
        4 | 5 => 54,
        _ => 50,
    }
}

// Dodging, in shots out of a hundred.

pub(super) const DODGE_PER_ENGINE: u16 = 10;
/// The same for a level of a body's tail: it has fewer of them, and nobody
/// at a helm.
pub(super) const DODGE_PER_TAIL: u16 = 15;
/// What it adds to the chance of a miss when the eyes of whoever shot are
/// broken down, and half of it when they are half broken.
pub(super) const WILD_MOST: u16 = 45;
/// Something always gets through.
pub(super) const DODGE_MOST: u16 = 80;

/// What a crew member at the helm or the engines adds to the dodge.
pub(super) fn dodge_bonus(mastery: Mastery) -> u16 {
    match mastery {
        Mastery::Green => 1,
        Mastery::Able => 3,
        Mastery::Veteran => 5,
    }
}

/// How much faster a system works with somebody at it, in percent.
pub(super) fn work_bonus(mastery: Mastery) -> u32 {
    match mastery {
        Mastery::Green => 10,
        Mastery::Able => 20,
        Mastery::Veteran => 35,
    }
}

/// The same for a body, whose parts work by themselves: its shell grows back
/// fast, and its throat is no quicker than the table says.
pub(super) const BODY_SHELL: u32 = 125;
pub(super) const BODY_GUNS: u32 = 0;

/// How fast hands clear, mend and fight, in percent of a green hand.
pub(super) fn hand_speed(mastery: Mastery) -> u32 {
    match mastery {
        Mastery::Green => 100,
        Mastery::Able => 130,
        Mastery::Veteran => 170,
    }
}

/// How much slower the guns and the shell of a body are with its heart broken
/// down, in percent, and half of it with the heart half broken.
pub(super) const FAINT_MOST: u32 = 35;

/// How much faster a ship's guns charge for each power nothing else has asked
/// for, in percent, and how much of it they can use.
pub(super) const SPARE: u32 = 12;
pub(super) const SPARE_MOST: u8 = 4;

// The jump drive, in hundredths of a percent a beat.

pub(super) const DRIVE_BASE: u32 = 20;
pub(super) const DRIVE_PER_ENGINE: u32 = 35;
/// The same for a body's tail: what runs is gone in twenty seconds.
pub(super) const DRIVE_PER_TAIL: u32 = 60;

/// Beats an engine takes to come up to a power it was given. It is lost at
/// once.
pub(super) const TURNS_UP: u32 = 4;

// A foe's rhythm, in percent of what is so for a steady one.

/// How fast guns charge while it pours.
pub(super) const POURS: u32 = 200;
/// What a hit takes off its hull while it is shut, where only a spike gets as
/// far, and while it is open.
pub(super) const SHUT: u32 = 50;
pub(super) const OPEN: u32 = 200;
/// Beats between two falls of static while the air is thick.
pub(super) const THICK_FALLS: u32 = 10;

// Shots.

/// How fast a gun that is switched off charges on a ship where one does at
/// all, in percent of one that has its power.
pub(super) const DARK_CHARGE: u32 = 50;

/// Beats a shot flies, by what it is. A volley fired together lands in the
/// order a volley wants: jammers, scatter, the small pulses, spikes, the
/// heavy pulses, then cutters.
pub(super) const FLIGHT_JAMMER: u32 = 2;
pub(super) const FLIGHT_SCATTER: u32 = 3;
pub(super) const FLIGHT_PULSE: u32 = 4;
pub(super) const FLIGHT_SPIKE: u32 = 6;
pub(super) const FLIGHT_HEAVY: u32 = 9;
pub(super) const FLIGHT_CUTTER: u32 = 10;
pub(super) const FLIGHT_BROOD: u32 = 10;
/// The hull a single shot takes from which it is a heavy one.
pub(super) const HEAVY: u16 = 4;

// Damage.

/// What a hit takes off the hull through a room that is already broken down,
/// in percent of what it takes through a sound one.
pub(super) const WOUND: u32 = 150;

/// The most levels a helm and a plain room can be down.
pub(super) const ROOM_DAMAGE_MOST: u8 = 2;
/// The most power a hurt heart takes off, as a share of the reactor.
pub(super) const HEART_DAMAGE_MOST: Percent = Percent(50);

// Hands. Work is in hundredths of a beat of one green hand.

/// Beats of work to bring back a level.
pub(super) const MEND_WORK: u32 = 24;
/// How fast a body mends the one part it looks after, in percent of a green
/// hand, and how fast every other.
pub(super) const BODY_TENDS: u32 = 100;
pub(super) const BODY_NEGLECTS: u32 = 20;

// Static.

pub(super) const STATIC_WHOLE: Percent = Percent(100);
/// Strength a green hand takes off it a beat, in percent.
pub(super) const STATIC_CLEARED: u32 = 400;
/// What it loses a beat in a room that takes no power.
pub(super) const STATIC_STARVED: u32 = 200;
/// What a body shakes off by itself.
pub(super) const STATIC_SHAKEN: u32 = 100;
/// Beats between two crawls.
pub(super) const STATIC_CRAWLS: u32 = 30;
/// Hull it eats every time it crawls, or would, from a room that takes power.
pub(super) const STATIC_EATS: u16 = 1;
/// Health it takes from everybody in it, in percent of a point a beat.
pub(super) const STATIC_BURNS: u32 = 50;
/// Power a room full of it gives, on a ship where it gives any.
pub(super) const STATIC_STOKES: u8 = 2;

// People.

/// What a mote comes aboard with.
pub(super) const MOTE_HEALTH: Health = Health(60);
/// More than this many motes never fit aboard.
pub(super) const MOTES_MOST: usize = 6;
/// Health a green hand and a mote take off whom they fight, in percent of a
/// point a beat.
pub(super) const CREW_HITS: u32 = 300;
pub(super) const MOTE_HITS: u32 = 150;
/// One beat in this many, a mote with nobody to fight breaks a level.
pub(super) const MOTE_WRECKS: u64 = 25;
/// Health a point of medbay power gives a beat, in percent of a point.
pub(super) const HEALS: u32 = 60;
/// Under this somebody is badly hurt.
pub(super) const BADLY_HURT: Health = Health(34);

// Practice: what counts how much towards a skill.

pub(super) const PRACTICE_DODGE: u16 = 3;
pub(super) const PRACTICE_LAYER: u16 = 2;
pub(super) const PRACTICE_SHOT: u16 = 1;
pub(super) const PRACTICE_MEND: u16 = 2;
pub(super) const PRACTICE_CLEAR: u16 = 3;
pub(super) const PRACTICE_KILL: u16 = 5;
/// The most one hand learns in one fight, over all of their skills. A won
/// fight seldom teaches half of it (one hand in twenty comes near); a fight
/// drawn out behind the shields would teach ten times as much.
pub(super) const PRACTICE_MOST: u16 = 40;
