use super::foes::FoeId;
use super::hulls::HullId;
use crate::app::atlas::ship::blueprint::Blueprint;

const GALLERY: &str = include_str!("gallery.txt");

/// A drawing as the gallery shows it: what it is, its parts, the picture.
fn plate(name: &str, blurb: &str, drawn: &Blueprint) -> String {
    let parts: Vec<&str> = drawn.rooms.iter().map(|room| room.name).collect();
    let columns = drawn.art.iter().map(|row| row.chars().count()).max();
    let columns = columns.unwrap_or(0);
    let mut plate = format!("{name}: {blurb}\n({})\n", parts.join(", "));
    for row in drawn.art {
        plate.push_str(&format!("|{row:<columns$}|\n"));
    }
    plate.push('\n');
    plate
}

/// Every hull and every foe, for whoever judges the art. After a change that
/// means to redraw, look at the new gallery and paste it from the failure.
#[test]
fn the_gallery_is_unchanged() {
    let hulls = HullId::ALL.map(|id| {
        let hull = id.spec();
        plate(hull.name, hull.blurb, &hull.blueprint)
    });
    let foes = FoeId::ALL.map(|id| {
        let foe = id.spec();
        let title = format!("{} ({:?}, {:?})", foe.name, foe.tier, foe.rank);
        plate(&title, foe.blurb, &foe.body)
    });
    let plain: String = hulls.into_iter().chain(foes).collect();
    assert!(plain == GALLERY, "the gallery changed, it is now:\n{plain}");
}
