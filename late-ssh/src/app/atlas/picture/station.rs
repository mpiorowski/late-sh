//! The picture of a station: one drawing for each kind, after the few words
//! its table has for it (`StationSpec::looks`), and all of them with a light
//! on. The seed moves it about, turns the sun and picks the sky and the
//! stone, as for any find.

use super::{
    Canvas, DOTS_X, DOTS_Y, Floor, Noise, Rng, Screen, Stone, TAU, Tint, WHITE, blend, hsl,
    lay_floor, nebula, scale, stars,
};
use crate::app::atlas::content::stations::StationId;

/// The colour of a lamp somebody lit.
const LAMP: Tint = [1.0, 0.8, 0.42];

/// Where it stands and what it is seen by.
struct Plot {
    /// Where the ground starts, in dots from the top.
    level: f32,
    /// The middle of what stands on it.
    x: f32,
    /// 1 when the light comes from the right, -1 from the left.
    side: f32,
    grain: Noise,
}

impl Plot {
    fn stone(&self, lit: Tint, dark: Tint) -> Stone {
        Stone {
            lit,
            dark,
            side: self.side,
            wear: self.grain,
        }
    }
}

pub(super) fn draw(rng: &mut Rng, kind: StationId) -> Canvas {
    let mut c = Canvas::new(rng.pick(&[Screen::Even, Screen::Grain, Screen::Even]));
    let count = rng.whole(8, 34);
    stars(&mut c, rng, count);
    if rng.chance(0.4) {
        let hue = rng.range(0.0, 360.0);
        nebula(
            &mut c,
            rng,
            hsl(hue, 0.5, 0.34),
            hsl(hue + 50.0, 0.5, 0.34),
            0.3,
        );
    }
    let plot = Plot {
        level: rng.range(36.0, 40.0),
        x: rng.range(26.0, 38.0),
        side: rng.sign(),
        grain: rng.noise(),
    };
    match kind {
        StationId::SaltHouse => salt_house(&mut c, rng, &plot),
        StationId::PawnShop => pawn_shop(&mut c, rng, &plot),
        StationId::CoilWinder => coil_winder(&mut c, rng, &plot),
        StationId::WheelHouse => wheel_house(&mut c, rng, &plot),
        StationId::ClockMender => clock_mender(&mut c, rng, &plot),
        StationId::CountingHouse => counting_house(&mut c, rng, &plot),
        StationId::LockSmith => lock_smith(&mut c, rng, &plot),
        StationId::DoorYard => door_yard(&mut c, rng, &plot),
        StationId::LeadWard => lead_ward(&mut c, rng, &plot),
        StationId::LetterOffice => letter_office(&mut c, rng, &plot),
        StationId::BoneYard => bone_yard(&mut c, rng, &plot),
        StationId::BoilerRoom => boiler_room(&mut c, rng, &plot),
    }
    c
}

// Shapes

/// Whatever `inside` covers, in one tint, by the light it gives each point.
fn fill(c: &mut Canvas, tint: Tint, inside: impl Fn(f32, f32) -> Option<f32>) {
    c.each(|c, x, y, fx, fy| {
        if let Some(light) = inside(fx, fy) {
            c.shade(x, y, tint, light);
        }
    });
}

fn rect(c: &mut Canvas, x: (f32, f32), y: (f32, f32), tint: Tint, light: f32) {
    fill(c, tint, |px, py| {
        ((x.0..x.1).contains(&px) && (y.0..y.1).contains(&py)).then_some(light)
    });
}

/// A straight stroke, `wide` dots across.
fn stroke(c: &mut Canvas, from: (f32, f32), to: (f32, f32), wide: f32, tint: Tint, light: f32) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let whole = (dx * dx + dy * dy).max(0.01);
    fill(c, tint, |px, py| {
        let along = (((px - from.0) * dx + (py - from.1) * dy) / whole).clamp(0.0, 1.0);
        let (ox, oy) = (px - from.0 - along * dx, py - from.1 - along * dy);
        ((ox * ox + oy * oy).sqrt() <= wide / 2.0).then_some(light)
    });
}

/// A lamp and the light around it.
fn lamp(c: &mut Canvas, x: f32, y: f32, r: f32, reach: f32, tint: Tint) {
    c.each(|c, px, py, fx, fy| {
        let away = ((fx - x).powi(2) + (fy - y).powi(2)).sqrt();
        match away <= r {
            true => c.spark(px, py, tint),
            false => c.haze(px, py, tint, 0.7 * (1.0 - (away - r) / reach)),
        }
    });
}

/// A lit window or the gap of a door.
fn window(c: &mut Canvas, x: f32, y: f32, wide: i32, tall: i32) {
    for dy in 0..tall {
        for dx in 0..wide {
            c.spark(x as i32 + dx, y as i32 + dy, LAMP);
        }
    }
}

// The twelve

/// Low roofs on a white floor, with brine standing in it and salt in heaps.
fn salt_house(c: &mut Canvas, rng: &mut Rng, plot: &Plot) {
    let level = plot.level - rng.range(3.0, 16.0);
    let grain = plot.grain;
    let cracks = rng.noise();
    let pans = rng.noise();
    let pan = rng.range(11.0, 20.0);
    let dry = rng.range(0.42, 0.62);
    let brine = hsl(rng.pick(&[345.0, 185.0, 210.0, 20.0]), 0.5, 0.55);
    c.each(|c, x, y, fx, fy| {
        if fy > level {
            let near = (fy - level) / (DOTS_Y as f32 - level);
            if pans.flat(fx / pan, fy / (2.0 + 6.0 * near)) > dry {
                c.shade(x, y, brine, 0.4 - 0.25 * near);
                return;
            }
            let crack = cracks.vein([fx / 13.0, fy / (3.0 + 5.0 * near), 0.2], 0.035);
            c.shade(
                x,
                y,
                WHITE,
                0.95 - 0.95 * crack - 0.2 * grain.flat(fx / 5.0, fy),
            );
        }
    });
    for _ in 0..rng.whole(1, 3) {
        let (x, foot) = (rng.range(4.0, 60.0), level + rng.range(0.0, 4.0));
        let (high, slope) = (rng.range(6.0, 14.0), rng.range(0.9, 1.4));
        fill(c, WHITE, |px, py| {
            let down = py - (foot - high);
            let is_in = (0.0..high).contains(&down) && (px - x).abs() <= down * slope;
            is_in.then_some(match (px - x) * plot.side > 0.0 {
                true => 0.9,
                false => 0.3,
            })
        });
    }
    let hue = rng.pick(&[200.0, 24.0, 350.0, 255.0]);
    let wall = plot.stone(hsl(hue, 0.3, 0.7), hsl(hue, 0.35, 0.45));
    let roof = hsl(hue + 180.0, 0.45, 0.62);
    let count = rng.whole(2, 3);
    let pitch = 58.0 / count as f32;
    for i in 0..count {
        let x = 4.0 + (i as f32 + rng.range(0.35, 0.65)) * pitch;
        let half = rng.range(8.5, (pitch / 2.0).min(14.0));
        let foot = level + rng.range(1.0, 9.0);
        let eaves = foot - rng.range(6.0, 9.0);
        let high = rng.range(5.0, 8.0);
        wall.block(c, x - half + 2.5, x + half - 2.5, eaves, foot, 0.0);
        fill(c, roof, |px, py| {
            let up = (eaves + 1.0 - py) / high;
            let is_in = (0.0..1.0).contains(&up) && (px - x).abs() <= half * (1.0 - up * 0.55);
            is_in.then_some(match (px - x) * plot.side > 0.0 {
                true => 1.0,
                false => 0.45,
            })
        });
        window(c, x + rng.range(-4.0, 2.0), foot - 5.0, 3, 3);
    }
}

/// Three lamps over a barred window.
fn pawn_shop(c: &mut Canvas, rng: &mut Rng, plot: &Plot) {
    let hue = rng.pick(&[15.0, 350.0, 220.0, 280.0]);
    let brick = plot.stone(hsl(hue, 0.4, 0.62), hsl(hue, 0.4, 0.4));
    let half = rng.range(17.0, 23.0);
    let (left, right) = (plot.x - half, plot.x + half);
    let top = rng.range(3.0, 7.0);
    brick.carve(c, |x, y| {
        if !(left..right).contains(&x) || !(top..48.0).contains(&y) {
            return None;
        }
        let course = (y / 3.0) as i32;
        let joint = y as i32 % 3 == 0 || (x as i32 + course % 2 * 3) % 6 == 0;
        Some(match joint {
            true => 0.06,
            false => 0.5 * brick.face((x - left) / (right - left)),
        })
    });
    let sill = plot.level + 2.0;
    let head = sill - rng.range(13.0, 16.0);
    let wide = half - rng.range(5.0, 7.0);
    rect(
        c,
        (plot.x - wide - 1.5, plot.x + wide + 1.5),
        (head - 1.5, sill + 1.5),
        brick.lit,
        1.0,
    );
    rect(c, (plot.x - wide, plot.x + wide), (head, sill), LAMP, 0.42);
    let bars = rng.whole(5, 7);
    for i in 0..bars {
        let x = plot.x - wide + (i as f32 + 0.5) * 2.0 * wide / bars as f32;
        rect(c, (x - 0.8, x + 0.8), (head, sill), [0.1, 0.1, 0.14], 0.0);
    }
    let middle = (head + sill) / 2.0;
    rect(
        c,
        (plot.x - wide, plot.x + wide),
        (middle - 0.6, middle + 0.6),
        [0.1, 0.1, 0.14],
        0.0,
    );
    // Hung from one arm, the middle one lowest.
    let arm = top + 2.0;
    let apart = rng.range(6.0, 8.5);
    for (i, drop) in [(-1.0, 4.0), (0.0, 7.0), (1.0, 4.0)] {
        let x = plot.x + i * apart;
        stroke(c, (x, arm), (x, arm + drop), 1.0, brick.lit, 0.8);
        lamp(c, x, arm + drop + 1.0, 2.4, 4.0, LAMP);
    }
}

/// A tower wound in wire.
fn coil_winder(c: &mut Canvas, rng: &mut Rng, plot: &Plot) {
    floor(c, rng, plot, &[Floor::Sand, Floor::Crags, Floor::Paving]);
    let core = plot.stone([0.62, 0.64, 0.7], [0.3, 0.32, 0.4]);
    let half = rng.range(3.5, 5.0);
    let top = rng.range(8.0, 12.0);
    core.block(c, plot.x - half, plot.x + half, top, plot.level + 2.0, 0.0);
    let copper = hsl(rng.pick(&[24.0, 34.0, 12.0]), 0.85, 0.62);
    let wound = half + rng.range(5.0, 8.0);
    let pitch = rng.range(3.4, 4.6);
    let lean = rng.range(0.5, 1.4) * rng.sign();
    fill(c, copper, |x, y| {
        let u = (x - plot.x) / wound;
        if u.abs() > 1.0 || !(top + 3.0..plot.level - 1.0).contains(&y) {
            return None;
        }
        // The near half of each turn sags, as a ring seen from above does.
        let sag = (1.0 - u * u).sqrt() * 2.0;
        let turn = ((y - sag - u * lean) / pitch).rem_euclid(1.0);
        (turn < 0.45).then_some(0.35 + 0.65 * core.face(u * 0.5 + 0.5))
    });
    let spark = hsl(rng.pick(&[190.0, 275.0, 210.0]), 1.0, 0.75);
    lamp(c, plot.x, top - 2.0, 2.6, 7.0, spark);
    for _ in 0..rng.whole(2, 4) {
        let mut at = (plot.x, top - 2.0);
        let mut turn = rng.range(-2.6, -0.5);
        for _ in 0..4 {
            turn += rng.range(-0.7, 0.7);
            let to = (at.0 + turn.cos() * 4.0, at.1 + turn.sin() * 3.0);
            stroke(c, at, to, 0.9, spark, 1.0);
            at = to;
        }
    }
    let out = plot.x + rng.sign() * (wound + rng.range(5.0, 9.0));
    core.block(
        c,
        out - 4.0,
        out + 4.0,
        plot.level - 6.0,
        plot.level + 2.0,
        0.0,
    );
    window(c, out - 1.0, plot.level - 4.0, 2, 3);
}

/// One great wheel, turning.
fn wheel_house(c: &mut Canvas, rng: &mut Rng, plot: &Plot) {
    floor(c, rng, plot, &[Floor::Water, Floor::Water, Floor::Paving]);
    let hue = rng.pick(&[28.0, 200.0, 140.0, 48.0]);
    let wood = plot.stone(hsl(hue, 0.45, 0.72), hsl(hue, 0.4, 0.42));
    let r = rng.range(15.0, 18.5);
    let (x, y) = (
        plot.x - plot.side * rng.range(4.0, 9.0),
        plot.level - r + rng.range(0.0, 3.0),
    );
    let house = x + plot.side * (r + rng.range(1.0, 4.0));
    let roof = plot.level - rng.range(14.0, 20.0);
    wood.block(c, house - 6.0, house + 6.0, roof, plot.level + 1.0, 0.0);
    stroke(
        c,
        (house - 8.0, roof),
        (house + 8.0, roof),
        2.0,
        wood.lit,
        1.0,
    );
    window(c, house - 1.0, roof + 5.0, 3, 3);
    let spokes = rng.whole(6, 9) as f32;
    let turned = rng.range(0.0, TAU);
    wood.carve(c, |px, py| {
        let (dx, dy) = (px - x, py - y);
        let out = (dx * dx + dy * dy).sqrt();
        let along = ((dy.atan2(dx) - turned) / TAU * spokes).rem_euclid(1.0);
        let off = (along - 0.5).abs() * TAU / spokes * out;
        let light = wood.face(0.5 + dx / r * 0.5);
        if (r - 2.6..=r).contains(&out) || (r - 6.2..r - 5.0).contains(&out) {
            Some(0.3 + light * 0.7)
        } else if out < 3.0 {
            Some(1.0)
        } else if out < r && off < 0.9 {
            Some(0.85 * light)
        } else {
            // The paddles.
            (out < r + 2.6 && off < 1.4).then_some(light)
        }
    });
    for dx in 0..2 {
        for dy in 0..2 {
            c.spark(x as i32 + dx, y as i32 + dy, LAMP);
        }
    }
}

/// A wall of stopped clocks.
fn clock_mender(c: &mut Canvas, rng: &mut Rng, plot: &Plot) {
    let hue = rng.pick(&[25.0, 210.0, 160.0, 330.0]);
    let wall = hsl(hue, 0.4, 0.42);
    let faces = [WHITE, hsl(45.0, 0.6, 0.8), hsl(hue, 0.4, 0.8)];
    c.each(|c, x, y, fx, fy| {
        let plank = (fx + plot.grain.flat(fx / 9.0, fy / 14.0) * 1.5) as i32 % 5 == 0;
        c.shade(x, y, wall, if plank { 0.04 } else { 0.24 });
    });
    let mut hung: Vec<(f32, f32, f32)> = Vec::new();
    for _ in 0..260 {
        let r = match hung.len() {
            0 => rng.range(9.0, 11.5),
            1..4 => rng.range(5.5, 7.5),
            _ => rng.range(3.4, 5.2),
        };
        let (x, y) = (rng.range(2.0, 62.0), rng.range(3.0, 45.0));
        let is_free = hung
            .iter()
            .all(|(ox, oy, or)| ((x - ox).powi(2) + (y - oy).powi(2)).sqrt() > r + or + 1.2);
        if is_free {
            hung.push((x, y, r));
        }
    }
    for (x, y, r) in &hung {
        let (x, y, r) = (*x, *y, *r);
        let tint = rng.pick(&faces);
        fill(c, tint, |px, py| {
            let (dx, dy) = (px - x, py - y);
            let out = (dx * dx + dy * dy).sqrt();
            let hour = (dy.atan2(dx) / TAU * 12.0 + 0.5).rem_euclid(1.0);
            let is_mark =
                r > 5.0 && (r * 0.68..r - 1.4).contains(&out) && (hour - 0.5).abs() < 0.12;
            match out <= r {
                true if out > r - 1.1 => Some(1.1),
                true if out > r - 1.9 => Some(0.0),
                true if is_mark => Some(0.0),
                true => Some(0.8),
                false => None,
            }
        });
        for (long, wide) in [(0.62, 1.1), (0.42, 1.7)] {
            let (s, co) = rng.range(0.0, TAU).sin_cos();
            let to = (x + co * r * long, y + s * r * long);
            stroke(c, (x, y), to, wide, [0.1, 0.1, 0.14], 0.0);
        }
    }
    // One of them is a lamp.
    let (x, y, r) = hung[rng.whole(1, 3) as usize];
    fill(c, LAMP, |px, py| {
        let out = ((px - x).powi(2) + (py - y).powi(2)).sqrt();
        (out < r - 2.0).then_some(1.2)
    });
}

/// Long desks under one green lamp.
fn counting_house(c: &mut Canvas, rng: &mut Rng, plot: &Plot) {
    let green = hsl(rng.range(125.0, 160.0), 0.85, 0.6);
    let wood = hsl(rng.pick(&[22.0, 34.0, 8.0]), 0.5, 0.52);
    let (x, y) = (plot.x, rng.range(7.0, 11.0));
    let wide = rng.range(1.1, 1.7);
    // The room is as far as the lamp reaches.
    c.each(|c, px, py, fx, fy| {
        let down = fy - y;
        let off = (fx - x).abs() / (4.0 + down.max(0.0) * wide);
        if down > 0.0 && off < 1.0 {
            c.haze(px, py, green, 0.5 * (1.0 - off) * (1.0 - down / 60.0));
        }
    });
    let mut top = y + rng.range(10.0, 13.0);
    let mut deep = 1.6;
    while top < DOTS_Y as f32 {
        let half = 9.0 + (top - y) * 0.72;
        let thick = deep;
        fill(c, wood, |px, py| {
            let off = (px - x).abs() / half;
            if off > 1.0 || !(top..top + thick * 2.0).contains(&py) {
                return None;
            }
            let lit = 1.15 - off * 0.75;
            match py < top + thick {
                true => Some(lit),
                // The front of it, with its drawers.
                false => Some(match (px - x).rem_euclid(thick * 4.0) < 1.0 {
                    true => 0.0,
                    false => lit * 0.3,
                }),
            }
        });
        // Ledgers, and what is stacked to be counted.
        let count = rng.whole(3, 6);
        for i in 0..count {
            let at =
                x + ((i as f32 + rng.range(0.2, 0.8)) / count as f32 * 2.0 - 1.0) * half * 0.86;
            let high = thick * rng.range(0.7, 1.9);
            let tint = rng.pick(&[WHITE, LAMP, LAMP, hsl(350.0, 0.6, 0.62)]);
            let broad = thick * rng.range(0.5, 1.2);
            rect(
                c,
                (at - broad, at + broad),
                (top - high, top + thick * 0.4),
                tint,
                0.85,
            );
        }
        top += thick * 2.0 + 3.0 + deep;
        deep *= 1.42;
    }
    stroke(c, (x, 0.0), (x, y - 3.0), 1.0, [0.5, 0.55, 0.5], 0.7);
    fill(c, green, |px, py| {
        let down = (py - y + 3.5) / 4.0;
        ((0.0..1.0).contains(&down) && (px - x).abs() < 2.0 + down * 6.0).then_some(1.1)
    });
    rect(c, (x - 3.0, x + 3.0), (y + 0.5, y + 2.0), WHITE, 1.2);
}

/// A door with no wall round it.
fn lock_smith(c: &mut Canvas, rng: &mut Rng, plot: &Plot) {
    floor(c, rng, plot, &[Floor::Sand, Floor::Paving, Floor::Water]);
    let hue = rng.pick(&[215.0, 0.0, 150.0, 280.0, 35.0]);
    let (wood, frame) = (
        hsl(hue, 0.55, 0.55),
        hsl(rng.pick(&[40.0, 30.0, 210.0]), 0.3, 0.8),
    );
    let half = rng.range(8.0, 10.5);
    let foot = plot.level + 3.0;
    let top = foot - rng.range(29.0, 34.0);
    let is_round = rng.chance(0.4);
    let inside = |px: f32, py: f32, grown: f32| {
        let off = (px - plot.x).abs() / (half + grown);
        let head = match is_round {
            true => top - grown + (half + grown) * (1.0 - (1.0 - off.min(1.0).powi(2)).sqrt()),
            false => top - grown,
        };
        off <= 1.0 && (head..foot).contains(&py)
    };
    // What is behind it shows all round the edge.
    c.each(|c, px, py, fx, fy| {
        let off = (((fx - plot.x) / half).powi(2) + ((fy - foot + 15.0) / 17.0).powi(2)).sqrt();
        if fy < foot {
            c.haze(px, py, LAMP, 0.75 - (off - 1.0) * 0.9);
        }
    });
    fill(c, frame, |px, py| inside(px, py, 2.4).then_some(0.95));
    fill(c, [0.1, 0.1, 0.14], |px, py| {
        inside(px, py, 0.6).then_some(0.0)
    });
    fill(c, wood, |px, py| {
        let (u, v) = ((px - plot.x) / half, (py - top) / (foot - top));
        let panel = |low: f32, high: f32| {
            let across = (0.16..0.82).contains(&u.abs());
            let edge = (low..high).contains(&v) && across;
            let sunk = (low + 0.03..high - 0.03).contains(&v) && (0.26..0.72).contains(&u.abs());
            (edge, sunk)
        };
        let light = match (panel(0.14, 0.46), panel(0.56, 0.9)) {
            ((_, true), _) | (_, (_, true)) => 0.62,
            ((true, _), _) | (_, (true, _)) => 0.08,
            ((false, false), (false, false)) => 0.5,
        };
        inside(px, py, 0.0).then_some(light + 0.2 * u * plot.side)
    });
    let lock = plot.x + plot.side * half * 0.62;
    let middle = (top + foot) / 2.0 + 1.0;
    rect(
        c,
        (lock - 1.5, lock + 1.5),
        (middle - 2.5, middle + 3.0),
        frame,
        1.0,
    );
    lamp(c, lock, middle - 0.5, 1.0, 1.0, LAMP);
    window(c, lock - 0.5, middle, 1, 3);
    // The light it lets through lies on the floor.
    c.each(|c, px, py, fx, fy| {
        let down = fy - foot;
        let reach = half + down * 1.4;
        if down > 0.0 && (fx - plot.x + down * plot.side).abs() < reach && py % 2 == 0 {
            c.shade(px, py, LAMP, 0.7 - down / 16.0);
        }
    });
}

/// Doors stacked as high as houses.
fn door_yard(c: &mut Canvas, rng: &mut Rng, plot: &Plot) {
    floor(c, rng, plot, &[Floor::Paving, Floor::Sand, Floor::Crags]);
    let mut left = rng.range(-2.0, 3.0);
    while left < 60.0 {
        let wide = rng.range(11.0, 16.0);
        let peak = 1.0 - ((left + wide / 2.0 - plot.x) / 46.0).abs();
        let top = plot.level - rng.range(22.0, 38.0) * peak;
        let mut foot = plot.level + 3.0;
        while foot > top {
            // Most lie flat; now and then one stands, with its panels to us.
            let stands = rng.chance(0.22) && foot - top > 9.0;
            let tint = hsl(
                rng.pick(&[5.0, 28.0, 45.0, 150.0, 205.0, 225.0, 330.0]),
                0.5,
                0.62,
            );
            let shift = rng.range(-1.3, 1.3);
            let (from, to) = (left + shift, left + wide + shift);
            let high = match stands {
                true => 10.0,
                false => 2.6,
            };
            let head = foot - high + 0.6;
            fill(c, tint, |px, py| {
                let u = (px - from) / (to - from);
                if !(0.0..1.0).contains(&u) || !(head..foot).contains(&py) {
                    return None;
                }
                let v = (py - head) / high;
                let sunk = stands
                    && (0.18..0.8).contains(&v)
                    && ((0.1..0.42).contains(&u) || (0.58..0.9).contains(&u));
                let toward = match plot.side > 0.0 {
                    true => u,
                    false => 1.0 - u,
                };
                Some(match sunk {
                    true => 0.15,
                    false => 0.4 + 0.65 * toward,
                })
            });
            rect(
                c,
                (from, to),
                (foot - 0.6, foot + 0.4),
                [0.1, 0.1, 0.14],
                0.0,
            );
            if stands {
                c.spark((from + wide * 0.5) as i32, (head + 5.0) as i32, LAMP);
            }
            foot -= high + 0.4;
        }
        left += wide + rng.range(1.0, 4.0);
    }
    // One of them is in use.
    let x = plot.x + rng.range(-6.0, 6.0);
    let foot = plot.level + 4.0;
    rect(
        c,
        (x - 4.5, x + 4.5),
        (foot - 14.0, foot),
        [0.1, 0.1, 0.14],
        0.0,
    );
    rect(c, (x - 3.0, x + 3.0), (foot - 12.5, foot), LAMP, 0.9);
    rect(
        c,
        (x - 3.0, x),
        (foot - 12.5, foot),
        hsl(20.0, 0.5, 0.5),
        0.45,
    );
}

/// Grey curtains round empty beds.
fn lead_ward(c: &mut Canvas, rng: &mut Rng, plot: &Plot) {
    let foot = plot.level + rng.range(-1.0, 2.0);
    let tiles = hsl(rng.pick(&[190.0, 160.0, 230.0]), 0.3, 0.6);
    let pale = rng.range(8.0, 11.0);
    c.each(|c, x, y, fx, fy| {
        if fy > foot {
            let deep = (fy - foot + 2.0) / 5.0;
            let is_dark =
                (((fx - 32.0) / deep / 5.0).floor() + (5.0 / deep).floor()) as i32 % 2 == 0;
            c.shade(x, y, tiles, if is_dark { 0.12 } else { 0.5 });
        }
    });
    let rail = rng.range(4.0, 7.0);
    let count = rng.whole(2, 3);
    let bay = DOTS_X as f32 / count as f32;
    let lit = rng.whole(0, count - 1);
    let fold = rng.range(0.9, 1.5);
    let lead = hsl(rng.pick(&[215.0, 240.0, 200.0]), 0.1, 0.68);
    for i in 0..count {
        let from = i as f32 * bay;
        let open = (
            from + bay * rng.range(0.12, 0.22),
            from + bay * rng.range(0.7, 0.86),
        );
        if i == lit {
            let x = (open.0 + open.1) / 2.0;
            lamp(c, x, rail + 7.0, 1.6, 15.0, LAMP);
            stroke(c, (x, rail), (x, rail + 5.0), 0.9, lead, 0.7);
        }
        // The bed: a head, a mattress nobody is on, two legs.
        let bed = foot - 6.0;
        rect(
            c,
            (open.0 + 1.0, open.1 + 2.0),
            (bed, bed + 3.0),
            WHITE,
            0.9,
        );
        rect(
            c,
            (open.0 + 2.0, open.0 + 2.0 + pale * 0.6),
            (bed - 2.0, bed),
            WHITE,
            1.0,
        );
        rect(
            c,
            (open.0, open.0 + 1.4),
            (bed - 6.0, foot + 1.0),
            lead,
            1.0,
        );
        rect(
            c,
            (open.1 + 1.0, open.1 + 2.4),
            (bed - 2.0, foot + 1.0),
            lead,
            1.0,
        );
        let sway = rng.range(0.0, TAU);
        for (a, b) in [(from - 1.0, open.0), (open.1, from + bay + 1.0)] {
            fill(c, lead, |px, py| {
                let hangs = (rail..foot + 1.5).contains(&py);
                let gather = (px + (py / 9.0 + sway).sin() * 0.8) * fold;
                (hangs && (a..b).contains(&px)).then_some(0.42 + 0.42 * gather.sin())
            });
        }
    }
    rect(c, (0.0, DOTS_X as f32), (rail - 1.5, rail), WHITE, 0.9);
}

/// Sacks of mail to the ceiling.
fn letter_office(c: &mut Canvas, rng: &mut Rng, plot: &Plot) {
    let canvas = rng.pick(&[38.0, 30.0, 48.0]);
    let tints = [
        hsl(canvas, 0.4, 0.66),
        hsl(canvas - 8.0, 0.36, 0.55),
        hsl(canvas + 6.0, 0.3, 0.74),
    ];
    let ink = hsl(rng.pick(&[355.0, 215.0]), 0.7, 0.6);
    // The hatch the clerk looks out of, and the way to it.
    let (x, y) = (
        plot.x + plot.side * rng.range(4.0, 12.0),
        rng.range(17.0, 23.0),
    );
    let mut row = 4.0;
    while row < 56.0 {
        let mut at = rng.range(-5.0, 1.0);
        while at < 68.0 {
            let r = rng.range(4.6, 6.6);
            let tint = rng.pick(&tints);
            let (sx, sy) = (at + r, row + rng.range(-1.2, 1.2));
            let squat = rng.range(0.8, 1.0);
            let grain = plot.grain;
            fill(c, tint, |px, py| {
                let (u, v) = ((px - sx) / r, (py - sy) / (r * squat));
                let out = u * u + v * v;
                let crease = grain.flat(px / 2.0 + sx, py / 2.6) * 0.25;
                let toward = 0.5 + 0.35 * u * plot.side - 0.4 * v;
                (out <= 1.0).then_some(match out > 0.8 {
                    true => 0.02,
                    false => 0.12 + toward * 0.85 - crease,
                })
            });
            // Its neck, tied.
            stroke(
                c,
                (sx - 1.3, sy - r * squat),
                (sx + 1.3, sy - r * squat),
                1.6,
                tint,
                0.95,
            );
            if rng.chance(0.45) {
                let (lx, ly) = (sx + rng.range(-2.5, 0.5), sy + rng.range(-1.0, 1.5));
                rect(c, (lx - 1.0, lx + 3.4), (ly, ly + 2.6), WHITE, 1.1);
                c.spark(lx as i32 + 2, ly as i32, ink);
            }
            at += r * rng.range(1.7, 2.0);
        }
        row += rng.range(6.5, 8.0);
    }
    let (wide, high) = (rng.range(8.0, 10.0), rng.range(8.0, 10.0));
    rect(
        c,
        (x - wide - 1.6, x + wide + 1.6),
        (y - high - 1.6, y + 3.0),
        hsl(canvas, 0.45, 0.42),
        0.8,
    );
    rect(c, (x - wide, x + wide), (y - high, y), LAMP, 0.62);
    // The clerk.
    let dark = [0.1, 0.1, 0.14];
    fill(c, dark, |px, py| {
        let head = ((px - x).powi(2) + (py - y + high * 0.56).powi(2)).sqrt() < 2.4;
        let body = py > y - 3.6 && (px - x).abs() < 4.6 && py < y;
        (head || body).then_some(0.0)
    });
    rect(
        c,
        (x - wide - 2.5, x + wide + 2.5),
        (y, y + 2.0),
        WHITE,
        0.9,
    );
}

/// Ribs of ships in rows.
fn bone_yard(c: &mut Canvas, rng: &mut Rng, plot: &Plot) {
    floor(c, rng, plot, &[Floor::Sand, Floor::Sand, Floor::Crags]);
    let hue = rng.pick(&[45.0, 38.0, 200.0, 60.0]);
    let bone = plot.stone(hsl(hue, 0.3, 0.86), hsl(hue, 0.25, 0.5));
    let hulls = rng.whole(2, 3);
    for row in 0..hulls {
        // The far ones first, smaller and dimmer.
        let near = (row + 1) as f32 / hulls as f32;
        let foot = plot.level + near * 4.0;
        let high = (13.0 + 17.0 * near) * rng.range(0.85, 1.0);
        let wide = 5.0 + 8.0 * near;
        let pitch = 2.6 + 3.4 * near;
        let ribs = rng.whole(6, 9);
        let left = rng.range(4.0, 58.0 - ribs as f32 * pitch * 0.8).max(2.0);
        let lean = plot.side * (0.2 + 0.25 * near);
        let dim = scale([1.0; 3], 0.45 + 0.55 * near);
        let far = plot.stone(blend([0.4, 0.42, 0.5], bone.lit, dim[0]), bone.dark);
        for i in 0..ribs {
            let x = left + i as f32 * pitch;
            let along = i as f32 / (ribs - 1) as f32;
            let tall = high * (0.55 + 0.45 * (along * std::f32::consts::PI).sin());
            let broken = match rng.chance(0.25) {
                true => rng.range(0.35, 0.8),
                false => 1.0,
            };
            far.carve(c, |px, py| {
                let up = (foot - py) / tall;
                if !(0.0..broken).contains(&up) {
                    return None;
                }
                // Each rib bows out and comes back in over the keel.
                let bow = wide * (0.35 + 0.65 * (up * 2.6).sin().max(-0.2));
                let off = (px - x - bow * lean.signum() * 0.7 - up * tall * lean * 0.3).abs();
                let thick = 0.7 + 1.1 * near * (1.0 - up * 0.6);
                (off < thick).then_some((0.45 + 0.6 * up) * (0.4 + 0.6 * near))
            });
        }
        let end = left + (ribs - 1) as f32 * pitch;
        stroke(
            c,
            (left - 3.0, foot),
            (end + 4.0, foot),
            1.4 + near,
            far.lit,
            0.7,
        );
    }
    // Somebody lives under the last of them.
    let x = rng.range(12.0, 52.0);
    let foot = plot.level + 5.0;
    let hut = plot.stone(hsl(20.0, 0.35, 0.5), hsl(20.0, 0.3, 0.3));
    hut.block(c, x - 5.0, x + 5.0, foot - 7.0, foot, 0.0);
    lamp(c, x, foot - 4.0, 1.5, 6.0, LAMP);
}

/// A red door in the cold.
fn boiler_room(c: &mut Canvas, rng: &mut Rng, plot: &Plot) {
    let cold = rng.range(195.0, 230.0);
    let ice = plot.stone(hsl(cold, 0.4, 0.74), hsl(cold, 0.45, 0.4));
    let snow = rng.noise();
    let top = rng.range(12.0, 17.0);
    let half = rng.range(19.0, 25.0);
    // Two chimneys, and the only warm air for a long way.
    for i in [-1.0, 1.0] {
        let x = plot.x + i * half * rng.range(0.45, 0.7);
        let head = top - rng.range(4.0, 9.0);
        let drift = rng.range(0.4, 1.1) * plot.side;
        let puffs = rng.noise();
        c.each(|c, px, py, fx, fy| {
            let up = head - fy;
            let off = (fx - x - up * drift).abs() / (2.0 + up * 0.5);
            if up > 0.0 && off < 1.0 {
                let thick = puffs.rough([fx / 6.0, fy / 5.0, 1.0]);
                c.haze(px, py, [0.66, 0.6, 0.62], (1.0 - off) * thick * 0.95);
            }
        });
        ice.block(c, x - 2.4, x + 2.4, head, top + 2.0, 0.0);
    }
    ice.carve(c, |x, y| {
        let off = (x - plot.x) / half;
        if off.abs() > 1.0 || !(top..48.0).contains(&y) {
            return None;
        }
        let is_seam = (y - top) % 8.0 < 1.0 || (x - plot.x + 80.0) % 10.0 < 1.0;
        let is_rivet =
            (y - top) % 8.0 > 3.0 && (y - top) % 8.0 < 4.2 && (x - plot.x + 80.0) % 10.0 < 3.0;
        Some(match (is_seam, is_rivet) {
            (true, _) => 0.02,
            (false, true) => 0.8,
            (false, false) => 0.34 * ice.face(off * 0.5 + 0.5),
        })
    });
    let red = hsl(rng.range(2.0, 14.0), 0.95, 0.56);
    let r = rng.range(8.5, 11.0);
    let foot = plot.level + 4.0;
    let y = foot - r - 4.0;
    fill(c, red, |px, py| {
        let out = ((px - plot.x).powi(2) + (py - y).powi(2)).sqrt();
        let inside = out <= r || ((px - plot.x).abs() <= r && (y..foot).contains(&py));
        let grille = (py - y).abs() < 4.6 && (px - plot.x).abs() < 5.4;
        inside.then_some(match grille {
            true => 0.0,
            false if out > r - 1.4 && py < y => 1.1,
            false => 0.72,
        })
    });
    for i in 0..3 {
        let slot = y - 3.4 + i as f32 * 2.8;
        window(c, plot.x - 4.0, slot, 9, 1);
    }
    c.spark(
        (plot.x + plot.side * (r - 3.0)) as i32,
        (y + 7.0) as i32,
        WHITE,
    );
    c.each(|c, x, y, fx, fy| {
        let drift = plot.level + 4.0 - snow.flat(fx / 10.0, 0.0) * 5.0;
        if fy > drift {
            let near = 1.0 - ((fx - plot.x).abs() / (r * 2.2)).min(1.0);
            let tint = blend(WHITE, red, near * 0.75);
            c.shade(
                x,
                y,
                tint,
                0.92 - (fy - drift) * 0.05 - snow.flat(fx / 3.0, fy / 2.0) * 0.3,
            );
        }
    });
    for _ in 0..rng.whole(20, 50) {
        let (x, y) = (rng.whole(0, DOTS_X - 1), rng.whole(0, DOTS_Y - 8));
        c.haze(x, y, WHITE, 2.0);
    }
}

fn floor(c: &mut Canvas, rng: &mut Rng, plot: &Plot, floors: &[Floor]) {
    let hue = rng.range(0.0, 360.0);
    let ground = plot.stone(hsl(hue, 0.25, 0.6), hsl(hue, 0.25, 0.4));
    let floor = rng.pick(floors);
    lay_floor(c, rng, floor, plot.level, &ground);
}
