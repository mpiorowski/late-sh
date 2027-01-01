//! What somebody with a browser and no account sees of the atlas.

use axum::{
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use chrono::{DateTime, Duration, Utc};
use late_core::{
    db::DbConfig,
    models::{
        atlas::AtlasWorld,
        atlas_public::{
            AtlasInk, AtlasPublic, AtlasPublicBearings, AtlasPublicCell, AtlasPublicFind,
            AtlasPublicFront, AtlasPublicLine, AtlasPublicMark, AtlasPublicOutpost,
            AtlasPublicOutpostState, AtlasPublicPhase, AtlasPublicPicture, AtlasPublicPlace,
            AtlasPublicShips, AtlasPublicSiege, AtlasPublicSignal, AtlasPublicSite,
            AtlasPublicSnapshot, AtlasPublicStroke, AtlasPublicVoice, AtlasPublicVoiceState,
        },
    },
    test_utils::{TestDb, test_db},
};
use tower::ServiceExt;

use super::left;

fn router(test: &TestDb) -> axum::Router {
    crate::app(crate::AppState {
        config: crate::config::Config {
            env: crate::config::Env::Dev,
            port: 0,
            ssh_internal_url: "http://127.0.0.1:9".into(),
            audio_base_url: "http://127.0.0.1:9".into(),
            public_base_url: "http://late.test".into(),
            db: DbConfig::default(),
        },
        db: test.db.clone(),
        http_client: reqwest::Client::new(),
    })
}

async fn get(router: &axum::Router, uri: &str) -> (StatusCode, String) {
    let request = Request::builder().uri(uri).body(Body::empty()).unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

/// What is read off a page: no style, no tags, an entity as its character.
fn read(html: &str) -> String {
    let body = &html[html.find("<h1").expect("a heading")..];
    let mut text = String::new();
    let mut is_tag = false;
    for ch in body.chars() {
        match ch {
            '<' => is_tag = true,
            '>' => is_tag = false,
            ch if !is_tag => text.push(ch),
            _ => {}
        }
    }
    let text = text
        .replace("&#60;", "<")
        .replace("&#62;", ">")
        .replace("&#38;", "&");
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    lines.collect::<Vec<_>>().join("\n")
}

const fn place(x: u8, y: u8) -> AtlasPublicPlace {
    AtlasPublicPlace { x, y }
}

fn find(at: AtlasPublicPlace, name: &str, finder: Option<&str>) -> AtlasPublicFind {
    AtlasPublicFind {
        site: AtlasPublicSite { at, slot: 0 },
        name: name.into(),
        kind: "ice world".into(),
        rarity: "common".into(),
        reading: 41,
        finder: finder.map(str::to_string),
        found_at: "2026-03-14T20:15:00Z".parse().unwrap(),
    }
}

/// A corner of a map a few days on.
fn snapshot(now: DateTime<Utc>) -> AtlasPublicSnapshot {
    let lit = |stands| AtlasPublicCell::Lit {
        glow: Some(AtlasInk(44, 66, 140)),
        stands,
    };
    AtlasPublicSnapshot {
        opened_at: "2026-03-10T12:00:00Z".parse().unwrap(),
        phase: AtlasPublicPhase::Open,
        rows: vec![
            vec![
                AtlasPublicCell::Deep,
                AtlasPublicCell::Dark,
                lit(None),
                lit(Some(AtlasPublicMark::Besieged)),
            ],
            vec![
                AtlasPublicCell::Dark,
                AtlasPublicCell::Dark,
                AtlasPublicCell::Lit {
                    glow: None,
                    stands: Some(AtlasPublicMark::Home),
                },
                lit(None),
            ],
        ],
        front: AtlasPublicFront::default(),
        bearings: None,
        finds: vec![
            find(place(2, 0), "Rock & <b>Roll</b>", Some("ida")),
            find(place(3, 1), "Cold Harbor", None),
        ],
        unnamed: 2,
        outposts: vec![
            AtlasPublicOutpost {
                at: place(3, 0),
                state: AtlasPublicOutpostState::Standing {
                    level: "yard".into(),
                },
                built_by: vec!["ida".into(), "tomek".into()],
                held_by: Vec::new(),
            },
            AtlasPublicOutpost {
                at: place(3, 1),
                state: AtlasPublicOutpostState::Rising {
                    paid: 30,
                    to_go: 90,
                },
                built_by: vec!["tomek".into()],
                held_by: Vec::new(),
            },
        ],
        sieges: vec![AtlasPublicSiege {
            at: place(3, 0),
            won: 1,
            needs: 4,
            closes_at: now + Duration::hours(30) + Duration::seconds(30),
        }],
        signal: AtlasPublicSignal::Singing {
            voices: vec![AtlasPublicVoice {
                name: "the hum".into(),
                state: AtlasPublicVoiceState::Sings { won: 2, needs: 3 },
            }],
        },
        ships: AtlasPublicShips {
            by_hand: 1,
            alone: 3,
            adrift: 0,
        },
        log: vec![AtlasPublicLine {
            at: "2026-03-14T20:15:00Z".parse().unwrap(),
            words: "ida lit 2,0 and found an ice world.".into(),
        }],
    }
}

async fn hang(test: &TestDb, snapshot: &AtlasPublicSnapshot) {
    let mut client = test.db.get().await.unwrap();
    let tx = client.transaction().await.unwrap();
    let world = AtlasWorld::raise_in_tx(&tx, 7, snapshot.opened_at)
        .await
        .unwrap();
    let picture = AtlasPublicPicture {
        lines: vec![vec![
            AtlasPublicStroke {
                ink: AtlasInk(255, 0, 80),
                text: "⣿⣿ ".into(),
            },
            AtlasPublicStroke {
                ink: AtlasInk(9, 9, 9),
                text: "'".into(),
            },
        ]],
    };
    for find in &snapshot.finds {
        picture.store(&*tx, world.id, find.site).await.unwrap();
    }
    AtlasPublic::store_if_changed(&*tx, world.id, snapshot, snapshot.opened_at)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

#[tokio::test]
async fn the_map_is_read_as_it_stands() {
    let test = test_db().await;
    hang(&test, &snapshot(Utc::now())).await;

    let (status, html) = get(&router(&test), "/atlas").await;

    assert_eq!(status, StatusCode::OK);
    let text = read(&html);
    for expected in [
        "4 of 8 sectors lit",
        "2 places named",
        "1 ship out with a captain aboard",
        "3 ships flying on their own",
        "░ ·  *▲!\n· · ⌂  *",
        "the hum 2 of 3 wins",
        "the dark is at outpost 3,0, 1d 6h left",
        "1 of 4 wins",
        "outpost 3,0 yard",
        "built by ida, tomek",
        "being built, 30 of 120 salvage",
        "Rock & <b>Roll</b>\nice world at 2,0, by ida",
        "Cold Harbor\nice world at 3,1, by someone",
        "2 more were found and have no name yet.",
        "14 Mar 20:15ida lit 2,0 and found an ice world.",
    ] {
        assert!(text.contains(expected), "no {expected:?} in\n{text}");
    }
    assert!(!text.contains("out of fuel"));
    assert!(html.contains(r#"href="/atlas/1/2-0-0""#));
}

/// A sector the dark is on is still lit, one it took is dark, and both show;
/// a name the dark took is still a link.
#[tokio::test]
async fn the_front_is_on_the_map_and_in_words() {
    let test = test_db().await;
    let mut snapshot = snapshot(Utc::now());
    snapshot.rows[0][1] = AtlasPublicCell::Lit {
        glow: None,
        stands: None,
    };
    snapshot.rows[0][2] = AtlasPublicCell::Dark;
    snapshot.front = AtlasPublicFront {
        dim: vec![place(1, 0)],
        taken: vec![place(2, 0)],
    };
    hang(&test, &snapshot).await;

    let (_, html) = get(&router(&test), "/atlas").await;

    let text = read(&html);
    for expected in [
        "4 of 8 sectors lit",
        "░ ◐ ∅*▲!\n",
        "The dark is on 1 sector.",
        "no base shelters",
        "It has 1 sector that was lit before.",
    ] {
        assert!(text.contains(expected), "no {expected:?} in\n{text}");
    }
    assert!(html.contains(r#"<a class="sector taken" href="/atlas/1/2-0-0""#));
}

/// A count of nothing is a riddle, and so is one in an atlas that is over.
#[tokio::test]
async fn the_bearings_are_counted_from_the_first_to_the_fix() {
    let now = Utc::now();
    let finished = AtlasPublicPhase::Finished {
        at: now,
        next_at: now + Duration::days(3),
    };
    let taking = |taken| AtlasPublicBearings::Taking { taken, of: 50 };
    let count = "17 of 50 bearings taken.";
    let fix = "The house has its fix on the source.";
    for (phase, bearings, said) in [
        (AtlasPublicPhase::Open, taking(0), None),
        (AtlasPublicPhase::Open, taking(17), Some(count)),
        (AtlasPublicPhase::Open, AtlasPublicBearings::Fix, Some(fix)),
        (finished, AtlasPublicBearings::Fix, None),
    ] {
        let test = test_db().await;
        let mut snapshot = snapshot(now);
        snapshot.phase = phase;
        snapshot.bearings = Some(bearings);
        hang(&test, &snapshot).await;

        let (_, html) = get(&router(&test), "/atlas").await;

        let text = read(&html);
        for words in [count, fix] {
            assert_eq!(text.contains(words), said == Some(words), "{words}\n{text}");
        }
        assert!(!text.contains("0 of 50"), "{text}");
    }
}

/// With nothing dim there is no sentence before it that names the dark.
#[tokio::test]
async fn ground_the_dark_only_kept_is_told_of_by_name() {
    let test = test_db().await;
    let mut snapshot = snapshot(Utc::now());
    snapshot.rows[0][2] = AtlasPublicCell::Dark;
    snapshot.front = AtlasPublicFront {
        dim: Vec::new(),
        taken: vec![place(2, 0)],
    };
    hang(&test, &snapshot).await;

    let (_, html) = get(&router(&test), "/atlas").await;

    let text = read(&html);
    let said = "The dark has 1 sector that was lit before.";
    assert!(text.contains(said), "no {said:?} in\n{text}");
}

#[tokio::test]
async fn a_find_has_a_page_a_link_unfurls() {
    let test = test_db().await;
    hang(&test, &snapshot(Utc::now())).await;
    let router = router(&test);

    let (status, html) = get(&router, "/atlas/1/2-0-0").await;
    assert_eq!(status, StatusCode::OK);
    let text = read(&html);
    for expected in [
        "Rock & <b>Roll</b>",
        "ice world, common",
        "found by ida on 14 March 2026",
        "sector 2,0, signal 41 of 100",
    ] {
        assert!(text.contains(expected), "no {expected:?} in\n{text}");
    }
    assert!(html.contains(r#"<span style="color:#ff0050">⣿</span>"#));
    for expected in [
        r#"<meta property="og:title" content="Rock &#38; &#60;b&#62;Roll&#60;/b&#62;, found by ida">"#,
        r#"<meta property="og:url" content="http://late.test/atlas/1/2-0-0">"#,
    ] {
        assert!(html.contains(expected), "no {expected}");
    }

    let (status, html) = get(&router, "/atlas/1/3-1-0").await;
    assert_eq!(status, StatusCode::OK);
    assert!(read(&html).contains("found by someone on 14 March 2026"));

    // Lit with no name, nowhere, another map's, and no address at all.
    for uri in [
        "/atlas/1/2-1-0",
        "/atlas/1/63-31-0",
        "/atlas/2/2-0-0",
        "/atlas/1/2-0",
        "/atlas/1/nowhere",
    ] {
        let (status, html) = get(&router, uri).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        assert!(read(&html).contains("nothing by that name here"), "{uri}");
    }
}

#[tokio::test]
async fn with_no_map_written_there_is_nothing_to_see_yet() {
    let test = test_db().await;
    let router = router(&test);
    for uri in ["/atlas", "/atlas/1/2-0-0"] {
        let (status, html) = get(&router, uri).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        assert!(read(&html).contains("nothing to see yet"), "{uri}");
    }
}

#[test]
fn what_is_left_is_told_in_two_units() {
    let now = Utc::now();
    for (minutes, words) in [
        (-5, "a moment"),
        (45, "45m"),
        (125, "2h 5m"),
        (3000, "2d 2h"),
    ] {
        assert_eq!(left(now, now + Duration::minutes(minutes)), words);
    }
}
