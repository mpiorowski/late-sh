use super::*;

const SEAT: Rect = Rect {
    x: 3,
    y: 10,
    width: 18,
    height: 5,
};

fn place(registration_id: u64, rect: Rect) -> Option<SeatMessage> {
    Some(SeatMessage {
        registration_id,
        news: SeatNews::Place(rect),
    })
}

fn hide(registration_id: u64) -> Option<SeatMessage> {
    Some(SeatMessage {
        registration_id,
        news: SeatNews::Hide,
    })
}

/// The tile draws the seat at `rect` (or no tile draws one), and this is
/// what the CLI should hear.
fn drawn(picture: &QueuePicture, cli: Option<u64>, rect: Option<Rect>) -> Option<SeatMessage> {
    picture.begin_frame();
    if let Some(rect) = rect {
        assert!(picture.seat().claim(rect));
    }
    picture.after_frame(cli)
}

/// One frame whose message, if any, reaches its socket.
fn frame(picture: &mut QueuePicture, cli: Option<u64>, rect: Option<Rect>) -> Option<SeatMessage> {
    let message = drawn(picture, cli, rect);
    if let Some(message) = message {
        assert_eq!(picture.delivered(message, ControlDelivery::Sent), Stall::No);
    }
    message
}

#[test]
fn the_seat_is_told_once_then_again_when_it_moves_and_hidden_when_it_goes() {
    let mut picture = QueuePicture::default();
    assert_eq!(frame(&mut picture, Some(7), None), None);

    assert_eq!(frame(&mut picture, Some(7), Some(SEAT)), place(7, SEAT));
    assert_eq!(frame(&mut picture, Some(7), Some(SEAT)), None);

    let moved = Rect { x: 40, ..SEAT };
    assert_eq!(frame(&mut picture, Some(7), Some(moved)), place(7, moved));

    // Another page: no tile drew the seat.
    assert_eq!(frame(&mut picture, Some(7), None), hide(7));
    assert_eq!(frame(&mut picture, Some(7), None), None);
}

/// A CLI that paired again is a new socket that was told nothing. The old
/// one gives its seat up first, so two sockets never hold it.
#[test]
fn a_new_registration_gets_the_seat_after_the_old_one_gave_it_up() {
    let mut picture = QueuePicture::default();
    assert_eq!(frame(&mut picture, Some(7), Some(SEAT)), place(7, SEAT));
    assert_eq!(frame(&mut picture, Some(9), Some(SEAT)), hide(7));
    assert_eq!(frame(&mut picture, Some(9), Some(SEAT)), place(9, SEAT));
    assert_eq!(frame(&mut picture, Some(9), Some(SEAT)), None);
}

/// A CLI that muted stops drawing but keeps its seat, so it is hidden at
/// that socket: unmuting on a page with no seat must draw nothing.
#[test]
fn a_cli_that_can_no_longer_draw_is_told_to_hide() {
    let mut picture = QueuePicture::default();
    assert_eq!(frame(&mut picture, Some(7), Some(SEAT)), place(7, SEAT));
    assert_eq!(frame(&mut picture, None, None), hide(7));
    assert_eq!(frame(&mut picture, None, None), None);
    // Back, and the seat is told afresh.
    assert_eq!(frame(&mut picture, Some(7), Some(SEAT)), place(7, SEAT));
}

/// A hide the socket had no room for is not forgotten: the picture would
/// stay up over whatever page came next. It is said every frame until it
/// lands, and logged once.
#[test]
fn a_message_the_socket_had_no_room_for_is_said_again() {
    let mut picture = QueuePicture::default();
    assert_eq!(frame(&mut picture, Some(7), Some(SEAT)), place(7, SEAT));

    let lost = drawn(&picture, Some(7), None);
    assert_eq!(lost, hide(7));
    assert_eq!(
        picture.delivered(lost.unwrap(), ControlDelivery::Full),
        Stall::Began
    );
    let again = drawn(&picture, Some(7), None);
    assert_eq!(again, hide(7));
    assert_eq!(
        picture.delivered(again.unwrap(), ControlDelivery::Full),
        Stall::No
    );
    assert_eq!(frame(&mut picture, Some(7), None), hide(7));
    assert_eq!(frame(&mut picture, Some(7), None), None);

    // The same for a seat: nothing is held until the place lands.
    let lost = drawn(&picture, Some(7), Some(SEAT));
    assert_eq!(lost, place(7, SEAT));
    assert_eq!(
        picture.delivered(lost.unwrap(), ControlDelivery::Full),
        Stall::Began
    );
    assert_eq!(frame(&mut picture, Some(7), Some(SEAT)), place(7, SEAT));
}

/// A socket that is gone holds nothing and is not asked again.
#[test]
fn a_socket_that_is_gone_holds_no_seat() {
    let mut picture = QueuePicture::default();
    assert_eq!(frame(&mut picture, Some(7), Some(SEAT)), place(7, SEAT));
    let lost = drawn(&picture, None, None);
    assert_eq!(lost, hide(7));
    assert_eq!(
        picture.delivered(lost.unwrap(), ControlDelivery::Gone),
        Stall::No
    );
    assert_eq!(frame(&mut picture, None, None), None);
}

#[test]
fn a_seat_message_is_the_control_the_cli_reads() {
    assert_eq!(
        place(7, SEAT).unwrap().control(),
        PairControlMessage::QueuePlace {
            left: 3,
            top: 10,
            cols: 18,
            rows: 5,
        }
    );
    assert_eq!(hide(7).unwrap().control(), PairControlMessage::QueueHide);
}

/// Two music tiles on one page: the first to draw has the picture.
#[test]
fn the_seat_is_claimed_once_a_frame() {
    let picture = QueuePicture::default();
    picture.begin_frame();
    let seat = picture.seat();
    assert!(seat.claim(SEAT));
    assert!(!seat.claim(Rect { x: 60, ..SEAT }));
    picture.begin_frame();
    assert!(picture.seat().claim(Rect { x: 60, ..SEAT }));
}

#[test]
fn the_switch_starts_on_and_toggles() {
    let mut picture = QueuePicture::default();
    assert_eq!(picture.toggle(), PictureSwitch::Off);
    assert_eq!(picture.toggle(), PictureSwitch::On);
}
