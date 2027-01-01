use std::collections::HashSet;

use late_core::models::bulletin::BulletinKind;

use super::Headline;

/// The label is a metric's: two headlines sharing one would be counted as
/// one, and a label that moves breaks the dashboards reading it.
#[test]
fn every_headline_has_its_own_metric_label() {
    let all = [
        (Headline::PotDrawn, "pot_drawn"),
        (Headline::PotClosing, "pot_closing"),
        (Headline::ReferralRewarded, "referral_rewarded"),
        (Headline::WentLive, "went_live"),
        (Headline::EventStarting, "event_starting"),
        (Headline::RealmSeasonOpened, "realm_season_opened"),
        (Headline::FieldCleared, "field_cleared"),
        (Headline::FieldOpened, "field_opened"),
        (Headline::RoguelikeWin, "roguelike_win"),
        (Headline::FeaturedProject, "featured_project"),
        (Headline::AwardRoll, "award_roll"),
        (Headline::VoteCall, "vote_call"),
    ];
    for (headline, label) in all {
        assert_eq!(headline.label(), label);
    }
    let labels: HashSet<&str> = all.iter().map(|(_, label)| *label).collect();
    assert_eq!(labels.len(), all.len());
}

/// The bulletin lists what is still news hours later, each under its own
/// kind, and leaves out the pot, the Realm's muster and the calls to act
/// now.
#[test]
fn the_bulletin_lists_the_news_and_leaves_out_the_calls_to_act_now() {
    let all = [
        (Headline::PotDrawn, None),
        (Headline::PotClosing, None),
        (
            Headline::ReferralRewarded,
            Some(BulletinKind::ReferralRewarded),
        ),
        (Headline::WentLive, None),
        (Headline::EventStarting, None),
        (Headline::RealmSeasonOpened, None),
        (Headline::FieldCleared, Some(BulletinKind::FieldCleared)),
        (Headline::FieldOpened, Some(BulletinKind::FieldOpened)),
        (Headline::RoguelikeWin, Some(BulletinKind::RoguelikeWin)),
        (
            Headline::FeaturedProject,
            Some(BulletinKind::FeaturedProject),
        ),
        (Headline::AwardRoll, Some(BulletinKind::AwardRoll)),
        (Headline::VoteCall, Some(BulletinKind::VoteCall)),
    ];
    for (headline, listed) in all {
        assert_eq!(headline.bulletin(), listed, "{headline:?}");
    }
    let listed: Vec<BulletinKind> = all.iter().filter_map(|(_, kind)| *kind).collect();
    assert_eq!(
        listed
            .iter()
            .map(|kind| kind.as_str())
            .collect::<HashSet<_>>()
            .len(),
        listed.len(),
        "no two headlines share a bulletin kind"
    );
}
