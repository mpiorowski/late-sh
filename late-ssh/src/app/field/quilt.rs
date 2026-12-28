//! The Quilt's rules: sudokus sewn together at the corners, so the box two
//! of them share has to fit both. Pure. `Quilt` is the board with its
//! answer and stays with the service; `clash` and the geometry work from
//! the digits on show, which is all a player has.

use anyhow::{Result, bail};

use super::board::Size;

/// A patch is one sudoku: nine cells a side, in boxes of three.
pub const PATCH_SIDE: u16 = 9;
pub const BOX_SIDE: u16 = 3;
/// How far apart two patches of a row start, and how far the rows between
/// them are set in: a patch there shares each of its corner boxes.
const PATCH_STEP: u16 = 12;
pub const PATCH_INSET: u16 = 6;

/// How many patches the outer rows have across and down. The rows between
/// them have one fewer each way, in the gaps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub across: u16,
    pub down: u16,
}

impl Layout {
    pub const fn size(self) -> Size {
        Size {
            rows: self.down * PATCH_STEP - BOX_SIDE,
            cols: self.across * PATCH_STEP - BOX_SIDE,
        }
    }

    /// How many patches it is.
    pub const fn patches(self) -> u16 {
        self.across * self.down + (self.across - 1) * (self.down - 1)
    }
}

/// The top left cell of every patch of a board this size, in the order
/// they are lettered: left to right, top to bottom.
pub fn patches(size: Size) -> Vec<(u16, u16)> {
    (0..size.rows / PATCH_INSET)
        .flat_map(|row| {
            let first = (row % 2) * PATCH_INSET;
            (0..)
                .map(move |col| (row * PATCH_INSET, first + col * PATCH_STEP))
                .take_while(move |(_, col)| col + PATCH_SIDE <= size.cols)
        })
        .filter(|(row, _)| row + PATCH_SIDE <= size.rows)
        .collect()
}

/// The patches `cell` is in: one, two for a shared corner, none for a hole.
pub fn patches_of(size: Size, cell: u32) -> impl Iterator<Item = (usize, (u16, u16))> {
    let (row, col) = size.row_col(cell);
    patches(size)
        .into_iter()
        .enumerate()
        .filter(move |(_, (top, left))| {
            (*top..top + PATCH_SIDE).contains(&row) && (*left..left + PATCH_SIDE).contains(&col)
        })
}

/// A patch's letter, `A` for the top left one.
pub fn patch_letter(patch: usize) -> char {
    (b'A' + patch as u8) as char
}

/// The cell as the board's lines and chat name it: its patch, then its row
/// and column in it from one, `F 3,7`. A shared cell goes by the first.
pub fn name(size: Size, cell: u32) -> String {
    let (row, col) = size.row_col(cell);
    match patches_of(size, cell).next() {
        Some((patch, (top, left))) => format!(
            "{} {},{}",
            patch_letter(patch),
            row - top + 1,
            col - left + 1
        ),
        None => "a hole".to_string(),
    }
}

/// Every other cell that may not hold the same digit as `cell`: its row,
/// column and box in each patch it is in.
pub fn peers(size: Size, cell: u32) -> Vec<u32> {
    let (row, col) = size.row_col(cell);
    let mut peers = Vec::new();
    for (_, (top, left)) in patches_of(size, cell) {
        let box_top = row - row % BOX_SIDE;
        let box_left = col - col % BOX_SIDE;
        for step in 0..PATCH_SIDE {
            peers.push(size.cell(row, left + step));
            peers.push(size.cell(top + step, col));
            peers.push(size.cell(box_top + step / BOX_SIDE, box_left + step % BOX_SIDE));
        }
    }
    peers.sort_unstable();
    peers.dedup();
    peers.retain(|peer| *peer != cell);
    peers
}

/// Where `digit` already is in `cell`'s row, column or box, by the digits
/// on show. Anybody can see it, so a slip there does not cost a day.
pub fn clash(
    size: Size,
    shown: impl Fn(u32) -> Option<Digit>,
    cell: u32,
    digit: Digit,
) -> Option<u32> {
    peers(size, cell)
        .into_iter()
        .find(|peer| shown(*peer) == Some(digit))
}

/// 1 to 9.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Digit(u8);

impl Digit {
    pub fn new(value: u8) -> Option<Self> {
        (1..=9).contains(&value).then_some(Self(value))
    }

    pub const fn get(self) -> u8 {
        self.0
    }
}

/// One cell of the answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stitch {
    /// No cell: a gap between the patches.
    Hole,
    /// On show from the start.
    Given(Digit),
    /// For the house to place.
    Blank(Digit),
}

/// A quilt with its answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quilt {
    size: Size,
    stitches: Vec<Stitch>,
}

impl Quilt {
    /// From a board's row, as migration 310 writes it.
    pub fn parse(size: Size, cells: &str) -> Result<Self> {
        let stitches: Vec<Stitch> = cells
            .bytes()
            .map(|byte| {
                Ok(match byte {
                    b'1'..=b'9' => Stitch::Blank(Digit(byte - b'0')),
                    b'a'..=b'i' => Stitch::Given(Digit(byte - b'a' + 1)),
                    b'.' => Stitch::Hole,
                    _ => bail!("a quilt holds the byte {byte}"),
                })
            })
            .collect::<Result<_>>()?;
        if stitches.len() != size.area() as usize {
            bail!("a quilt of {} cells is not its size", stitches.len());
        }
        Ok(Self { size, stitches })
    }

    /// What [`Self::parse`] reads.
    pub fn encode(&self) -> String {
        self.stitches
            .iter()
            .map(|stitch| match stitch {
                Stitch::Hole => '.',
                Stitch::Given(digit) => (b'a' + digit.get() - 1) as char,
                Stitch::Blank(digit) => (b'0' + digit.get()) as char,
            })
            .collect()
    }

    pub fn size(&self) -> Size {
        self.size
    }

    pub fn stitch(&self, cell: u32) -> Stitch {
        self.stitches[cell as usize]
    }

    /// Digits for the house to place.
    pub fn blanks(&self) -> u32 {
        self.stitches
            .iter()
            .filter(|stitch| matches!(stitch, Stitch::Blank(_)))
            .count() as u32
    }

    /// Sew one: a full answer, then every digit taken off that the rest
    /// still lead back to by singles alone, the last open place for a digit
    /// or the last digit for a cell. So it has one solution and nobody ever
    /// has to guess. A second or two of work at the house's size.
    pub fn sew(layout: Layout, seed: u64) -> Result<Self> {
        let cloth = Cloth::new(layout.size());
        let mut rng = Rng(seed);
        let Some(answer) = cloth.fill(&mut rng) else {
            bail!("no quilt fits under seed {seed}");
        };
        let mut shown = answer.clone();
        let mut order = cloth.cells.clone();
        rng.shuffle(&mut order);
        for cell in order {
            let digit = std::mem::take(&mut shown[cell]);
            // Placed back at once by what is left: the board it leaves is
            // the one already known to solve.
            let at_once = cloth.single_at(&shown, cell);
            if !at_once && !cloth.solves(&shown) {
                shown[cell] = digit;
            }
        }
        Ok(Self {
            size: layout.size(),
            stitches: answer
                .iter()
                .zip(&shown)
                .map(|(answer, shown)| match (*answer, *shown) {
                    (0, _) => Stitch::Hole,
                    (digit, 0) => Stitch::Blank(Digit(digit)),
                    (digit, _) => Stitch::Given(Digit(digit)),
                })
                .collect(),
        })
    }

    /// Whether the digits given lead to all the others by singles.
    #[cfg(test)]
    pub fn solves_from_its_givens(&self) -> bool {
        let shown: Vec<u8> = self
            .stitches
            .iter()
            .map(|stitch| match stitch {
                Stitch::Given(digit) => digit.get(),
                Stitch::Hole | Stitch::Blank(_) => 0,
            })
            .collect();
        Cloth::new(self.size).solves(&shown)
    }
}

/// Nodes one attempt at a full answer may try before it starts over, and
/// how many attempts there are. An attempt nearly always lands on the
/// first.
const FILL_NODES: usize = 20_000;
const FILL_ATTEMPTS: usize = 500;
/// Every digit a cell may hold, a bit each.
const ANY: u16 = 0x3FE;

/// A board's geometry worked out once, for the generator: digits are 0
/// where there is none.
struct Cloth {
    /// The cells that are not holes.
    cells: Vec<usize>,
    /// Every row, column and box of every patch, a shared box once.
    units: Vec<Vec<usize>>,
    units_of: Vec<Vec<usize>>,
    peers: Vec<Vec<usize>>,
}

impl Cloth {
    fn new(size: Size) -> Self {
        let at = |row, col| size.cell(row, col) as usize;
        let mut units: Vec<Vec<usize>> = patches(size)
            .into_iter()
            .flat_map(|(top, left)| {
                (0..PATCH_SIDE).flat_map(move |unit| {
                    let steps = 0..PATCH_SIDE;
                    [
                        steps.clone().map(|s| at(top + unit, left + s)).collect(),
                        steps.clone().map(|s| at(top + s, left + unit)).collect(),
                        steps
                            .map(|s| {
                                at(
                                    top + unit / BOX_SIDE * BOX_SIDE + s / BOX_SIDE,
                                    left + unit % BOX_SIDE * BOX_SIDE + s % BOX_SIDE,
                                )
                            })
                            .collect(),
                    ]
                })
            })
            .collect();
        units.sort_unstable();
        units.dedup();
        let mut units_of = vec![Vec::new(); size.area() as usize];
        for (index, unit) in units.iter().enumerate() {
            for &cell in unit {
                units_of[cell].push(index);
            }
        }
        Self {
            cells: (0..units_of.len())
                .filter(|cell| !units_of[*cell].is_empty())
                .collect(),
            peers: (0..size.area())
                .map(|cell| {
                    peers(size, cell)
                        .into_iter()
                        .map(|peer| peer as usize)
                        .collect()
                })
                .collect(),
            units,
            units_of,
        }
    }

    /// The digits `cell` may still hold, beside what is on the board.
    fn open(&self, digits: &[u8], cell: usize) -> u16 {
        self.peers[cell]
            .iter()
            .fold(ANY, |open, peer| open & !(1 << digits[*peer]))
            & ANY
    }

    /// Whether the empty `cell` is settled by what is on the board: one
    /// digit left for it, or a digit with nowhere else to go.
    fn single_at(&self, digits: &[u8], cell: usize) -> bool {
        let open = self.open(digits, cell);
        open.count_ones() == 1
            || self.units_of[cell].iter().any(|unit| {
                let elsewhere = self.units[*unit]
                    .iter()
                    .filter(|other| **other != cell && digits[**other] == 0)
                    .fold(0, |seen, other| seen | self.open(digits, *other));
                open & !elsewhere != 0
            })
    }

    /// Whether singles alone fill the whole board.
    fn solves(&self, digits: &[u8]) -> bool {
        let mut digits = digits.to_vec();
        let mut open = vec![0; digits.len()];
        let mut empty = 0;
        for &cell in &self.cells {
            if digits[cell] == 0 {
                open[cell] = self.open(&digits, cell);
                empty += 1;
            }
        }
        while empty > 0 {
            let mut placed = false;
            let mut place = |digits: &mut [u8], open: &mut [u16], cell: usize, bit: u16| {
                digits[cell] = bit.trailing_zeros() as u8;
                open[cell] = 0;
                for &peer in &self.peers[cell] {
                    open[peer] &= !bit;
                }
                empty -= 1;
                placed = true;
            };
            for &cell in &self.cells {
                if open[cell].count_ones() == 1 {
                    let bit = open[cell];
                    place(&mut digits, &mut open, cell, bit);
                }
            }
            for unit in &self.units {
                // The digits with exactly one place left in the unit.
                let (once, twice) = unit.iter().fold((0u16, 0u16), |(once, twice), cell| {
                    (once | open[*cell], twice | (once & open[*cell]))
                });
                let mut alone = once & !twice;
                while alone != 0 {
                    let bit = alone.isolate_lowest_one();
                    alone &= !bit;
                    if let Some(&cell) = unit.iter().find(|cell| open[**cell] & bit != 0) {
                        place(&mut digits, &mut open, cell, bit);
                    }
                }
            }
            if !placed {
                return false;
            }
        }
        true
    }

    /// A full answer: the cell with the fewest digits left first, starting
    /// over when one attempt gets lost.
    fn fill(&self, rng: &mut Rng) -> Option<Vec<u8>> {
        (0..FILL_ATTEMPTS).find_map(|_| {
            let mut digits = vec![0; self.peers.len()];
            let mut open = vec![ANY; self.peers.len()];
            let mut nodes = FILL_NODES;
            self.fill_from(rng, &mut digits, &mut open, &mut nodes)
                .then_some(digits)
        })
    }

    fn fill_from(
        &self,
        rng: &mut Rng,
        digits: &mut [u8],
        open: &mut [u16],
        nodes: &mut usize,
    ) -> bool {
        if *nodes == 0 {
            return false;
        }
        *nodes -= 1;
        let next = self
            .cells
            .iter()
            .copied()
            .filter(|cell| digits[*cell] == 0)
            .min_by_key(|cell| (open[*cell].count_ones(), rng.next() % 64));
        let Some(cell) = next else {
            return true;
        };
        let mut choices: Vec<u8> = (1..=9).filter(|d| open[cell] >> d & 1 == 1).collect();
        rng.shuffle(&mut choices);
        for digit in choices {
            digits[cell] = digit;
            let closed: Vec<usize> = self.peers[cell]
                .iter()
                .copied()
                .filter(|peer| open[*peer] >> digit & 1 == 1)
                .collect();
            for &peer in &closed {
                open[peer] &= !(1 << digit);
            }
            if self.fill_from(rng, digits, open, nodes) {
                return true;
            }
            for &peer in &closed {
                open[peer] |= 1 << digit;
            }
            digits[cell] = 0;
        }
        false
    }
}

/// SplitMix64: a quilt is a function of its seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^ (mixed >> 31)
    }

    fn shuffle<T>(&mut self, items: &mut [T]) {
        for last in (1..items.len()).rev() {
            let other = (self.next() % (last as u64 + 1)) as usize;
            items.swap(last, other);
        }
    }
}
