use std::collections::HashSet;

use super::content::signal::VoiceId;
use super::content::stations::{Ground, StationId};
use super::site::{Rarity, SiteKind};
use super::world::{
    Coord, Danger, Distance, FORECAST_EXACT_AT, HEIGHT, HOME, HiddenSlot, Richness,
    SUGGESTED_NAME_MAX, Site, SiteSlot, WIDTH, World, WorldSeed,
};

const SLOTS: [SiteSlot; 3] = [
    SiteSlot::Main,
    SiteSlot::Hidden(HiddenSlot::One),
    SiteSlot::Hidden(HiddenSlot::Two),
];

fn worlds() -> impl Iterator<Item = World> {
    (0..20).map(|seed| World::new(WorldSeed(seed)))
}

fn at(x: i32, y: i32) -> Coord {
    Coord::new(x, y).expect("on the map")
}

fn letter(kind: SiteKind) -> char {
    match kind {
        SiteKind::Rock => 'r',
        SiteKind::Ice => 'i',
        SiteKind::Gas => 'g',
        SiteKind::Belt => 'b',
        SiteKind::Ocean => 'O',
        SiteKind::Ringed => 'H',
        SiteKind::Storm => 'S',
        SiteKind::Twin => 'T',
        SiteKind::Garden => '%',
        SiteKind::Wreck => '&',
        SiteKind::Ruin => '#',
        SiteKind::Anomaly => '@',
        SiteKind::Station(_) => '$',
    }
}

/// A picture of the whole map, one mark a sector.
fn layer(mark: impl Fn(Coord) -> char) -> String {
    (0..i32::from(HEIGHT))
        .map(|y| (0..i32::from(WIDTH)).map(|x| mark(at(x, y))).collect())
        .collect::<Vec<String>>()
        .join("\n")
}

fn site_layer(world: &World, slot: SiteSlot) -> String {
    layer(|at| match world.sector(at).site(slot) {
        Some(site) => letter(site.kind),
        None => '.',
    })
}

/// The whole world as text: its sites, its danger, its richness, its heat
/// map in tens, and one number over what the pictures round off (the exact
/// signals, the seeds the pictures and names are drawn from).
fn dump(world: &World) -> String {
    let danger = layer(|at| match world.sector(at).danger {
        Danger::Quiet => '.',
        Danger::Rough => '~',
        Danger::Storm => '!',
    });
    let richness = layer(|at| match world.sector(at).richness {
        Richness::Barren => '.',
        Richness::Thin => '1',
        Richness::Fair => '2',
        Richness::Rich => '3',
    });
    let heat = layer(|at| match world.sector(at).site(SiteSlot::Main) {
        Some(site) if site.signal.is_source() => '*',
        Some(site) => char::from(b'0' + site.signal.get() / 10),
        None => '.',
    });
    let mut digest: u64 = 0xcbf2_9ce4_8422_2325;
    for site in Coord::all().flat_map(|at| SLOTS.map(|slot| world.sector(at).site(slot))) {
        let (seed, signal) = match site {
            Some(site) => (site.seed, site.signal.get()),
            None => (0, 0),
        };
        for part in [seed, u64::from(signal)] {
            digest = (digest ^ part).wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!(
        "main\n{}\nhidden one\n{}\nhidden two\n{}\ndanger\n{danger}\nrichness\n{richness}\n\
         heat\n{heat}\ndigest {digest:016x}\n",
        site_layer(world, SiteSlot::Main),
        site_layer(world, SiteSlot::Hidden(HiddenSlot::One)),
        site_layer(world, SiteSlot::Hidden(HiddenSlot::Two)),
    )
}

/// One world, whole. A change here moves the map under every find already
/// made on it: read the diff, and name why, before accepting it.
#[test]
fn one_world_holds_still() {
    let world = World::new(WorldSeed(7));
    let dump = dump(&world);
    assert!(dump == PINNED_WORLD, "the world of seed 7 moved:\n{dump}");
    assert_ne!(world, World::new(WorldSeed(8)));
}

#[test]
fn a_position_is_on_the_map_and_touches_its_neighbours() {
    let edge = (i32::from(WIDTH), i32::from(HEIGHT));
    for (x, y) in [(-1, 0), (0, -1), (edge.0, 0), (0, edge.1), (256, 0)] {
        assert_eq!(Coord::new(x, y), None, "{x},{y}");
    }
    assert_eq!(
        Coord::all().count(),
        usize::from(WIDTH) * usize::from(HEIGHT)
    );
    assert_eq!(HOME.neighbours().count(), 8);
    assert_eq!(at(0, 0).neighbours().count(), 3);
    assert!(
        HOME.neighbours()
            .all(|near| near.distance(HOME) == Distance(1))
    );
    assert_eq!(at(0, 0).distance(at(3, 4)), Distance(5));
}

/// What there is to find: the rarity table, rarer places farther out and
/// under the scanner, and nearly every sector with something in it.
#[test]
fn sites_are_as_rare_as_promised() {
    let mut main: Vec<(bool, Rarity)> = Vec::new();
    let mut hidden: Vec<Rarity> = Vec::new();
    let mut empty = 0;
    for world in worlds() {
        for at in Coord::all().filter(|at| *at != HOME) {
            let sector = world.sector(at);
            let sites = SLOTS.map(|slot| sector.site(slot).map(|site| site.kind.rarity()));
            match sites[0] {
                // Put where it is, and no luck of anybody's.
                Some(_) if world.station(at).is_some() => {}
                Some(rarity) => main.push((at.is_deep(), rarity)),
                None => {
                    empty += 1;
                    assert_eq!(sites, [None; 3], "a hidden site with no main one");
                    assert!(
                        at.distance(HOME) > Distance(3),
                        "a first trip finds nothing"
                    );
                }
            }
            hidden.extend(sites[1..].iter().flatten());
        }
    }
    let share = |all: &[Rarity], rarity: Rarity| {
        100.0 * all.iter().filter(|one| **one == rarity).count() as f64 / all.len() as f64
    };
    let all: Vec<Rarity> = main.iter().map(|(_, rarity)| *rarity).collect();
    for (rarity, band) in [
        (Rarity::Common, 67.0..73.0),
        (Rarity::Uncommon, 20.0..24.0),
        (Rarity::Rare, 6.0..8.0),
        (Rarity::Singular, 0.6..1.4),
    ] {
        let share = share(&all, rarity);
        assert!(
            band.contains(&share),
            "{share:.1}% {rarity:?}, not {band:?}"
        );
    }
    let side = |deep: bool| -> Vec<Rarity> {
        main.iter()
            .filter(|(is_deep, _)| *is_deep == deep)
            .map(|(_, rarity)| *rarity)
            .collect()
    };
    let common = [side(false), side(true), hidden].map(|sites| share(&sites, Rarity::Common));
    assert!(
        common[0] > common[1] && common[1] > common[2],
        "common near, deep, hidden: {common:.1?}"
    );
    let empty = 100 * empty / (empty + main.len());
    assert!(empty <= 15, "{empty}% of sectors are empty");
}

/// Seven, spread from the shallows to the source, each the main site of its
/// sector.
#[test]
fn every_world_hides_seven_stations() {
    let mut kinds: HashSet<StationId> = HashSet::new();
    for seed in 0..300 {
        let world = World::new(WorldSeed(seed));
        let source = Coord::all().find(|at| world.is_source(*at));
        let source = source.expect("a world has a source");
        let mut stood = [0; 4];
        for (i, station) in world.stations().iter().enumerate() {
            let (kind, at) = (station.kind, station.at);
            let (out, from_source) = (at.distance(HOME), at.distance(source));
            let ground = if (Distance(2)..=Distance(4)).contains(&from_source) {
                stood[3] += 1;
                Ground::NearSource
            } else if at.is_deep() {
                stood[2] += 1;
                assert!(out < source.distance(HOME), "seed {seed}: too far out");
                Ground::Deep
            } else if out > Distance(4) {
                stood[1] += 1;
                Ground::BeforeWall
            } else {
                stood[0] += 1;
                assert!(out > Distance(2), "seed {seed}: on the doorstep");
                Ground::Shallows
            };
            assert!(
                kind.spec().stands.contains(&ground),
                "{kind:?} in {ground:?}"
            );
            let site = world.sector(at).site(SiteSlot::Main).expect("its site");
            assert_eq!(site.kind, SiteKind::Station(kind));
            for other in &world.stations()[i + 1..] {
                assert_ne!(kind, other.kind, "seed {seed}");
                assert!(at.distance(other.at) >= Distance(6), "seed {seed}");
            }
            kinds.insert(kind);
        }
        assert_eq!(stood, [1, 2, 3, 1], "seed {seed}");
        assert_eq!(world, World::new(WorldSeed(seed)));
    }
    assert_eq!(kinds.len(), StationId::ALL.len(), "some are never met");
}

/// Three voices of the Old Signal have their answer somewhere and one has
/// none, each of the four as often as the others. One of the three is to be
/// had without crossing the wall.
#[test]
fn every_world_answers_three_voices_and_leaves_one_out() {
    let mut left_out = [0; 4];
    for seed in 0..300 {
        let world = World::new(WorldSeed(seed));
        let answers: Vec<(VoiceId, Coord)> = world
            .stations()
            .iter()
            .filter_map(|station| Some((station.kind.spec().answers?, station.at)))
            .collect();
        assert_eq!(answers.len(), 3, "seed {seed}: {answers:?}");
        let without: Vec<usize> = (0..4)
            .filter(|i| answers.iter().all(|(voice, _)| *voice != VoiceId::ALL[*i]))
            .collect();
        let [without] = without[..] else {
            panic!("seed {seed}: two answer one voice: {answers:?}");
        };
        left_out[without] += 1;
        assert!(
            answers.iter().any(|(_, at)| !at.is_deep()),
            "seed {seed}: all past the wall"
        );
    }
    assert!(
        left_out.iter().all(|worlds| (50..=100).contains(worlds)),
        "of 300 worlds: {left_out:?}"
    );
}

/// The heat map leads to one place: a single site reads 100, it is an
/// anomaly in the deep, and the farther from it the quieter.
#[test]
fn the_signal_leads_to_the_source() {
    for world in worlds() {
        let sites: Vec<(Coord, Site)> = Coord::all()
            .flat_map(|at| SLOTS.map(|slot| world.sector(at).site(slot).map(|site| (at, site))))
            .flatten()
            .collect();
        let sources: Vec<&(Coord, Site)> = sites
            .iter()
            .filter(|(_, site)| site.signal.is_source())
            .collect();
        let [(source, site)] = sources[..] else {
            panic!("{} sources", sources.len());
        };
        assert!(source.is_deep(), "{source:?} is this side of the wall");
        assert_eq!(site.kind, SiteKind::Anomaly);
        // Rings six sectors wide around the source, each quieter than the
        // one inside it.
        let rings: Vec<f64> = (0..5)
            .map(|ring| {
                let signals: Vec<f64> = sites
                    .iter()
                    .filter(|(at, _)| at.distance(*source).0 / 6 == ring)
                    .map(|(_, site)| f64::from(site.signal.get()))
                    .collect();
                signals.iter().sum::<f64>() / signals.len() as f64
            })
            .collect();
        assert!(
            rings.windows(2).all(|pair| pair[0] > pair[1]),
            "the signal does not fall off: {rings:.0?}"
        );
    }
}

/// Where a reader who knows how the signal falls off, and that it is noisier
/// farther out, puts the source: the deep sector the readings fit best.
fn guess(readings: &[(Coord, f64)]) -> Coord {
    let misfit = |source: Coord| -> f64 {
        readings
            .iter()
            .map(|(at, signal)| {
                let away = f64::from(at.distance(source).0);
                let spread = 1.0 + 0.4 * away;
                let off = signal - (100.0 - 2.0 * away).max(0.0);
                (off / spread).powi(2) + 2.0 * spread.ln()
            })
            .sum()
    };
    Coord::all()
        .filter(|at| at.is_deep())
        .map(|at| (misfit(at), at))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .expect("a map has a deep")
        .1
}

/// The near map says which way the source is and not where: a guess from
/// every reading this side of the wall is far off, and so is one from only
/// the loudest of them. With the deep read too, the loudest readings are
/// standing around it. (The source's own reading would give it away, so
/// nobody here gets that one.)
#[test]
fn the_source_is_only_found_by_going_deep() {
    const LOUDEST: usize = 30;
    let degrees = |at: Coord| {
        let (x, y) = (f64::from(at.x()), f64::from(at.y()));
        (y - f64::from(HOME.y()))
            .atan2(x - f64::from(HOME.x()))
            .to_degrees()
    };
    // How far off each guess was, a row a world: from every near reading,
    // from the loudest near ones, from the loudest of all, and the angle at
    // home the first was off by.
    let mut off: [Vec<f64>; 4] = Default::default();
    for world in (0..30).map(|seed| World::new(WorldSeed(seed))) {
        let sites: Vec<(Coord, Site)> = Coord::all()
            .flat_map(|at| SLOTS.map(|slot| world.sector(at).site(slot).map(|site| (at, site))))
            .flatten()
            .collect();
        let source = sites
            .iter()
            .find(|(_, site)| site.signal.is_source())
            .expect("a world has a source")
            .0;
        let mut all: Vec<(Coord, f64)> = sites
            .iter()
            .filter(|(at, _)| *at != source)
            .map(|(at, site)| (*at, f64::from(site.signal.get())))
            .collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1));
        let near: Vec<(Coord, f64)> = all
            .iter()
            .copied()
            .filter(|(at, _)| !at.is_deep())
            .collect();

        let from_near = guess(&near);
        let guesses = [from_near, guess(&near[..LOUDEST]), guess(&all[..LOUDEST])];
        for (off, guess) in off.iter_mut().zip(guesses) {
            off.push(f64::from(guess.distance(source).0));
        }
        let turn = (degrees(from_near) - degrees(source)).abs();
        off[3].push(turn.min(360.0 - turn));
    }
    let [near, near_loudest, deep, angle] = off.map(|mut off| {
        off.sort_by(f64::total_cmp);
        off[off.len() / 2]
    });
    assert!(
        near >= 7.0 && near_loudest >= 6.0,
        "the near map gives the source away: off by {near} sectors from every reading, \
         {near_loudest} from the loudest"
    );
    assert!(
        angle <= 30.0,
        "the near map points {angle:.0} degrees wrong"
    );
    assert!(
        deep <= 1.0,
        "with the deep read it is still {deep} sectors off"
    );
}

/// Each lit neighbour makes the forecast better, it is never two steps out,
/// and from [`FORECAST_EXACT_AT`] it is the truth.
#[test]
fn a_forecast_gets_better_with_lit_neighbours() {
    let mut right = [0u32; FORECAST_EXACT_AT as usize + 1];
    let mut asked = 0;
    for world in worlds() {
        for at in Coord::all() {
            let truth = world.sector(at).danger;
            asked += 1;
            for lit in 0..=8 {
                let shown = world.forecast(at, lit);
                assert!(
                    !matches!(
                        (shown, truth),
                        (Danger::Quiet, Danger::Storm) | (Danger::Storm, Danger::Quiet)
                    ),
                    "{truth:?} shown as {shown:?}"
                );
                match right.get_mut(usize::from(lit)) {
                    Some(right) => *right += u32::from(shown == truth),
                    None => assert_eq!(shown, truth, "{at:?} with {lit} lit"),
                }
            }
        }
    }
    let shares = right.map(|right| 100 * right / asked);
    assert!(
        shares.is_sorted_by(|worse, better| worse + 5 < *better),
        "right with 0, 1, 2.. lit: {shares:?}%"
    );
    assert_eq!(right[usize::from(FORECAST_EXACT_AT)], asked);
}

#[test]
fn suggested_names_are_short_and_varied() {
    let world = World::new(WorldSeed(7));
    let names: Vec<String> = Coord::all()
        .filter_map(|at| world.sector(at).site(SiteSlot::Main))
        .map(|site| site.suggested_name())
        .collect();
    for name in &names {
        assert!(name.len() <= SUGGESTED_NAME_MAX, "{name:?} is too long");
        assert!(
            name.starts_with(|first: char| first.is_ascii_uppercase())
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == ' '),
            "{name:?}"
        );
    }
    let distinct: HashSet<&String> = names.iter().collect();
    assert!(
        distinct.len() * 100 >= names.len() * 95,
        "{} names over {} sites",
        distinct.len(),
        names.len()
    );
    let with = |shape: fn(&str) -> bool| names.iter().filter(|name| shape(name)).count();
    for (shape, count) in [
        ("one word", with(|name| !name.contains(' '))),
        (
            "two words",
            with(|name| name.contains(' ') && !name.ends_with(|c: char| c.is_ascii_digit())),
        ),
        (
            "a word and a number",
            with(|name| name.ends_with(|c: char| c.is_ascii_digit())),
        ),
    ] {
        assert!(
            count * 4 > names.len(),
            "{count} of {} are {shape}",
            names.len()
        );
    }
}

/// The world of seed 7.
const PINNED_WORLD: &str = "\
main
riiSiggirrObb.rribTbOrbgb.i.O..g.gOHrb#SrH..biSg...bb.SiOggSrrTb
rH%brOirTHigiggrr.brOb%iiri#.rr#ibgi#.rbb&Tr.#TrgHTr@gbHHbig&.Tb
bbb.Hbr.H#ig..giTir#rbiT#bbb.gbirbrggrgr.T..Tb.b#.%g&TbTTrSigibr
gri.gb.gSbri#brrHbr.T.gHg.ibbi.rrgbrriggi.rggiSibSiig@gbOb.bTTii
&grbrgT.bb@Hg.$brggiirSibbbSii..%irSgirTTrb..rbbr@gOb#.Si&&&#gHr
r&#iTgiiiHSbr.brrrgbr%bb$.ibr#OOSH.r.irgggbSiib.birigi.bSbSbi%@&
iHHH.bigbi.gbi.#i#b%b.HOgrSi%irbrHbbr..bgriSHgg#Tggri@iiibr#OS@.
HggS.giTr%bgbb.#&g#biOgigHTg.bb%OS..rbiOrgbSig$.iTbObTrTirgS#S.b
bHir%bbS%i.rTrbrribTHggSgrHb#r#rriOH.grTiiirOgH.STgHOr@%r.grgSO.
ig.@Sb%T&Sb&ibbiTrgH.SggSbbrggb%igiirribSri.i.gSHgi.HgbS.HS%b.#.
&gb@%.igSTbg.rHgTb.OTrbHirigrigTggg.i.grOiiObT.b@rb.i&$g.rbg%Sbi
SbirTbgH#ii.rH&i#griT.gbbibOrH@%gbOirbbbgg.rggrr.Tbbrbg%b@b.bbg%
bib&r.TigHbi%riTrgiggOb.rHbibbiHiggrgiOiSTbrgrriibO#T#grrrSgrrgr
.r.b.HibrHrrT%rii#rgSbgiHbiOiTggbgb.b.r.%SgSgTr#S#SbOg#igHgir&i.
gigHr.rg..iOO.TigSrHgiirirH.iribO%#bSbb.bigigbb.i%Tib.%SriOribST
gir.&ggbigrSii.TgrgirOgb%igb.ibgibb$bbObigirbirrOg@.i%bi.bbrib#r
rrggHbiT.gOgi&Sbbrrbg.rbi%..rbgi.&gbiOrgbirr#rH#bS.bgOiibggrrgiT
ibSr.gOi.SrggiObgOig%biig.#rgrgigTri#ibrii.g.T.grrg@iOrr.bbbii.O
TH.i%Si%HSrbgbbOb&b.rriigggirgrOggib.bHOrrO.rbgSrH#bbigbr%...Oib
iriggigrHgO.ibOS&i%HbbgHTrO&r%bbiri.g.rr.rbbiirg.bi.SHgigrg&igrO
brr.HTTigr#HObTi.rgiOig%bgig&Trbgii&OSiOgibgbirbbHHrbHigbrggggOi
.br&iSH&OOggi.$b@rgbiTS.Tirgi.ggbHHgg.bgbbir%%brriTb#irTrO.gTbrT
big%g..Tbirgrrib..iSbiiTgTrgribbiOSbSgrrbTgbirrHii#bTi&.bbi.gHOO
..SrgH.iO.i.ggHbr..ir.r..bigbgbSggHiggrbTbHrbigiigObirTbgrg%ggbO
bHOgigggTgSi.Hgggriigig#O$TbrrgSb.ggriOi#g&..Trr@ii&Hg..biHO.rg@
@.gSg&ggSrrrgbbbibibigSrbbrrOiSHT.gi.brrgirgg.SObgH.@grbg%..b.iH
.ri.ii&O%Tbr@giHrgiirgrSggir.gHirigiggrgbbrSr.gr&.Hb#igb%brT.SiT
#TiHiSii.rSibb@i#giiHrr&gbSSbSTib.rggTOTiHgOgiib%iOgbTbibSig.@iT
iSgOObHObO@rg.TbbrggrrSrbbbHgbHrrr.Hbib#HHgOii.rirTrTiib.rbrrbS&
r&@S.ggbg@ribggbggbggr%rbbSTbiggirgrgrrT&r#igrbb..gbigrHbbb..&#r
TOHbbTObrTbOgTbggbHHggir.gTgbbriTggiHbibiTSgbii.gbii.ibTTrT.rgSr
%.iS..r%TbrSSbHi@.rbTg.ibbibirT#gggHgTigbOgrgrgb@ri.rgrgbgr&bS.H
hidden one
bg..r....%&...r...%b&..Sr.&....T.Hi.r.bTg....g.....bO..T.r%HbOTH
SSr.g....S......b.bTr.bg.Sbg.g....#g.........b.r.r%#..r&...#g...
g#.......g.O..S.Tig#T.....r...iTS..i.r.........OT.........bbO..T
H.H.Tg...g..r....@i....i.......i.....S.S..bbrb...g#T.#.......r.i
b#.T.g.....S..O.b.....S.........g.bgHTO..gT.....r.bgr..i.S...r..
.#b..rgi.T......rr.TSTb.i.brg...gg...g..i...ig....Tr.i.riTg...b.
.i%..H..b..b....i..i...rT.Hr......TT.........i.g...g.......T..S.
Tri.....i.Srr&...OO...bb..b..TTg&.........br.iT.g.%........#gg..
H...Tg...H.....r.g.S...i.T.rO...g........g..O...riOi.O.H..T.S.O.
...i...i...r..g..........O.i........g.H@b.i.....rg....i..rg&i.b.
@.b...&i.b@...b.H..birS.b..r.&...S.....bb......&.g...Hig.i%b&..O
....S.Or......bO.igr....r.H.......r.i.g.i.....T..b....r...r..iib
.O#T...HH...i..gHbr.g......i.grgTg.HOH.............HS..#.bb.igO.
......T..Orb.T.Tii.O..bT...S....b........O.g..&SH......gT..O....
...&.......bO..#r..H.....g..&..r....r......bi.S.T..g..T.......b.
bTH...S..i...i...g.i..%#b.....i......@.igb.ig..&bg..........H@..
...HO...............g............g.......SbbSb...i.T...HOOr.@.T.
.........b.S..H.S.rbgT..&.i.brSTrbi.rg...b.i...bgb..grH....gS..g
iO.#.&S...gb...ii........bb...ig.br...r#@...T..i.Ti.g.H.........
.ST.gO.%.&H..ibi..O&.bbr.b.g.b.&gg........b.r.br..H..g..i.b#...T
......HOi...S.Hi..g....#..b..O.b..T#...gi.#r..i..b.g..bO....ggb.
..O..TrHSr.b..S....O..b.O.O#..&..ig.g..bH.%...g.@ST.Hb...&..ib.S
.H..S..b.rg....g..O%.i.g.....Hg...gg......b#%.Ti..S%.i...b..#...
..TO&........Hi.S.....r..g..riS...#H....T..%...brHSgi.HO.#iTS.b%
g.H.iS..r..r..O.ii..r....T........rTO...r.H..g...b...r....b..#i.
......b....OHOO.gr.g...bbTr.g.bi........r.r.i.brS.T.H.TS.b..b.H#
.b....irHO.ib..b&rr.T...g.r..S.gi%..b....r@....ig.brO.gbbrO..i&.
rr.gHr.T.......ig.g%bii.%ii.bgO.b..r.%Hg.bS.%ggiO...&.ibT%.S.S#.
.i..r%brSHg....&ig.O.Hg.i.i%Hr.....Sg...i.O....g#THi...T..b...iO
.rO...r..b..b...gi..SOS.r.b.i.bS..r..@O........g...@...r.rT..r.i
girT.......H.....S...b....S.rg.i..&O.H.TS.b.O...........S...i...
...S.....T.r...Ti..#.H...bi..S...b.H.g...#gS....O.....iH...S#O..
hidden two
....g...............i.............b....i............H........i..
..................i............................T.H.i...i........
i.................b.......g...Ob.....S.....................S....
..O......%...........................%.%....rg...............r..
...g..................g.........%.....H............b.....S......
..T.............&..........g.....H...................H....i.....
..&.....S.......................................................
........i..@..............H................r.r..................
.....b.....................O......................i..%..........
....................................b.b.......................%.
...................b.............b......i......i.g.....S..@.....
..............................................................Hb
...H........T...&..............O...gb..............b...r........
...........i.......i..S.........................................
............g......T........T...............g.................O.
.........b.......i.....O.............O......g..i................
....................g......................gO...............H.S.
..................r.........T.i.r.i......i.b...i...........g....
............................................#.......r...........
....S........#.....i.g.....g...#............b...........T.......
...............g..T..........b....HH...gr...................O.@.
.......i.i.................i....................g&T.H.......O...
.i..&..r..i........................b......g....i............#...
..g.%........H...........T....b...T.............Tr........H#S.O.
..S.....T..g..r..i..O.............T.i...........................
...........b.r............................g.........i..r.......S
.......H.r..........r...H.b.....gr............................T.
.........................gS..i..g..b..T.......S.i......b&H...OO.
......g.........i.........................H....%.......i..r...b.
............H.........................S..................bi..H..
.................r........H..O....i....i....r...............i...
...H.....T......r........@#..O...........T..................r...
danger
.~.~~~..~!~...~.!.~!~~!..!..!~..~~.!.........!~~..~~~!!~!..~.~.!
.~!~~.!!~!.~!~!..~!.....~~~.....~.~.~.~.!!~...!~~!..~~...~..~~~!
.~!...!...~!~.~.!..~.~.!...~......~..!~.~...!.~.!!.~.~!!.~!.!~.!
~~..~!.!~~!~~~.~.~!.~.~.!!~!!~!.~...!.~~..~~~.!...!...!!...~~!~.
~.....~..!.~!!.~!.!!~.!~.!~..~~.....~~.~!...~.~~~.~.~..~~.......
~~!~!~~..!~~!!.!..!~~~~.~~~..!.!........!!...~..~.~.~~..~!~..~!!
.!.!.~!!..~.!~~~~.~~...~~...~~!....~.~.~.~.!.~.!~~....!~~~.!~...
.~!!.!!~.~.....~~!~..~...!~~~...~...!...~!~~.~~...~~....!.~..~!.
....~...~.!~~..~.~~...~~~~~..~~.........~.~..~..~~~~..!~~...~...
.!...~!~!.!.~~!~~!..~.!...~~~~.~.~~....~~!....!..~.~~!.~..!~..~!
..~!.!!!~~!..~..~!.!~.~!.~!~.~..~~......~..~...~~..!.!~~.~~~~~!.
!~!...~~~~.!!..~.~~..!.~......~..~~!!...~~..~~.~.~!~...~~.~.~.~~
~.~.~~..!!~~~~!~~....~.~......~..!...~.~.~..~~....~~~.!.~.~.!~!.
!~!~~!..~.!..~...~!....~~.~.!~~.!~..!....!....~!..!~~~.~.!~.~~~!
~.~.~..~~~.~!~..!~~~..........!...~.!~...~..~.~~~..~!.!..~~!..!!
!~~~~..~..~...~.~.....~......~.~......!..~.~~!!!..~.!.!.~...~~~.
..!~.~~.!.....!!.~.~!~~.~...........~.....~~....!..~~!.~!!..!.~~
!~..~..~.~~.~.~.!.!.~........~...~.......~~.~....~!....!.~!....~
.!~~..~~!!~.!!.~!~.~~.~~.............~..~.~..!.~.~~~!~...!...!.~
~~~....~..~!!!..~.....~..~~.......~.~!..~.~~.!.~!~!.~..~~...~.~~
~~.!!.~.~~~...~.........~~!.~......~...!...~.~....!.~!~.!!.~..~.
..~~~..!..!.~.~.~!.~~....~.~........~~..~......!!~!~!~~...~...!.
.~~!!!.~!!!~.~.!..~~~.......~~.~.~.~.......~.~.~~~~!~~.!~~~!~~.~
!~~..~..~~!..~~!.~...~.!......!.....!...!!...!..~~..~~!~~~.!....
~..!~!..~.~~~~..~.~!!~~!..~~~.~.....~~...~.~.!~..!~~!......~~.~~
!!.....!~~!~~~.~..!.~..~!~.~.!......~~...~.~.~~~!~~~..~...~.~~..
!~.~.~~!!.!.~...~...~~~..~...~~..~!~~!~~~...~~!!~.!~.....~.~!!~!
!....!.~!!......~.!~..!.~!~.......~..!!....!~..~~~~..~~~!..~....
~~.~~!!~~~!!!..~~~~.~..~~~.!.~.!~..~.!~.~~.!.!.~!~!.~~!~~....~.~
~!....!!~~~~!~...~.!....~~!~.!!!~~..~~..~.~!..!.!.!~~~~!~.~...~!
~~!.......~~.~~~~!.!.~.!.~.~~.!!..~~.~.!~.~~!~~..~.~.~~~!!.!!~~.
.!~.~...~.~~....~!~~~.~~.~.!~~!!!~..~!..~~~~!..~.!.~~!~.~.!..~.~
richness
2.11233121223.23211132.2213231113112212.22211221223311132122.333
21211131311111..222111322.21.32222222221221123.1332.122223123.33
2212111121.21112.113.12.1112111211213112.222122323333133.1212113
222222122.1.1221213111232121333212.1221.21111.321.1.322113221132
212222122223222222.12.213221122222121.122.2111121112.2111.22222.
212..231133122223.1222112122.212321122.1111122221212.23113.22.23
321211.23..12322331222..12122.2123332.321111212.1123133.32131213
33322222123311221312.21.31221121213212.21231223211212.12.3211131
21321.31232111123223122321222231231111211211331...121231.2212112
121231..11112221.111131.111231223211211322.313212221..2.21111112
.3232.22111132222.3.13.13.1221222121.3231122213321132..121122221
3121112.1.231122231221.312.111212.22112111.2231112.221222322.121
32112121..311121121111.211123.132.2331221111.322212222.232222321
23112111111113323.223.1213231213323221.3221321.22322122.1.22313.
1122.1111.11111113322212312221.211322.31121111132123222221213232
22.3.22313.1323.21123312.12221.3323222312.1223211112311113222212
2121222223.111322221111312123232.3111133112232.121.1311111322231
12322232221332222221..32.11212113333231321222222222.22.1221.1322
31.222222222.13221.2222.122...33321221.22312332211132111121..232
31.222.2112112222131333.111..2112121.323332223221313311131213211
2112211112113322212.23322131212211212221.21131123121121311123112
31312132233121212.131322.21.11..21.132313.12331222.1212231212231
112123321.212221.2311133.212123311222221331121112212122212312232
21122.111333133122.3232322113.211111..3.2231313311.1.313.13.1122
2113..11131.12132233222.2123222.32231..1121211132.23231112222211
231122.22121223213.113312113.1111..12311321.312131132.2211111232
31233212111222.11132.3.113.2.3222..122321.1213321112313.32.23112
311222121.21221221.121123213121.212..2322322222132.212321.13111.
313111.211132212321223.3221223112221.1121.2112132111321113111231
22211313.2.1233122.212221.1313121131..3233213213.122213221321332
2..3..22212222.23..232113121.221222321212233221232.2322311133111
.122222..221..2122..12333212112.21112112221113222112333333.22321
heat
4141103511030.33002010122.0.1..1.232335556..6656...67.7777776665
55032535022410220.0121210001.33122443.444455.6667777877777777.55
404.455.4220..11002230221012.33223423344.5..66.67.78888787777776
122.04.213433311102.2.000.2013.4323345555.5566777787888887.77766
2610353.31114.3022021033213033..42335354555..777887888.888787766
2535242350403.31110102023.22331244.5.5556666767.778889.988887767
5553.20304.414.330020.220021123243553..556666778888899999888877.
1423.310212312.4213121120243.33324..55456656678.88899999998888.6
3142201403.3120043131401031243343434.5555667777.788899*99.88777.
50.53225141400002034.0223232233333344666667.7.88888.9999.8888.7.
23544.423442.02020.2321113322224554.4.56667778.7888.9999.9888777
52255314543.141014041.31323323443335556566.67777.8898899888.8776
23313.52613242114422214.2122344534556556667667778888888898888767
.5.1.651261351133153223443333444446.6.5.66677777888888888887877.
20342.13..343.2552334343223.35535556555.5777667.88888.8888877776
310.3614354121.4435522312543.3345346455556777776778.7778.7877766
55355131.633443542233.4323..3555.65556655677777678.8877877777767
6362.125.3113444254342223.3454355455555776.7.6.767787777.77767.7
56.3326452345255224.4545456365534465.656776.67677867877787...666
62215552555.23214232325533424566456.5.76.7676667.77.777677776656
423.161652553425.41355526543534444567555666766666676767776776556
.451723355643.226453245.44465.6665665.57557776777776766767.66766
76523..635655465..2536654434446747456677766557767667777.765.7556
..6356.16.3.26632..63.4..647345666457756657577677777576767566655
225376364262.52454445633634675666.567555566..756657655..5656.565
1.7635232456642245566645466545575.74.65767755.66676.657665..5.55
.17.223115624455645365243566.4576547555556556.655.7557655656.446
21156533.534443736547775537747445.76665567565766655755555664.554
3515416344263.66737555674555455666.64765777656.655555565.6554554
3732.6653745522344755665556745465557755577767477..666465565..463
050322165363634345467767.6567746565666556566545.6565.565653.5554
3.32..65376222575.3754.5757467566675556745757555554.6663644533.3
digest 796d4a52368d30d0
";
