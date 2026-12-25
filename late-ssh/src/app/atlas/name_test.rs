use super::name::{BadName, SITE_NAME_MAX, SiteName};

#[test]
fn a_name_is_trimmed_fits_the_plate_and_can_be_drawn() {
    let parsed = |typed: &str| SiteName::parse(typed).map(|name| name.as_str().to_string());
    assert_eq!(parsed("  Old Lantern 7 "), Ok("Old Lantern 7".to_string()));
    assert_eq!(parsed("   "), Err(BadName::Empty));
    assert_eq!(
        parsed(&"a".repeat(SITE_NAME_MAX)),
        Ok("a".repeat(SITE_NAME_MAX))
    );
    assert_eq!(
        parsed(&"a".repeat(SITE_NAME_MAX + 1)),
        Err(BadName::TooLong)
    );
    // Wide characters take two columns each.
    assert_eq!(
        parsed(&"灯".repeat(SITE_NAME_MAX / 2 + 1)),
        Err(BadName::TooLong)
    );
    assert_eq!(parsed("red\u{1b}[31m"), Err(BadName::Unprintable));
    assert_eq!(parsed("two\nlines"), Err(BadName::Unprintable));
    assert_eq!(parsed("a\u{202e}b"), Err(BadName::Unprintable));
}
