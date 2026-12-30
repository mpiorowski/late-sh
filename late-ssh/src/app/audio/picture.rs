//! The seat of the YouTube queue's picture: where in the music tile the
//! paired CLI may draw what its own mpv plays (`late-cli/src/youtube.rs`).
//!
//! The play is the CLI's: it follows the queue on its own and is heard
//! with or without a seat. The server owns only the rectangle. The music
//! dock claims it while it draws, and after every frame the CLI is told
//! where it is (`queue_place`) or that it is gone (`queue_hide`). No timer:
//! a frame that draws no seat hides the picture, a CLI that paired again
//! gets its seat on the next frame, and a message its socket had no room
//! for is said again on the next frame.

use std::cell::Cell;

use late_core::models::user::{AudioSource, TerminalImagesMode};
use ratatui::layout::Rect;

use crate::app::audio::svc::AudioMode;
use crate::app::state::App;
use crate::paired_clients::{ControlDelivery, PairControlMessage, PairedClientRegistry};

/// The user's `v+p`: the picture, or the queue list it covers. On by
/// default and kept for the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum PictureSwitch {
    #[default]
    On,
    Off,
}

#[derive(Debug, Default)]
pub(crate) struct QueuePicture {
    switch: PictureSwitch,
    /// Where this frame's music tile put the seat; unset by `begin_frame`.
    drawn: Cell<Option<Rect>>,
    /// The paired socket and the rectangle it holds: the last `queue_place`
    /// that reached it, until a `queue_hide` reaches it or it goes away.
    told: Option<(u64, Rect)>,
    /// The socket had no room for the last message.
    stalled: bool,
}

/// The offer of the seat to the frame's music tiles.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PictureSeat<'a> {
    drawn: &'a Cell<Option<Rect>>,
}

impl PictureSeat<'_> {
    /// Take the seat for `rect`. True for the first tile that asks in a
    /// frame: a page with two music tiles shows the picture in one, and the
    /// other draws its usual rows.
    pub(crate) fn claim(&self, rect: Rect) -> bool {
        match self.drawn.get() {
            Some(_) => false,
            None => {
                self.drawn.set(Some(rect));
                true
            }
        }
    }
}

/// What a socket is told about the seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SeatNews {
    Place(Rect),
    Hide,
}

/// One message for one paired socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SeatMessage {
    pub(crate) registration_id: u64,
    pub(crate) news: SeatNews,
}

impl SeatMessage {
    pub(crate) fn control(&self) -> PairControlMessage {
        match self.news {
            SeatNews::Place(rect) => PairControlMessage::QueuePlace {
                left: rect.x,
                top: rect.y,
                cols: rect.width,
                rows: rect.height,
            },
            SeatNews::Hide => PairControlMessage::QueueHide,
        }
    }
}

/// Whether a delivery is worth a log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stall {
    No,
    /// The socket's channel just filled up: said once, not every frame.
    Began,
}

impl QueuePicture {
    pub(crate) fn begin_frame(&self) {
        self.drawn.set(None);
    }

    pub(crate) fn seat(&self) -> PictureSeat<'_> {
        PictureSeat { drawn: &self.drawn }
    }

    pub(crate) fn toggle(&mut self) -> PictureSwitch {
        self.switch = match self.switch {
            PictureSwitch::On => PictureSwitch::Off,
            PictureSwitch::Off => PictureSwitch::On,
        };
        self.switch
    }

    /// What the frame just drawn means for the CLI. `cli` is the socket
    /// that can draw the picture now. A seat drawn for it is told when the
    /// rectangle is news to it; no seat, no such socket, or another socket
    /// hides what was told first, at the socket that was told it (a CLI
    /// that muted keeps its seat otherwise, and would draw it on unmute
    /// over a page that has none). Changes nothing: `delivered` records
    /// what reached the socket.
    pub(crate) fn after_frame(&self, cli: Option<u64>) -> Option<SeatMessage> {
        let wanted = cli.zip(self.drawn.get());
        match (self.told, wanted) {
            (None, None) => None,
            (Some(told), Some(wanted)) if told == wanted => None,
            (None, Some((registration_id, rect))) => Some(SeatMessage {
                registration_id,
                news: SeatNews::Place(rect),
            }),
            (Some((told_id, _)), Some((registration_id, rect))) if told_id == registration_id => {
                Some(SeatMessage {
                    registration_id,
                    news: SeatNews::Place(rect),
                })
            }
            (Some((registration_id, _)), Some(_) | None) => Some(SeatMessage {
                registration_id,
                news: SeatNews::Hide,
            }),
        }
    }

    /// What became of `message`. A socket with no room keeps what it was
    /// told, so the next frame says the same again; one that is gone holds
    /// nothing.
    pub(crate) fn delivered(&mut self, message: SeatMessage, delivery: ControlDelivery) -> Stall {
        match (delivery, message.news) {
            (ControlDelivery::Sent, SeatNews::Place(rect)) => {
                self.told = Some((message.registration_id, rect));
                self.stalled = false;
                Stall::No
            }
            (ControlDelivery::Sent, SeatNews::Hide) | (ControlDelivery::Gone, _) => {
                self.told = None;
                self.stalled = false;
                Stall::No
            }
            (ControlDelivery::Full, _) => match std::mem::replace(&mut self.stalled, true) {
                true => Stall::No,
                false => Stall::Began,
            },
        }
    }
}

/// Whether this frame's music tile may seat the picture. The whole rule:
/// the user is on YouTube and something plays there, their CLI plays it
/// through mpv and can draw (and is not muted), terminal images are not
/// off, `v+p` has it on, no video or stream is up (the terminal's picture
/// is theirs), and nothing covers the page. `page_blocked` is the one thing
/// only the renderer knows.
pub(crate) fn offered(app: &App, page_blocked: bool) -> bool {
    let Some(registry) = app.paired_client_registry.as_ref() else {
        return false;
    };
    let switched_on = match app.queue_picture.switch {
        PictureSwitch::On => true,
        PictureSwitch::Off => false,
    };
    let on_youtube = match app.paired_source {
        AudioSource::Youtube => true,
        AudioSource::Radio => false,
    };
    let queue_plays = match app.audio.queue_mode() {
        AudioMode::Youtube => true,
        AudioMode::Icecast => false,
    };
    let images_on = match app.profile_state.profile().terminal_images {
        TerminalImagesMode::Auto | TerminalImagesMode::Sixel => true,
        TerminalImagesMode::Off => false,
    };
    !page_blocked
        && switched_on
        && on_youtube
        && queue_plays
        && images_on
        && !app.video.is_open()
        && drawing_cli(registry, &app.session_token).is_some()
}

/// The socket that draws the picture now: the session's CLI that plays the
/// queue through mpv and can draw, unless it is muted.
fn drawing_cli(registry: &PairedClientRegistry, token: &str) -> Option<u64> {
    registry
        .queue_picture_cli(token)
        .filter(|cli| !cli.muted)
        .map(|cli| cli.registration_id)
}

/// Which of the seat's messages a `sync` sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SeatStep {
    /// Before the video's own sync: the picture comes down ahead of the
    /// play that takes the screen.
    Hides,
    /// After it: the picture comes back behind the stop that frees the
    /// screen, and never takes the socket's last room from that stop.
    Places,
}

/// After every draw, around the video's own sync: tell the CLI where the
/// seat is now.
pub(crate) fn sync(app: &mut App, step: SeatStep) {
    let Some(registry) = app.paired_client_registry.as_ref() else {
        return;
    };
    let cli = drawing_cli(registry, &app.session_token);
    let Some(message) = app.queue_picture.after_frame(cli) else {
        return;
    };
    match (step, message.news) {
        (SeatStep::Hides, SeatNews::Hide) | (SeatStep::Places, SeatNews::Place(_)) => {}
        (SeatStep::Hides, SeatNews::Place(_)) | (SeatStep::Places, SeatNews::Hide) => return,
    }
    let delivery = registry.send_control_to_registration(
        &app.session_token,
        message.registration_id,
        message.control(),
    );
    match app.queue_picture.delivered(message, delivery) {
        Stall::No => {}
        Stall::Began => tracing::warn!(
            registration_id = message.registration_id,
            "the paired client's control channel is full: the queue picture's seat waits"
        ),
    }
}

#[cfg(test)]
#[path = "picture_test.rs"]
mod picture_test;
