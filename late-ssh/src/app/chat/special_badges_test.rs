use crate::app::common::text_layout;

use super::{ARTIST, DEVELOPER, DJ, MODERATOR, special_badges};

#[test]
fn badges_use_emoji_width_glyphs() {
    for badge in [MODERATOR, ARTIST, DEVELOPER, DJ] {
        assert_eq!(text_layout::width(badge), 2);
    }
}

#[test]
fn mevanlc_has_mod_and_developer() {
    assert_eq!(special_badges("mevanlc"), &[MODERATOR, DEVELOPER]);
}

#[test]
fn kirii_variants_have_mod_and_artist() {
    assert_eq!(special_badges("kirii.md"), &[MODERATOR, ARTIST]);
    assert_eq!(special_badges("kirii.exe"), &[MODERATOR, ARTIST]);
}

#[test]
fn ricott1_has_developer() {
    assert_eq!(special_badges("ricott1"), &[DEVELOPER]);
}

#[test]
fn odd_has_mod_and_developer() {
    assert_eq!(special_badges("odd"), &[MODERATOR, DEVELOPER]);
}

#[test]
fn tasmania_has_mod_and_developer() {
    assert_eq!(special_badges("Tasmania"), &[MODERATOR, DEVELOPER]);
}

#[test]
fn fellshard_has_dj() {
    assert_eq!(special_badges("fellshard"), &[DJ]);
}

#[test]
fn spoon_has_mod_and_artist() {
    assert_eq!(special_badges("spoon"), &[MODERATOR, ARTIST]);
}

#[test]
fn case_insensitive() {
    assert_eq!(special_badges("MEVANLC"), special_badges("mevanlc"));
}

#[test]
fn mat_is_not_listed() {
    assert!(special_badges("mat").is_empty());
}

#[test]
fn unknown_usernames_have_no_badges() {
    assert!(special_badges("randomuser").is_empty());
    assert!(special_badges("").is_empty());
}
