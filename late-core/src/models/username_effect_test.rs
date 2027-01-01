use super::*;

fn all_effects() -> Vec<UsernameEffect> {
    let mut effects: Vec<UsernameEffect> = GlowColor::ALL
        .into_iter()
        .map(UsernameEffect::Glow)
        .collect();
    effects.extend(GradientPair::ALL.into_iter().map(UsernameEffect::Gradient));
    effects.push(UsernameEffect::Gradient(GradientPair::Custom {
        start: [10, 20, 30],
        end: [200, 100, 50],
    }));
    effects.push(UsernameEffect::Shimmer);
    effects
}

#[test]
fn glow_and_gradient_slugs_round_trip() {
    for color in GlowColor::ALL {
        assert_eq!(GlowColor::parse_slug(color.slug()), Some(color));
    }
    for pair in GradientPair::ALL {
        assert_eq!(GradientPair::parse_slug(pair.slug()), Some(pair));
    }
    assert_eq!(GlowColor::parse_slug("mauve"), None);
    assert_eq!(GradientPair::parse_slug("void"), None);
}

#[test]
fn payload_round_trips_for_every_effect() {
    for effect in all_effects() {
        let payload = effect.to_payload();
        assert_eq!(UsernameEffect::from_payload(&payload), Some(effect));
        assert_eq!(
            payload.get("variant").and_then(Value::as_str),
            Some(effect.variant_key())
        );
    }
}

#[test]
fn from_payload_rejects_unknown_or_incomplete() {
    assert_eq!(
        UsernameEffect::from_payload(&json!({"variant": "sparkle"})),
        None
    );
    assert_eq!(
        UsernameEffect::from_payload(&json!({"variant": "glow", "color": "mauve"})),
        None
    );
    assert_eq!(
        UsernameEffect::from_payload(&json!({"variant": "glow"})),
        None
    );
    assert_eq!(UsernameEffect::from_payload(&json!({})), None);
}

#[test]
fn custom_gradient_payload_round_trips_and_rejects_malformed_hex() {
    let effect = UsernameEffect::Gradient(GradientPair::Custom {
        start: [18, 52, 86],
        end: [255, 0, 170],
    });
    let payload = effect.to_payload();
    assert_eq!(payload["variant"], "gradient");
    assert_eq!(payload["color"], "custom");
    assert_eq!(payload["start"], "#123456");
    assert_eq!(payload["end"], "#ff00aa");
    assert_eq!(UsernameEffect::from_payload(&payload), Some(effect));
    assert_eq!(effect.variant_key(), "gradient");
    assert_eq!(effect.slug(), "gradient:custom:#123456:#ff00aa");

    for (start, end) in [
        ("123456", "#ff00aa"),
        ("#12345", "#ff00aa"),
        ("#12345g", "#ff00aa"),
        ("#123456", ""),
        ("#123456", "#ff00"),
    ] {
        assert_eq!(
            UsernameEffect::from_payload(&json!({
                "variant": "gradient",
                "color": "custom",
                "start": start,
                "end": end,
            })),
            None,
            "must reject start={start:?} end={end:?}"
        );
    }
    assert_eq!(
        UsernameEffect::from_payload(&json!({
            "variant": "gradient",
            "color": "custom",
            "start": "#123456",
        })),
        None
    );
    assert_eq!(parse_hex_color("#AbCdEf"), Some([0xab, 0xcd, 0xef]));
    assert_eq!(parse_hex_color("abcdef"), None);
}

#[test]
fn slugs_are_unique_across_all_effects() {
    let mut seen = std::collections::HashSet::new();
    for effect in all_effects() {
        assert!(
            seen.insert(effect.slug()),
            "duplicate slug {}",
            effect.slug()
        );
    }
}
