//! The name a finder gives a site. A [`SiteName`] is one that fits the
//! plate and can be drawn: whoever holds one need not look again.

use super::world::SUGGESTED_NAME_MAX;
use crate::app::common::text_layout;

/// The columns a name may take: a typed one has the room a suggested one
/// does.
pub const SITE_NAME_MAX: usize = SUGGESTED_NAME_MAX;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SiteName(String);

/// Why what was typed is not a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadName {
    Empty,
    /// Wider than [`SITE_NAME_MAX`] columns.
    TooLong,
    /// A control character, or one that takes no room on screen.
    Unprintable,
}

impl SiteName {
    /// What the finder typed, without the space around it.
    pub fn parse(typed: &str) -> Result<SiteName, BadName> {
        let name = typed.trim();
        if name.is_empty() {
            return Err(BadName::Empty);
        }
        if name
            .chars()
            .any(|ch| ch.is_control() || text_layout::char_width(ch) == 0)
        {
            return Err(BadName::Unprintable);
        }
        if text_layout::width(name) > SITE_NAME_MAX {
            return Err(BadName::TooLong);
        }
        Ok(SiteName(name.to_string()))
    }

    /// One the service stored, which it only does with a parsed one.
    pub(super) fn stored(name: String) -> SiteName {
        SiteName(name)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}
