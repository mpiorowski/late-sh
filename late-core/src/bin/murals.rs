//! Prepares the Mural's pictures (`late-ssh/src/app/field/CONTEXT.md`):
//! reads one-bit drawings, nudges them until every panel is solvable by
//! line logic, shows them, and writes the SQL that adds them to the pool.
//! `scripts/murals.sh` draws the bitmaps and runs this.
//!
//! The pictures are a secret the whole house is guessing at, so they live
//! in the database and in the gitignored `tmp/`, never in the repository.

use std::{env, fs, path::Path, path::PathBuf};

use anyhow::{Context, Result, bail};
use late_core::{
    models::mural::MuralPicture,
    mural::{PANEL_SIDE, Picture},
};

/// Fills a picture may take: about a week of the house at ten a day each.
const FILLS: std::ops::RangeInclusive<u32> = 900..=1_600;
/// Panels all blank or all filled, which are nothing to play.
const MAX_DULL_PANELS: usize = 2;
/// Cells the repair may move before the drawing no longer is the drawing.
const MAX_FLIPS: u32 = 40;
/// The longest title `mural_pictures` takes (migration 309).
const MAX_TITLE: usize = 40;

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["check", dir] => check(Path::new(dir)),
        ["sql", dir] => sql(Path::new(dir)),
        _ => bail!("usage: murals check|sql <dir of .pbm drawings>"),
    }
}

/// A drawing read and repaired, and what is wrong with it if anything is.
struct Drawing {
    title: String,
    picture: Picture,
    flips: u32,
    problems: Vec<String>,
}

fn check(dir: &Path) -> Result<()> {
    let drawings = read_dir(dir)?;
    let bad = drawings.iter().filter(|d| !d.problems.is_empty()).count();
    for drawing in &drawings {
        println!(
            "── {} · {} fills · {} cells nudged",
            drawing.title,
            drawing.picture.fills(),
            drawing.flips
        );
        println!("{}", drawing.picture.preview());
        for problem in &drawing.problems {
            println!("   PROBLEM: {problem}");
        }
    }
    println!("{} drawings, {bad} with problems", drawings.len());
    match bad {
        0 => Ok(()),
        _ => bail!("{bad} drawings are not fit to play"),
    }
}

/// One insert per drawing. A title already in the pool is left as it is, so
/// the same folder can be loaded again after adding to it.
fn sql(dir: &Path) -> Result<()> {
    let drawings = read_dir(dir)?;
    for drawing in &drawings {
        if let Some(problem) = drawing.problems.first() {
            bail!("{} is not fit to play: {problem}", drawing.title);
        }
    }
    println!("BEGIN;");
    for drawing in &drawings {
        println!(
            "{}",
            MuralPicture::insert_sql(&drawing.title, &drawing.picture)
        );
    }
    println!("COMMIT;");
    Ok(())
}

fn read_dir(dir: &Path) -> Result<Vec<Drawing>> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .map(|entry| Ok(entry?.path()))
        .collect::<Result<_>>()?;
    paths.retain(|path| path.extension().is_some_and(|ext| ext == "pbm"));
    paths.sort();
    if paths.is_empty() {
        bail!("no .pbm drawings in {}", dir.display());
    }
    paths
        .iter()
        .map(|path| read(path).with_context(|| format!("reading {}", path.display())))
        .collect()
}

/// A drawing from a plain (`P1`) bitmap, titled by its file name:
/// `old-lighthouse.pbm` is "old lighthouse".
fn read(path: &Path) -> Result<Drawing> {
    let title = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .context("a drawing needs a name")?
        .replace('-', " ");
    let text = fs::read_to_string(path)?;
    let mut words = text.split_whitespace();
    let (Some("P1"), Some(cols), Some(rows)) = (words.next(), words.next(), words.next()) else {
        bail!("not a plain P1 bitmap");
    };
    let cells: String = words.collect();
    let mut picture = Picture::parse(rows.parse()?, cols.parse()?, &cells)?;

    let mut problems = Vec::new();
    if title.chars().count() > MAX_TITLE {
        problems.push(format!(
            "its title is over {MAX_TITLE} characters, the most the pool takes"
        ));
    }
    let flips = match picture.make_solvable() {
        Some(flips) => {
            if flips > MAX_FLIPS {
                problems.push(format!("{flips} cells nudged, {MAX_FLIPS} at most"));
            }
            flips
        }
        None => {
            let stuck: Vec<String> = (0..picture.panels())
                .filter(|panel| !picture.stuck_cells(*panel).is_empty())
                .map(|panel| panel_place(&picture, panel))
                .collect();
            problems.push(format!("takes a guess in {}", stuck.join(", ")));
            0
        }
    };
    let fills = picture.fills();
    if !FILLS.contains(&fills) {
        problems.push(format!(
            "{fills} fills, {} to {} wanted",
            FILLS.start(),
            FILLS.end()
        ));
    }
    let area = u32::from(PANEL_SIDE) * u32::from(PANEL_SIDE);
    let dull: Vec<String> = (0..picture.panels())
        .filter(|panel| {
            let fills: u32 = picture
                .panel_clues(*panel)
                .rows
                .iter()
                .flatten()
                .map(|run| u32::from(*run))
                .sum();
            fills == 0 || fills == area
        })
        .map(|panel| panel_place(&picture, panel))
        .collect();
    if dull.len() > MAX_DULL_PANELS {
        problems.push(format!(
            "{} panels all blank or all filled, {MAX_DULL_PANELS} at most: {}",
            dull.len(),
            dull.join(", ")
        ));
    }
    Ok(Drawing {
        title,
        picture,
        flips,
        problems,
    })
}

/// Where a panel is, for whoever has to redraw it.
fn panel_place(picture: &Picture, panel: usize) -> String {
    let across = usize::from(picture.cols() / PANEL_SIDE);
    format!(
        "panel row {} col {}",
        panel / across + 1,
        panel % across + 1
    )
}
