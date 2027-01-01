//! A panel's worth of words, before anybody knows how wide it is. The rules
//! of a page write these and the drawing lays them out, so what a page says
//! can be read in a test without a screen.

use super::words::{Said, Tone, said};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Row {
    Head(String),
    /// Something at the left, and what belongs to it at the right.
    Pair(Said, Said),
    /// As many lines as it takes.
    Say(Said),
    Gap,
}

pub(super) fn head(words: impl Into<String>) -> Row {
    Row::Head(words.into())
}

pub(super) fn say(tone: Tone, words: impl Into<String>) -> Row {
    Row::Say(said(tone, words))
}

pub(super) fn pair(left: impl Into<String>, right: impl Into<String>) -> Row {
    Row::Pair(said(Tone::Plain, left), said(Tone::Faint, right))
}
