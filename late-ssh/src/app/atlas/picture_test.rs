use super::content::stations::StationId;
use super::picture::{Cell, HEIGHT, Picture, WIDTH, draw};
use super::site::SiteKind;

/// The first seeds of every kind, taken as they come and not picked, so the
/// file also shows what a player really gets.
const GALLERY_SEEDS: [u64; 4] = [1, 2, 3, 4];
const GALLERY: &str = include_str!("picture_gallery.txt");

/// Seeds drawn of each kind to measure how alike they are.
const DRAWN: u64 = 200;

fn stations() -> impl Iterator<Item = SiteKind> {
    StationId::ALL.into_iter().map(SiteKind::Station)
}

fn every_kind() -> impl Iterator<Item = SiteKind> {
    SiteKind::WILD.into_iter().chain(stations())
}

/// Every character a picture may use: printable ASCII and the braille
/// patterns, all one cell wide in every terminal (neither block is East
/// Asian Ambiguous or Wide). The empty pattern is left out: a space is the
/// one way to be empty.
fn allowed(ch: char) -> bool {
    matches!(ch, ' '..='~' | '\u{2801}'..='\u{28ff}')
}

/// What the eye gets from each cell: its colour by how much of it is inked.
fn look(picture: &Picture) -> Vec<[f32; 3]> {
    picture
        .rows()
        .iter()
        .flatten()
        .map(|Cell { ch, ink }| {
            let dots = match ch {
                ' ' => 0,
                '\u{2801}'..='\u{28ff}' => (*ch as u32 - 0x2800).count_ones(),
                _ => 1,
            };
            [ink.r, ink.g, ink.b].map(|v| f32::from(v) * dots as f32)
        })
        .collect()
}

/// 0 for the same picture, 1 for two with no ink in common.
fn apart(a: &[[f32; 3]], b: &[[f32; 3]]) -> f32 {
    let (mut off, mut all) = (0.0, 0.0);
    for (a, b) in a.iter().flatten().zip(b.iter().flatten()) {
        off += (a - b).abs();
        all += a + b;
    }
    off / all
}

/// See it in colour with `--no-capture`. After a change that means to redraw
/// (which redraws every find players already own), look at the new gallery
/// and paste it from the failure.
#[test]
fn the_gallery_is_unchanged() {
    let mut plain = String::new();
    let wild = SiteKind::WILD.into_iter().map(|kind| (kind, 4));
    for (kind, seeds) in wild.chain(stations().map(|kind| (kind, 2))) {
        for seed in GALLERY_SEEDS.into_iter().take(seeds) {
            let picture = draw(kind, seed);
            let title = format!("{} ({kind:?}, seed {seed})", kind.label());
            println!("{title}\n{}", picture.ansi());
            plain.push_str(&title);
            plain.push('\n');
            for line in picture.plain().lines() {
                plain.push_str(&format!("|{line}|\n"));
            }
            plain.push('\n');
        }
    }
    assert!(plain == GALLERY, "the gallery changed, it is now:\n{plain}");
}

/// The bar the game stands on: a find looks like nothing else on the map.
///
/// For scale, on the same measure: a picture against itself with its colours
/// swapped is 0.09 to 0.26 by kind, and against itself moved one cell over
/// is 0.23 to 0.40. A generator that only recoloured or nudged one design
/// would average there.
#[test]
fn two_hundred_finds_of_a_kind_are_two_hundred_pictures() {
    /// Measured 0.54 (ruin, which always has a ground) to 0.80 (belt).
    const AVERAGE_FLOOR: f32 = 0.5;
    /// The closest of the 19,900 pairs. Measured 0.19 (ice) to 0.39 (belt).
    const CLOSEST_FLOOR: f32 = 0.17;

    for kind in SiteKind::WILD {
        let looks: Vec<_> = (0..DRAWN).map(|seed| look(&draw(kind, seed))).collect();
        let (mut sum, mut pairs, mut closest) = (0.0, 0, (1.0, 0, 0));
        for (i, a) in looks.iter().enumerate() {
            for (j, b) in looks.iter().enumerate().take(i) {
                let gap = apart(a, b);
                sum += gap;
                pairs += 1;
                if gap < closest.0 {
                    closest = (gap, j, i);
                }
            }
        }
        let average = sum / pairs as f32;
        let (gap, a, b) = closest;
        println!("{kind:?}: average {average:.3}, closest {gap:.3} (seeds {a} and {b})");
        assert!(
            average > AVERAGE_FLOOR,
            "{kind:?} is samey: average {average:.3}"
        );
        assert!(
            gap > CLOSEST_FLOOR,
            "{kind:?} seeds {a} and {b} are nearly one picture: {gap:.3}"
        );
    }
}

/// A world has a kind of station once, so what counts most is that no two
/// kinds look alike, and then that the next world's is not this world's.
#[test]
fn no_two_stations_look_alike() {
    const TWO_KINDS: f32 = 0.3;
    /// The floor of every other kind.
    const ONE_KIND: f32 = 0.17;

    let drawn: Vec<_> = stations()
        .flat_map(|kind| (0..12).map(move |seed| (kind, seed)))
        .map(|(kind, seed)| (kind, seed, look(&draw(kind, seed))))
        .collect();
    for (i, (kind, seed, a)) in drawn.iter().enumerate() {
        for (other, theirs, b) in &drawn[..i] {
            let gap = apart(a, b);
            let floor = match kind == other {
                true => ONE_KIND,
                false => TWO_KINDS,
            };
            assert!(
                gap > floor,
                "{kind:?} {seed} and {other:?} {theirs} are nearly one picture: {gap:.3}"
            );
        }
    }
}

#[test]
fn the_same_find_is_the_same_picture() {
    for kind in every_kind() {
        for seed in [0, 7, u64::MAX] {
            assert_eq!(draw(kind, seed), draw(kind, seed), "{kind:?} {seed}");
        }
    }
}

#[test]
fn every_character_is_one_cell_wide_everywhere() {
    for kind in every_kind() {
        for seed in 0..40 {
            let picture = draw(kind, seed);
            assert_eq!(picture.plain().chars().count(), (WIDTH + 1) * HEIGHT);
            for Cell { ch, .. } in picture.rows().iter().flatten() {
                assert!(allowed(*ch), "{kind:?} {seed} draws {ch:?}");
            }
        }
    }
}
