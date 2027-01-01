use std::{array, collections::HashMap};

use chrono::NaiveDate;
use rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::svc::SpiderService;
use crate::app::games::cards::{CardRank, CardSuit, PlayingCard};
use crate::metrics::{ArcadeDifficulty, ArcadeFinish, ArcadeMode};
use late_core::models::spider::{Game, GameParams};

pub const DIFFICULTIES: [&str; 2] = ["2-suit", "4-suit"];
/// The metric label of each row of `DIFFICULTIES`, in the same order.
/// Sized by the table, so a new difficulty must be labeled to build.
const DIFFICULTY_METRICS: [ArcadeDifficulty; DIFFICULTIES.len()] =
    [ArcadeDifficulty::TwoSuit, ArcadeDifficulty::FourSuit];

/// Spider's ten tableau columns, eight completed-run slots, and two packs
/// of cards. The three are locked together: eight runs of thirteen is the
/// whole deck, and that is what winning means.
pub const COLUMNS: usize = 10;
pub const FOUNDATIONS: usize = 8;
pub const DECK_SIZE: usize = 104;
/// The run a foundation takes, king down to ace.
pub const RUN_LEN: usize = 13;
/// Cards on the table at the deal; the rest is the stock, five rows of ten.
const DEALT: usize = 54;
/// The first four columns get a sixth card, so the deal is 54 and not 50.
const DEEP_COLUMNS: usize = 4;

/// Which destructive action a pending confirmation is armed for. Tracking the
/// kind keeps the reset keys distinct: pressing `n` then `r` re-arms for
/// reset instead of firing the new-board press, and vice versa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResetKind {
    NewBoard,
    Reset,
    Reroll,
}

impl ResetKind {
    pub fn confirm_tip(self) -> &'static str {
        match self {
            ResetKind::NewBoard => "Press again for a new board",
            ResetKind::Reset => "Press again to reset",
            ResetKind::Reroll => "Press again to reroll the deck",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Suit {
    Hearts,
    Diamonds,
    Clubs,
    Spades,
}

impl Suit {
    pub fn short(self) -> &'static str {
        match self {
            Suit::Hearts => "H",
            Suit::Diamonds => "D",
            Suit::Clubs => "C",
            Suit::Spades => "S",
        }
    }

    pub fn glyph(self) -> char {
        match self {
            Suit::Hearts => '♥',
            Suit::Diamonds => '♦',
            Suit::Clubs => '♣',
            Suit::Spades => '♠',
        }
    }

    pub fn is_red(self) -> bool {
        matches!(self, Suit::Hearts | Suit::Diamonds)
    }
}

/// The suits a board is dealt from, and how many copies of each. Spider is
/// always 104 cards: two suits means four packs of each, four suits two.
pub fn suits_for(difficulty_key: &str) -> &'static [Suit] {
    match difficulty_key {
        "4-suit" => &[Suit::Spades, Suit::Hearts, Suit::Clubs, Suit::Diamonds],
        _ => &[Suit::Spades, Suit::Hearts],
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    pub suit: Suit,
    pub rank: u8,
}

impl Card {
    pub fn label(self) -> String {
        let rank = match self.rank {
            1 => "A".to_string(),
            11 => "J".to_string(),
            12 => "Q".to_string(),
            13 => "K".to_string(),
            n => n.to_string(),
        };
        format!("{rank:<2}{}", self.suit.short())
    }

    /// Spider stacks by rank alone: a seven goes on any eight. Suit only
    /// matters for lifting a run, never for landing one.
    fn can_stack_on(self, target: Card) -> bool {
        self.rank + 1 == target.rank
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableauCard {
    pub card: Card,
    pub face_up: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Daily,
    Personal,
}

impl Mode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Mode::Daily => "daily",
            Mode::Personal => "personal",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    Stock,
    Tableau(usize, usize),
}

/// What is picked up. Spider has one kind: a run off a tableau column.
/// Nothing is ever taken back off a foundation, so a completed run is gone
/// for good.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub col: usize,
    pub row: usize,
}

#[derive(Clone)]
pub(crate) struct Snapshot {
    seed: u64,
    stock: Vec<Card>,
    foundations: [Vec<Card>; FOUNDATIONS],
    tableau: [Vec<TableauCard>; COLUMNS],
    is_game_over: bool,
}

pub struct State {
    pub user_id: Uuid,
    pub mode: Mode,
    pub selected_difficulty: usize,
    pub seed: u64,
    pub stock: Vec<Card>,
    pub foundations: [Vec<Card>; FOUNDATIONS],
    pub tableau: [Vec<TableauCard>; COLUMNS],
    pub cursor: Focus,
    pub selection: Option<Selection>,
    pub is_game_over: bool,
    pub scroll_offset: u16,
    pub reset_pending: Option<ResetKind>,
    /// The board's finish has been counted. Not part of a snapshot and not
    /// restored by undo: a won board undone and replayed is the same win,
    /// counted once. A snapshot applied won (a reload) starts counted.
    finish_recorded: bool,
    undo_stack: Vec<Snapshot>,
    daily_snapshots: HashMap<String, Snapshot>,
    /// The UTC date `daily_snapshots` was built for. A session that never
    /// disconnects has to notice midnight itself; see `ensure_current_daily`.
    daily_date: NaiveDate,
    personal_snapshots: HashMap<String, Snapshot>,
    pub svc: SpiderService,
}

impl State {
    pub fn new(user_id: Uuid, svc: SpiderService, saved_games: Vec<Game>) -> Self {
        let today = svc.today();
        let mut daily_snapshots = HashMap::new();
        let mut personal_snapshots = HashMap::new();

        for &difficulty_key in &DIFFICULTIES {
            let daily_snapshot = saved_games
                .iter()
                .find(|game| {
                    game.mode == "daily"
                        && game.difficulty_key == difficulty_key
                        && is_current_daily_game(game.puzzle_date, today)
                })
                .map(snapshot_from_game)
                .unwrap_or_else(|| {
                    snapshot_from_seed(svc.get_daily_seed(difficulty_key), difficulty_key)
                });
            daily_snapshots.insert(difficulty_key.to_string(), daily_snapshot);

            if let Some(snapshot) = saved_games
                .iter()
                .find(|game| game.mode == "personal" && game.difficulty_key == difficulty_key)
                .map(snapshot_from_game)
            {
                personal_snapshots.insert(difficulty_key.to_string(), snapshot);
            }
        }

        let mut state = Self {
            user_id,
            mode: Mode::Daily,
            selected_difficulty: 0,
            seed: 0,
            stock: Vec::new(),
            foundations: array::from_fn(|_| Vec::new()),
            tableau: array::from_fn(|_| Vec::new()),
            cursor: Focus::Stock,
            selection: None,
            is_game_over: false,
            scroll_offset: 0,
            reset_pending: None,
            finish_recorded: false,
            undo_stack: Vec::new(),
            daily_snapshots,
            daily_date: today,
            personal_snapshots,
            svc,
        };
        state.load_mode_snapshot_for_selected_difficulty();
        state
    }

    /// Roll the daily deals forward when the UTC date changes under a live
    /// session; see `minesweeper::state::State::ensure_current_daily` for why
    /// only a long-lived connection needs this. Returns true when they moved.
    pub fn ensure_current_daily(&mut self) -> bool {
        let today = self.svc.today();
        if self.daily_date == today {
            return false;
        }
        self.daily_date = today;
        for &difficulty_key in &DIFFICULTIES {
            self.daily_snapshots.insert(
                difficulty_key.to_string(),
                snapshot_from_seed(self.svc.get_daily_seed(difficulty_key), difficulty_key),
            );
        }
        if self.mode == Mode::Daily {
            self.reset_pending = None;
            self.undo_stack.clear();
            self.load_mode_snapshot_for_selected_difficulty();
        }
        true
    }

    pub fn daily_date(&self) -> NaiveDate {
        self.daily_date
    }

    pub fn difficulty_key(&self) -> &'static str {
        DIFFICULTIES[self.selected_difficulty]
    }

    /// How many suits the open board is dealt from: the 2 or the 4 the
    /// difficulty is named for.
    pub fn suit_count(&self) -> usize {
        suits_for(self.difficulty_key()).len()
    }

    /// Stock rows left to deal. Each one lays a card on every column.
    pub fn deals_left(&self) -> usize {
        self.stock.len() / COLUMNS
    }

    /// Index of the first daily difficulty whose deal has been touched (any
    /// move from the deterministic fresh deal counts) and is not yet won:
    /// the live board when it is the active daily, the stored snapshot
    /// otherwise.
    pub fn first_unfinished_daily(&self) -> Option<usize> {
        DIFFICULTIES.iter().enumerate().find_map(|(index, dk)| {
            let started = if self.mode == Mode::Daily && index == self.selected_difficulty {
                !self.is_game_over && !self.is_fresh_deal()
            } else {
                self.daily_snapshots.get(*dk).is_some_and(|snapshot| {
                    !snapshot.is_game_over && !snapshot_is_fresh_deal(snapshot, dk)
                })
            };
            started.then_some(index)
        })
    }

    /// True while the active board is a daily (not a personal board). The
    /// backtick workspace cycle only counts daily boards as stops.
    pub fn is_daily_active(&self) -> bool {
        self.mode == Mode::Daily
    }

    /// The live board still matches the untouched deal for its seed.
    fn is_fresh_deal(&self) -> bool {
        let fresh = snapshot_from_seed(self.seed, self.difficulty_key());
        self.stock == fresh.stock
            && self.foundations == fresh.foundations
            && self.tableau == fresh.tableau
    }

    /// Jump straight to a daily board: the backtick workspace entry path.
    pub fn open_daily(&mut self, difficulty_index: usize) {
        self.clear_reset_pending();
        self.store_active_snapshot();
        self.mode = Mode::Daily;
        self.selected_difficulty = difficulty_index.min(DIFFICULTIES.len() - 1);
        self.load_mode_snapshot_for_selected_difficulty();
    }

    pub fn show_daily(&mut self) {
        self.clear_reset_pending();
        self.store_active_snapshot();
        self.mode = Mode::Daily;
        self.load_mode_snapshot_for_selected_difficulty();
    }

    pub fn show_personal(&mut self) {
        self.clear_reset_pending();
        self.store_active_snapshot();
        self.mode = Mode::Personal;
        if !self.personal_snapshots.contains_key(self.difficulty_key()) {
            let snapshot = snapshot_from_seed(random_seed(), self.difficulty_key());
            self.personal_snapshots
                .insert(self.difficulty_key().to_string(), snapshot);
        }
        self.load_mode_snapshot_for_selected_difficulty();
    }

    pub fn next_difficulty(&mut self) {
        self.clear_reset_pending();
        self.store_active_snapshot();
        self.selected_difficulty = (self.selected_difficulty + 1) % DIFFICULTIES.len();
        self.load_mode_snapshot_for_selected_difficulty();
    }

    pub fn prev_difficulty(&mut self) {
        self.clear_reset_pending();
        self.store_active_snapshot();
        self.selected_difficulty =
            (self.selected_difficulty + DIFFICULTIES.len() - 1) % DIFFICULTIES.len();
        self.load_mode_snapshot_for_selected_difficulty();
    }

    pub fn new_personal_board(&mut self) {
        self.clear_reset_pending();
        self.store_active_snapshot();
        let snapshot = snapshot_from_seed(random_seed(), self.difficulty_key());
        self.personal_snapshots
            .insert(self.difficulty_key().to_string(), snapshot);
        self.mode = Mode::Personal;
        self.load_mode_snapshot_for_selected_difficulty();
        self.save_async();
    }

    pub fn reset_board(&mut self) {
        if self.is_game_over {
            return;
        }
        self.clear_reset_pending();
        let snapshot = snapshot_from_seed(self.seed, self.difficulty_key());
        self.apply_snapshot(snapshot.clone());
        self.replace_mode_snapshot_for_selected_difficulty(snapshot);
        self.save_async();
    }

    /// Deal a brand-new random pack for the current mode and difficulty.
    /// Solvability checking is too expensive, so this is the escape hatch for
    /// an unwinnable daily. Unlike `reset_board` it picks a fresh seed, and
    /// it is allowed even after a game is over.
    pub fn reroll(&mut self) {
        self.clear_reset_pending();
        let snapshot = snapshot_from_seed(random_seed(), self.difficulty_key());
        self.apply_snapshot(snapshot.clone());
        self.replace_mode_snapshot_for_selected_difficulty(snapshot);
        self.save_async();
    }

    pub fn scroll_up(&mut self) {
        self.clear_reset_pending();
        self.scroll_offset = self.scroll_offset.saturating_sub(3);
    }

    pub fn scroll_down(&mut self) {
        self.clear_reset_pending();
        self.scroll_offset = self.scroll_offset.saturating_add(3);
    }

    pub fn move_horizontal(&mut self, delta: isize) {
        self.clear_reset_pending();
        self.cursor = match self.cursor {
            Focus::Stock => Focus::Stock,
            Focus::Tableau(col, row) => {
                let next_col = (col as isize + delta).clamp(0, COLUMNS as isize - 1) as usize;
                Focus::Tableau(next_col, row.min(self.max_tableau_row(next_col)))
            }
        };
        self.clamp_cursor();
    }

    pub fn move_vertical(&mut self, delta: isize) {
        self.clear_reset_pending();
        self.cursor = match self.cursor {
            Focus::Stock if delta > 0 => Focus::Tableau(0, self.max_tableau_row(0)),
            Focus::Stock => Focus::Stock,
            Focus::Tableau(col, row) => {
                if delta < 0 {
                    if row == 0 {
                        Focus::Stock
                    } else {
                        Focus::Tableau(col, row - 1)
                    }
                } else {
                    Focus::Tableau(col, (row + 1).min(self.max_tableau_row(col)))
                }
            }
        };
        self.clamp_cursor();
    }

    pub fn undo(&mut self) -> bool {
        self.clear_reset_pending();
        if let Some(snapshot) = self.undo_stack.pop() {
            self.seed = snapshot.seed;
            self.stock = snapshot.stock;
            self.foundations = snapshot.foundations;
            self.tableau = snapshot.tableau;
            self.is_game_over = snapshot.is_game_over;
            self.selection = None;
            self.store_active_snapshot();
            self.save_async();
            true
        } else {
            false
        }
    }

    pub fn activate(&mut self) -> bool {
        self.clear_reset_pending();
        if matches!(self.cursor, Focus::Stock) {
            return self.deal_row();
        }

        if self.is_game_over {
            return false;
        }

        if let Some(selection) = self.selection {
            if self.selection_matches_focus(selection) {
                self.selection = None;
                return true;
            }
            if let Focus::Tableau(col, _) = self.cursor {
                self.push_undo();
                if self.try_move_to_tableau(selection, col) {
                    self.selection = None;
                    self.after_mutation();
                    return true;
                }
                self.undo_stack.pop();
            }
            return false;
        }

        if let Some(selection) = self.selection_from_focus() {
            self.selection = Some(selection);
            true
        } else {
            false
        }
    }

    /// Lay one card face-up on every column. Refused while a column is
    /// empty, which is Spider's one real rule about the stock: a free column
    /// is the game's scarcest resource and the deal would bury it.
    pub fn deal_row(&mut self) -> bool {
        self.clear_reset_pending();
        if self.is_game_over || self.stock.len() < COLUMNS {
            return false;
        }
        if self.tableau.iter().any(Vec::is_empty) {
            return false;
        }
        self.selection = None;
        self.push_undo();
        for col in 0..COLUMNS {
            if let Some(card) = self.stock.pop() {
                self.tableau[col].push(TableauCard {
                    card,
                    face_up: true,
                });
            }
        }
        self.after_mutation();
        true
    }

    /// Send the picked-up run to a column that will take it. A card that
    /// lands on its own suit is worth more than one that lands on a stranger,
    /// and an empty column is the last resort: it is the only thing in Spider
    /// you cannot get back.
    pub fn auto_move(&mut self) -> bool {
        self.clear_reset_pending();
        if self.is_game_over {
            return false;
        }
        let Some(selection) = self.selection.or_else(|| self.selection_from_focus()) else {
            return false;
        };
        let Some(target) = self.best_landing(selection) else {
            return false;
        };

        self.push_undo();
        if self.try_move_to_tableau(selection, target) {
            self.selection = None;
            self.after_mutation();
            return true;
        }
        self.undo_stack.pop();
        false
    }

    /// Where `auto_move` would send a run: a same-suit landing first, then
    /// any rank match, then an empty column.
    fn best_landing(&self, selection: Selection) -> Option<usize> {
        let cards = self.peek_selection(selection)?;
        let moving = *cards.first()?;
        let mut rank_match = None;
        let mut empty = None;
        for col in 0..COLUMNS {
            if col == selection.col {
                continue;
            }
            match self.tableau[col].last() {
                Some(top) if !moving.can_stack_on(top.card) => {}
                Some(top) if top.card.suit == moving.suit => return Some(col),
                Some(_) => rank_match = rank_match.or(Some(col)),
                None => empty = empty.or(Some(col)),
            }
        }
        rank_match.or(empty)
    }

    /// Arm or confirm a destructive reset. Returns `true` only when the same
    /// `kind` was already armed (the confirming second press); a press for a
    /// different kind re-arms for that kind instead of firing.
    pub fn request_reset(&mut self, kind: ResetKind) -> bool {
        if self.reset_pending == Some(kind) {
            self.reset_pending = None;
            return true;
        }
        self.reset_pending = Some(kind);
        false
    }

    pub fn clear_reset_pending(&mut self) {
        self.reset_pending = None;
    }

    /// Cards banked in the foundations, out of the whole pack.
    pub fn score(&self) -> usize {
        self.foundations.iter().map(Vec::len).sum()
    }

    /// Completed runs, the thing a Spider board is actually counted in.
    pub fn runs_complete(&self) -> usize {
        self.foundations
            .iter()
            .filter(|pile| !pile.is_empty())
            .count()
    }

    /// The suit of each completed run, in the order they were collected.
    pub fn completed_suits(&self) -> Vec<Suit> {
        self.foundations
            .iter()
            .filter_map(|pile| pile.first().map(|card| card.suit))
            .collect()
    }

    pub fn cursor_label(&self) -> String {
        match self.cursor {
            Focus::Stock => "stock".to_string(),
            Focus::Tableau(col, row) => format!("tableau {}:{}", col + 1, row + 1),
        }
    }

    pub fn selection_label(&self) -> String {
        match self.selection {
            Some(Selection { col, row }) => {
                let len = self
                    .peek_selection(Selection { col, row })
                    .map_or(0, |cards| cards.len());
                format!("{} from {}:{}", len, col + 1, row + 1)
            }
            None => "none".to_string(),
        }
    }

    pub fn card_text(card: Card) -> String {
        card.label()
    }

    pub fn visible_tableau_card(&self, col: usize, row: usize) -> Option<TableauCard> {
        self.tableau
            .get(col)
            .and_then(|pile| pile.get(row))
            .copied()
    }

    pub fn max_tableau_height(&self) -> usize {
        self.tableau.iter().map(Vec::len).max().unwrap_or(0).max(1)
    }

    /// True while the card at `col:row` is part of the run that would lift
    /// from the picked-up card: the renderer highlights the whole run, not
    /// just the card the cursor sat on.
    pub fn is_in_selection(&self, col: usize, row: usize) -> bool {
        matches!(self.selection, Some(selection) if selection.col == col && row >= selection.row)
    }

    fn selection_from_focus(&self) -> Option<Selection> {
        let Focus::Tableau(col, row) = self.cursor else {
            return None;
        };
        let pile = self.tableau.get(col)?;
        if pile.is_empty() {
            return None;
        }
        // A face-down card, or one inside a broken run, means "take the
        // longest run that does lift from here down", so a click anywhere in
        // a column picks up something rather than nothing.
        let start = (row..pile.len()).find(|start| self.liftable(col, *start))?;
        Some(Selection { col, row: start })
    }

    fn selection_matches_focus(&self, selection: Selection) -> bool {
        matches!(self.cursor, Focus::Tableau(col, row) if col == selection.col && row == selection.row)
    }

    /// A run lifts when every card from `row` down is face up and each one
    /// is the next rank down in the same suit.
    fn liftable(&self, col: usize, row: usize) -> bool {
        let Some(pile) = self.tableau.get(col) else {
            return false;
        };
        let Some(slice) = pile.get(row..) else {
            return false;
        };
        if slice.is_empty() || slice.iter().any(|entry| !entry.face_up) {
            return false;
        }
        slice.windows(2).all(|pair| {
            pair[1].card.suit == pair[0].card.suit && pair[1].card.rank + 1 == pair[0].card.rank
        })
    }

    fn try_move_to_tableau(&mut self, selection: Selection, target_col: usize) -> bool {
        if selection.col == target_col {
            return false;
        }
        let Some(cards) = self.peek_selection(selection) else {
            return false;
        };
        let Some(moving_first) = cards.first().copied() else {
            return false;
        };

        let can_place = match self.tableau[target_col].last() {
            Some(top) => moving_first.can_stack_on(top.card),
            None => true,
        };
        if !can_place {
            return false;
        }

        let moved = self.remove_selection(selection);
        if moved.is_empty() {
            return false;
        }
        self.tableau[target_col].extend(moved.into_iter().map(|card| TableauCard {
            card,
            face_up: true,
        }));
        true
    }

    fn peek_selection(&self, selection: Selection) -> Option<Vec<Card>> {
        if !self.liftable(selection.col, selection.row) {
            return None;
        }
        let slice = self.tableau.get(selection.col)?.get(selection.row..)?;
        Some(slice.iter().map(|entry| entry.card).collect())
    }

    fn remove_selection(&mut self, selection: Selection) -> Vec<Card> {
        let moved = self.tableau[selection.col].split_off(selection.row);
        self.reveal_tableau_top(selection.col);
        moved.into_iter().map(|entry| entry.card).collect()
    }

    fn reveal_tableau_top(&mut self, col: usize) {
        if let Some(last) = self.tableau[col].last_mut()
            && !last.face_up
        {
            last.face_up = true;
        }
    }

    /// Take every finished king-to-ace run off the table. A run completes
    /// itself the moment it forms, so this runs after every mutation rather
    /// than on a key of its own.
    fn collect_completed_runs(&mut self) -> bool {
        let mut collected = false;
        for col in 0..COLUMNS {
            while let Some(start) = self.completed_run_start(col) {
                let run: Vec<Card> = self.tableau[col]
                    .split_off(start)
                    .into_iter()
                    .map(|entry| entry.card)
                    .collect();
                let Some(slot) = self.foundations.iter().position(Vec::is_empty) else {
                    // Nine runs cannot exist: the pack holds eight. Put the
                    // cards back rather than drop them if it ever does.
                    self.tableau[col].extend(run.into_iter().map(|card| TableauCard {
                        card,
                        face_up: true,
                    }));
                    break;
                };
                self.foundations[slot] = run;
                self.reveal_tableau_top(col);
                collected = true;
            }
        }
        collected
    }

    /// Where a finished run starts in a column, if one is sitting on the end.
    fn completed_run_start(&self, col: usize) -> Option<usize> {
        let pile = self.tableau.get(col)?;
        let start = pile.len().checked_sub(RUN_LEN)?;
        (pile[pile.len() - 1].card.rank == 1
            && pile[start].card.rank == RUN_LEN as u8
            && self.liftable(col, start))
        .then_some(start)
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(self.current_snapshot());
    }

    fn after_mutation(&mut self) {
        self.collect_completed_runs();
        self.check_for_win();
        self.store_active_snapshot();
        self.save_async();
    }

    /// Tell the dashboard this board ended.
    fn record_finish(&self, finish: ArcadeFinish) {
        let mode = match self.mode {
            Mode::Daily => ArcadeMode::Daily,
            Mode::Personal => ArcadeMode::Personal,
        };
        let difficulty = DIFFICULTY_METRICS[self.selected_difficulty];
        self.svc.record_finish(mode, difficulty, finish);
    }

    fn check_for_win(&mut self) {
        if self.runs_complete() != FOUNDATIONS {
            return;
        }
        // The winning move can be undone and replayed, so this fires again on
        // an already-won board; only the first crossing counts as a finish.
        if !self.finish_recorded {
            self.finish_recorded = true;
            self.record_finish(ArcadeFinish::Won);
        }
        self.is_game_over = true;
        if self.mode == Mode::Daily {
            self.svc.record_win_task(
                self.user_id,
                self.difficulty_key().to_string(),
                self.daily_date,
                self.score() as i32,
            );
        }
    }

    fn replace_mode_snapshot_for_selected_difficulty(&mut self, snapshot: Snapshot) {
        match self.mode {
            Mode::Daily => {
                self.daily_snapshots
                    .insert(self.difficulty_key().to_string(), snapshot);
            }
            Mode::Personal => {
                self.personal_snapshots
                    .insert(self.difficulty_key().to_string(), snapshot);
            }
        }
    }

    fn store_active_snapshot(&mut self) {
        self.replace_mode_snapshot_for_selected_difficulty(self.current_snapshot());
    }

    fn current_snapshot(&self) -> Snapshot {
        Snapshot {
            seed: self.seed,
            stock: self.stock.clone(),
            foundations: self.foundations.clone(),
            tableau: self.tableau.clone(),
            is_game_over: self.is_game_over,
        }
    }

    fn load_mode_snapshot_for_selected_difficulty(&mut self) {
        let key = self.difficulty_key();
        let snapshot = match self.mode {
            Mode::Daily => self.daily_snapshots.get(key).cloned(),
            Mode::Personal => self.personal_snapshots.get(key).cloned(),
        }
        .unwrap_or_else(|| {
            let snapshot = if self.mode == Mode::Daily {
                snapshot_from_seed(self.svc.get_daily_seed(key), key)
            } else {
                snapshot_from_seed(random_seed(), key)
            };
            if self.mode == Mode::Daily {
                self.daily_snapshots
                    .insert(key.to_string(), snapshot.clone());
            } else {
                self.personal_snapshots
                    .insert(key.to_string(), snapshot.clone());
            }
            snapshot
        });
        self.apply_snapshot(snapshot);
    }

    fn apply_snapshot(&mut self, snapshot: Snapshot) {
        self.seed = snapshot.seed;
        self.stock = snapshot.stock;
        self.foundations = snapshot.foundations;
        self.tableau = snapshot.tableau;
        self.is_game_over = snapshot.is_game_over;
        self.finish_recorded = snapshot.is_game_over;
        self.cursor = Focus::Stock;
        self.selection = None;
        self.scroll_offset = 0;
        self.undo_stack.clear();
        self.clamp_cursor();
    }

    fn save_async(&self) {
        self.svc.save_game_task(GameParams {
            user_id: self.user_id,
            mode: self.mode.as_str().to_string(),
            difficulty_key: self.difficulty_key().to_string(),
            // The loaded deal's own date, not the wall clock: past UTC
            // midnight the two disagree until the rollover lands, and a stale
            // deal must save as its own (then ignored) day.
            puzzle_date: puzzle_date_for_mode(self.mode, self.daily_date),
            puzzle_seed: self.seed as i64,
            stock: serde_json::to_value(&self.stock).unwrap_or_default(),
            foundations: serde_json::to_value(&self.foundations).unwrap_or_default(),
            tableau: serde_json::to_value(&self.tableau).unwrap_or_default(),
            is_game_over: self.is_game_over,
            score: self.score() as i32,
        });
    }

    fn clamp_cursor(&mut self) {
        if let Focus::Tableau(col, row) = self.cursor {
            self.cursor = Focus::Tableau(col, row.min(self.max_tableau_row(col)));
        }
    }

    fn max_tableau_row(&self, col: usize) -> usize {
        self.tableau
            .get(col)
            .map_or(0, |pile| pile.len().saturating_sub(1))
    }
}

fn snapshot_from_game(game: &Game) -> Snapshot {
    Snapshot {
        seed: game.puzzle_seed as u64,
        stock: serde_json::from_value(game.stock.clone()).unwrap_or_default(),
        foundations: serde_json::from_value(game.foundations.clone())
            .unwrap_or_else(|_| array::from_fn(|_| Vec::new())),
        tableau: serde_json::from_value(game.tableau.clone())
            .unwrap_or_else(|_| array::from_fn(|_| Vec::new())),
        is_game_over: game.is_game_over,
    }
}

pub(crate) fn snapshot_from_seed(seed: u64, difficulty_key: &str) -> Snapshot {
    let mut deck = deck(difficulty_key);
    shuffle(&mut deck, seed);

    let mut tableau: [Vec<TableauCard>; COLUMNS] = array::from_fn(|_| Vec::new());
    let mut cursor = 0;
    for (col, pile) in tableau.iter_mut().enumerate() {
        let height = if col < DEEP_COLUMNS { 6 } else { 5 };
        for row in 0..height {
            pile.push(TableauCard {
                card: deck[cursor],
                face_up: row == height - 1,
            });
            cursor += 1;
        }
    }
    debug_assert_eq!(cursor, DEALT);

    Snapshot {
        seed,
        stock: deck[DEALT..].to_vec(),
        foundations: array::from_fn(|_| Vec::new()),
        tableau,
        is_game_over: false,
    }
}

/// Two packs' worth of cards drawn from the board's suits: four copies of
/// each rank on a two-suit board, two on a four-suit one.
fn deck(difficulty_key: &str) -> Vec<Card> {
    let suits = suits_for(difficulty_key);
    let copies = DECK_SIZE / (RUN_LEN * suits.len());
    let mut cards = Vec::with_capacity(DECK_SIZE);
    for _ in 0..copies {
        for &suit in suits {
            for rank in 1..=RUN_LEN as u8 {
                cards.push(Card { suit, rank });
            }
        }
    }
    cards
}

fn shuffle(deck: &mut [Card], seed: u64) {
    let mut state = seed;
    for idx in (1..deck.len()).rev() {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let swap_idx = (state as usize) % (idx + 1);
        deck.swap(idx, swap_idx);
    }
}

fn random_seed() -> u64 {
    OsRng.next_u64()
}

fn puzzle_date_for_mode(mode: Mode, today: NaiveDate) -> Option<NaiveDate> {
    match mode {
        Mode::Daily => Some(today),
        Mode::Personal => None,
    }
}

fn snapshot_is_fresh_deal(snapshot: &Snapshot, difficulty_key: &str) -> bool {
    let fresh = snapshot_from_seed(snapshot.seed, difficulty_key);
    snapshot.stock == fresh.stock
        && snapshot.foundations == fresh.foundations
        && snapshot.tableau == fresh.tableau
}

fn is_current_daily_game(saved_date: Option<NaiveDate>, today: NaiveDate) -> bool {
    saved_date == Some(today)
}

pub fn to_playing_card(card: Card) -> PlayingCard {
    PlayingCard {
        suit: match card.suit {
            Suit::Hearts => CardSuit::Hearts,
            Suit::Diamonds => CardSuit::Diamonds,
            Suit::Clubs => CardSuit::Clubs,
            Suit::Spades => CardSuit::Spades,
        },
        rank: match card.rank {
            1 => CardRank::Ace,
            11 => CardRank::Jack,
            12 => CardRank::Queen,
            13 => CardRank::King,
            n => CardRank::Number(n),
        },
    }
}

#[cfg(test)]
#[path = "state_test.rs"]
pub(crate) mod state_test;
