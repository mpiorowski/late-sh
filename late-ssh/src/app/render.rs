use std::sync::Arc;

use anyhow::Context;
use late_core::api_types::NowPlaying;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear},
};

use late_core::models::leaderboard::{ArcadeGame, LeaderboardData, ScoreGame};

use crate::app::arcade::state::LobbyCard;
use late_core::models::statusline::StatusComponentSetting;

use super::{
    artboard,
    audio::client_state::ClientAudioState,
    bonsai, chat,
    chat::{mod_modal, room_info_modal, room_search_modal, sheet_modal},
    common::{
        primitives::{Banner, BannerKind, Screen, draw_banner},
        terminal_colors, text_layout, theme,
        time::clock_text,
    },
    help_modal, icon_picker, profile_modal, quit_confirm, settings_modal,
    state::App,
};
use crate::app::door::game::DoorGame;
use crate::app::files::terminal_image::TerminalImageFrame;

pub(crate) fn app_frame_inner_area(area: Rect) -> Rect {
    Block::default().borders(Borders::ALL).inner(area)
}

impl App {
    /// The rect the current screen draws into: inside the app border. This is
    /// the one definition: the draw path, mouse hit-testing, and the pre-frame
    /// raster wipe all derive their geometry from it, and they have to agree
    /// cell for cell or placements land in the wrong place.
    pub(crate) fn content_area(&self) -> Rect {
        app_frame_inner_area(Rect::new(0, 0, self.size.0, self.size.1))
    }
}

pub(crate) fn dashboard_home_selected(
    lounge_room_id: Option<uuid::Uuid>,
    selected_room_id: Option<uuid::Uuid>,
    synthetic_selected: bool,
) -> bool {
    lounge_room_id.is_some_and(|lounge| selected_room_id == Some(lounge)) && !synthetic_selected
}

/// Push the quit-confirm sayonara pixel scene into the current frame's
/// terminal-image frame. No-op when the session has no detected image
/// protocol or when the modal is too small to hold the scene — the
/// non-image render still draws the existing prompt + footer.
fn push_quit_confirm_sayonara_placement(
    modal_area: Rect,
    can_restart: bool,
    protocol: Option<crate::app::files::terminal_image::TerminalImageProtocol>,
    terminal_images: &mut crate::app::files::terminal_image::TerminalImageFrame,
) {
    use crate::app::files::terminal_image::TerminalImagePlacement;
    use crate::app::quit_confirm::sayonara_sixel::sayonara_terminal_image;
    use crate::app::quit_confirm::ui::sayonara_scene_area;

    let Some(protocol) = protocol else {
        return;
    };
    let Some(area) = sayonara_scene_area(modal_area, can_restart) else {
        return;
    };
    let data = match sayonara_terminal_image(protocol) {
        Ok(data) => data,
        Err(err) => {
            tracing::trace!("sayonara image unavailable: {err:?}");
            return;
        }
    };
    if !data.supports_protocol(protocol) {
        return;
    }
    // Stable UUID so consecutive frames within the modal's open lifetime
    // hash to the same placement key and skip redundant byte emission.
    let message_id = uuid::Uuid::from_u128(0x4C40_6A41_BAB7_0000_0000_0000_0000_0001);
    terminal_images.push(TerminalImagePlacement {
        message_id,
        area,
        data: (*data).clone(),
    });
}

struct DrawContext<'a> {
    calendar: &'a crate::app::calendar::state::CalendarState,
    dashboard_view: chat::ui::DashboardChatView<'a>,
    chat_view: chat::ui::ChatRenderInput<'a>,
    arcade: crate::app::arcade::state::ArcadeState,
    /// This screen answers backtick (`workspace::cycle::title_offers_hop`).
    title_offers_hop: bool,
    door_delete_confirm: bool,
    usernames: &'a crate::usernames::UsernameLookup<'a>,
    /// Embedded match chat for the daily board; `None` while spectating,
    /// loading, or on matches without a chat room.
    daily_chat_view: Option<chat::ui::EmbeddedRoomChatView<'a>>,
    house: &'a crate::app::lobby::house::state::HouseState,
    house_chat_view: Option<chat::ui::EmbeddedRoomChatView<'a>>,
    /// The Games hub cards this session sees (`HubGame::roster`): Night
    /// City heads it for runners only.
    games_hub_roster: &'static [crate::app::door::hub::state::HubGame],
    games_hub_selected: usize,
    /// Rows the selected Games hub landing is scrolled down.
    games_hub_scroll: u16,
    /// Where the hub records how far the selected landing can scroll.
    games_hub_max_scroll: &'a std::cell::Cell<u16>,
    /// The account's payout timers read against this frame's clock, once the
    /// hub's read has landed: the hub's landings and Lateania's print them.
    payout_timers: Option<crate::app::games::chips::cooldown::CooldownView<'a>>,
    /// The open rc config modal (game plus stored content), if any.
    door_rc_modal: Option<(late_core::models::door_rc::DoorRcGame, Option<&'a str>)>,
    rebels_enabled: bool,
    nethack_enabled: bool,
    dcss_enabled: bool,
    brogue_enabled: bool,
    usurper_enabled: bool,
    dopewars_enabled: bool,
    bashquest_enabled: bool,
    codekeep_enabled: bool,
    zork_enabled: bool,
    lateania_state: Option<&'a crate::app::door::lateania::state::State>,
    /// Players currently in the Lateania world (for the landing/hub card).
    lateania_online: usize,
    /// This account's character list, for the character-select landing.
    lateania_slots: crate::app::door::lateania::svc::SlotList,
    lateania_slot_cursor: usize,
    /// Door liveness pips, all six precomputed through
    /// `HubGame::live_screen` (the one definition the backtick cycle also
    /// reads) before the door states are borrowed or taken below.
    lateania_live: bool,
    realm_live: bool,
    nethack_live: bool,
    dcss_live: bool,
    brogue_live: bool,
    zork_live: bool,
    darkroom_live: bool,
    greendragon_live: bool,
    /// The live game this session is watching; the hub draws it instead of
    /// its selector while one is held.
    spectate_state: Option<&'a crate::app::door::spectate::state::State>,
    /// Every live game on a watchable door: the hub rail's live rows and
    /// the watch view's header.
    live_rows: Vec<crate::app::door::spectate::state::LiveRow>,
    /// People with a watch open on this player's own running game on the
    /// watchable door whose screen is up, for its frame title and watcher
    /// chat.
    own_watchers: usize,
    /// People with the held watch open, this session included, for its
    /// watch chat's header.
    held_watchers: usize,
    /// The watch chat on show: the watched player's room on the Games hub,
    /// this player's own room beside their running game on a watchable
    /// door's screen. `None` until this session is in the room.
    watch_chat_view: Option<chat::ui::EmbeddedRoomChatView<'a>>,
    /// This screen's door, when this player's watch chat is open over its
    /// game (`spectate::input::open_own_chat_game`, F4).
    own_chat_open: Option<crate::app::door::spectate::state::SpectateGame>,
    /// An app-wide modal covers the screen (`App::foreground_overlay_open`).
    foreground_overlay_open: bool,
    /// What was said in the chat F4 opens on this screen since it was last
    /// open, for the frame title's `F4 chat` hint: the player's watch room
    /// over their running door game, the world's chat on the Realm board.
    /// `None` while that chat is open or there is none to open.
    chat_title_unread: Option<i64>,
    /// The watcher suggestion waiting beside this player's own Zork game.
    own_suggestion: Option<String>,
    greendragon_state: Option<&'a crate::app::door::greendragon::state::State>,
    darkroom_state: Option<&'a crate::app::door::darkroom::state::State>,
    rebels_state: Option<&'a mut crate::app::door::rebels::state::State>,
    nethack_state: Option<&'a mut crate::app::door::nethack::state::State>,
    dcss_state: Option<&'a mut crate::app::door::dcss::state::State>,
    brogue_state: Option<&'a mut crate::app::door::brogue::state::State>,
    usurper_state: Option<&'a mut crate::app::door::usurper::state::State>,
    dopewars_state: Option<&'a mut crate::app::door::dopewars::state::State>,
    bashquest_state: Option<&'a mut crate::app::door::bashquest::state::State>,
    codekeep_state: Option<&'a mut crate::app::door::codekeep::state::State>,
    zork_state: Option<&'a mut crate::app::door::zork::state::State>,
    /// Detected terminal-image protocol for the current session.
    /// `None` -> no native images supported; capable terminals get
    /// pixel polish on top of the existing text rendering.
    terminal_image_protocol: Option<crate::app::files::terminal_image::TerminalImageProtocol>,
    twenty_forty_eight_state: &'a crate::app::arcade::twenty_forty_eight::state::State,
    tetris_state: &'a crate::app::arcade::tetris::state::State,
    snake_state: &'a crate::app::arcade::snake::state::State,
    rubiks_cube_state: &'a crate::app::arcade::rubiks_cube::state::State,
    session_daily_wins: &'a crate::app::arcade::daily::SessionDailyWins,
    sliding_puzzle_state: &'a crate::app::arcade::sliding_puzzle::state::State,
    le_word_state: &'a crate::app::arcade::le_word::state::State,
    traffic_state: &'a crate::app::arcade::traffic::state::State,
    sudoku_state: &'a crate::app::arcade::sudoku::state::State,
    nonogram_state: &'a crate::app::arcade::nonogram::state::State,
    solitaire_state: &'a crate::app::arcade::solitaire::state::State,
    minesweeper_state: &'a crate::app::arcade::minesweeper::state::State,
    netwalk_state: &'a crate::app::arcade::netwalk::state::State,
    chess_puzzle_state: &'a crate::app::arcade::chess_puzzle::state::State,
    word_wheel_state: &'a crate::app::arcade::word_wheel::state::State,
    quartets_state: &'a crate::app::arcade::quartets::state::State,
    dartboard_state: Option<&'a crate::app::artboard::state::State>,
    scratchpad: Option<&'a crate::app::scratchpad::state::ScratchpadState>,
    directory_state: &'a crate::app::directory::state::DirectoryState,
    jobs_state: &'a crate::app::jobs::state::JobsState,
    /// The viewer's languages from their profile, for the job matcher.
    viewer_langs: &'a [String],
    /// Whether the viewer set a country, for the map's title.
    viewer_has_country: bool,
    clubhouse_state: &'a crate::app::clubhouse::state::State,
    clubhouse_own_username: &'a str,
    nightcap_state: &'a crate::app::clubhouse::nightcap::state::State,
    /// Resolved name flair (color style and rented title) for clubhouse name
    /// labels.
    clubhouse_name_flair: &'a std::collections::HashMap<
        uuid::Uuid,
        crate::app::common::username_effect::ResolvedName,
    >,
    /// The #lounge tail for clubhouse speech bubbles; empty off that screen.
    clubhouse_lounge_messages: &'a [late_core::models::chat_message::ChatMessage],
    /// Staff bot ids so their #lounge lines bubble over their sprites.
    clubhouse_graybeard_id: Option<uuid::Uuid>,
    clubhouse_bot_id: Option<uuid::Uuid>,
    /// The clubhouse composer footer; built only on that screen.
    clubhouse_composer: Option<chat::ui::ComposerBlockView<'a>>,
    /// The nightcap room's tail for the bar's last lines; empty off that
    /// screen.
    nightcap_messages: &'a [late_core::models::chat_message::ChatMessage],
    /// The nightcap composer footer; built only on that screen, and only
    /// while this session holds a stool.
    nightcap_composer: Option<chat::ui::ComposerBlockView<'a>>,
    /// The tavern's drunk map (`App.drunk_levels`), for stool labels.
    drunk_levels: &'a std::collections::HashMap<uuid::Uuid, u8>,
    /// The night city page: the runner's spot and its look.
    city_state: &'a crate::app::deadchannel::city::state::State,
    city_look: Option<&'a crate::app::deadchannel::runner::state::Look>,
    /// The runner's sheet mirror (`None` for anyone not standing on the
    /// row): the street's strip, and the frame HUD on every other page.
    city_sheet: Option<&'a crate::app::deadchannel::fight::state::Sheet>,
    city_scene: Option<&'a crate::app::deadchannel::fight::session::Scene>,
    city_picker: Option<&'a crate::app::deadchannel::fight::session::Picker>,
    city_lookout: &'a crate::app::deadchannel::fight::state::Lookout,
    city_till: Option<&'a str>,
    city_tailor: crate::app::deadchannel::tailor::ui::MirrorView<'a>,
    city_poster: crate::app::deadchannel::poster::ui::PosterView<'a>,
    city_ring: crate::app::deadchannel::ring::ui::RingView<'a>,
    city_guide: &'a crate::app::deadchannel::guide::state::State,
    /// The other runners on the shared street, their marks, and (through
    /// `usernames`) their names.
    city_street: &'a crate::app::deadchannel::street::state::StreetView,
    city_own_user_id: uuid::Uuid,
    city_runner_looks: &'a std::collections::HashMap<
        uuid::Uuid,
        crate::app::deadchannel::runner::svc::RunnerEntry,
    >,
    /// A chat overlay that lands on the Lounge (a `/summary` or reaction list
    /// requested on Home); the Lounge composer itself opens none.
    clubhouse_overlay: Option<&'a crate::app::common::overlay::Overlay>,
    artboard_interacting: bool,
    artboard_disclaimer_visible: bool,
    artboard_disclaimer_choices: &'a std::cell::Cell<[Rect; 3]>,
    leaderboard: &'a Arc<LeaderboardData>,
    now_playing: Option<&'a NowPlaying>,
    paired_client: Option<&'a ClientAudioState>,
    /// The plain-ssh radio nudge (`audio/nudge.rs`), `None` while a client
    /// is paired.
    radio_nudge: Option<&'a str>,
    eq_state: crate::app::audio::viz::EqState,
    clock: &'a str,
    bonsai: &'a crate::app::bonsai::session::BonsaiSession,
    banner: Option<&'a Banner>,
    is_admin: bool,
    is_moderator: bool,
    show_settings: bool,
    settings_modal_state: &'a settings_modal::state::SettingsModalState,
    show_quit_confirm: bool,
    /// The quit modal offers `r restart` (`handoff::svc::can_request_move`).
    quit_confirm_can_restart: bool,
    show_mod_modal: bool,
    show_hub_modal: bool,
    aquarium_state: &'a crate::app::hub::aquarium::state::AquariumState,
    aquarium_care: &'a crate::app::hub::aquarium::state::AquariumCare,
    /// The shared board: the Arcade's lobby card and its page read it.
    field: &'a crate::app::field::state::FieldState,
    leaderboard_page: &'a crate::app::leaderboard::state::LeaderboardPageState,
    quest_state: &'a crate::app::hub::dailies::state::QuestState,
    shop_state: &'a crate::app::hub::shop::state::ShopState,
    mod_modal_state: &'a mod_modal::state::ModModalState,
    show_profile_modal: bool,
    profile_modal_state: &'a profile_modal::state::ProfileModalState,
    /// This session's user is a standing runner: the profile's runner
    /// column shows only to the wire's own.
    is_runner: bool,
    show_sheet_modal: bool,
    sheet_modal_state: &'a sheet_modal::state::SheetModalState,
    show_poll_modal: bool,
    poll_modal_state: &'a chat::polls::state::PollModalState,
    show_gild_modal: bool,
    gild_modal_state: &'a chat::gild::state::GildModalState,
    /// The pane state, not just its modal: the room picker checks its rows
    /// against the pinned rail list, which lives on the pane.
    cyberspace_modal: Option<&'a chat::cyberspace::state::State>,
    show_bonsai_modal: bool,
    /// The care box's pen, `Some` while the box is up.
    pet_care: Option<crate::app::pet::ui::PetView<'a>>,
    pet_spar_sheet: Option<crate::app::pet::spar::svc::SparSheet>,
    roam_pet: Option<crate::app::pet::ui::PetView<'a>>,
    /// The reef full screen, `Some` while it is up.
    reef_view: Option<crate::app::hub::aquarium::ui::TankView<'a>>,
    show_lobby_modal: bool,
    lobby: &'a crate::app::lobby::state::LobbyState,
    daily: &'a crate::app::lobby::daily::state::DailyState,
    realm: &'a crate::app::door::realm::state::RealmState,
    /// The realm board's chat: shown in place of the rail, hidden with an
    /// unread count, or absent while the board has no room.
    realm_chat: Option<crate::app::door::realm::ui::RealmChatPane<'a>>,
    paper_modal: Option<&'a crate::app::paper::state::PaperModal>,
    stream_modal: Option<&'a crate::app::state::StreamModal>,
    show_help: bool,
    /// The Profiles page's map shelf. Mutable because drawing is what tells
    /// the view how big the map area is.
    usermap: &'a mut crate::app::usermap::state::UserMapState,
    help_modal_state: &'a help_modal::state::HelpModalState,
    show_ultimate_modal: bool,
    ultimate_state: &'a crate::app::ultimates::UltimateState,
    show_splash: bool,
    /// The away screensaver: the piece that covers the whole frame while the
    /// session is away (`App::screensaver`).
    screensaver: Option<late_core::models::user::AsciiPiece>,
    /// The shared clock every ascii piece is drawn at this frame
    /// (`ascii::piece::clock_now`).
    ascii_clock: u64,
    splash_ticks: usize,
    splash_hint: &'a str,
    /// The day's wall piece, hung over the splash when it fits; the
    /// coffee cup otherwise, and always once the account has seen the
    /// day's piece.
    splash_piece: Option<&'a crate::app::artboard::gallery::svc::SplashPiece>,
    /// One frame of first-contact whisper theater over the splash, `None`
    /// unless the door is held this frame. See `app/deadchannel`.
    whisper: Option<crate::app::deadchannel::haunt::ui::WhisperFrame>,
    /// One frame of the first-contact breakthrough, painted over
    /// everything; `None` unless it is playing. See `app/deadchannel`.
    breakthrough: Option<crate::app::deadchannel::haunt::ui::BreakthroughFrame>,
    listen_url: &'a str,
    /// The comeback moment's box (`app/comeback`), `None` unless one is up.
    comeback: Option<crate::app::comeback::state::Moment>,
    /// A client is paired on the session's token, so the radio can be heard.
    hears_music: bool,
    room_search_modal_open: bool,
    room_search_modal_state: &'a room_search_modal::state::RoomSearchModalState,
    room_info_modal_open: bool,
    room_info_modal_state: &'a room_info_modal::state::RoomInfoModalState,
    directory_editor: &'a crate::app::directory::editor::state::EditorState,
    tag_picker: &'a crate::app::tag_picker::state::TagPickerState,
    piece_picker: &'a crate::app::ascii::picker::state::PiecePickerState,
    /// The showcase feed, for the editor's projects page.
    showcase_items: &'a [chat::showcase::svc::ShowcaseFeedItem],
    booth_modal_open: bool,
    booth_modal_state: &'a crate::app::audio::booth::state::BoothModalState,
    booth_snapshot: crate::app::audio::svc::QueueSnapshot,
    booth_favorites: &'a [crate::app::audio::svc::FavoriteItemView],
    booth_submit_enabled: bool,
    stations_modal_open: bool,
    stations_modal_state: &'a crate::app::audio::stations_modal::state::StationsModalState,
    /// Catalogue rows with live now-playing; only filled while the
    /// stations modal is open.
    stations_rows: Vec<crate::app::audio::stations_modal::ui::StationRow>,
    youtube_source_count: usize,
    radio_source_count: usize,
    paired_source: late_core::models::user::AudioSource,
    selected_radio_station: late_core::models::user::RadioStation,
    radio_slots: late_core::models::user::RadioSlots,
    radio_now_playing: Option<&'a str>,
    /// Humans currently connected (bots excluded) plus connected friends,
    /// for the pinned presence rows.
    online_count: usize,
    marquee_tick: usize,
    chat_state: &'a chat::state::ChatState,
    user_id: uuid::Uuid,
    news_reader: Option<&'a chat::news::reader::state::ReaderModal>,
    piece_modal: Option<&'a crate::app::artboard::gallery::card::state::PieceModal>,
    video_modal: Option<&'a crate::app::video::state::WatchModal>,
    /// What a stream playing here sounds like, when F5 can switch it.
    video_sound: Option<crate::paired_clients::StreamSound>,
    /// The seat the music tile may give the YouTube queue's picture.
    queue_picture: Option<crate::app::audio::picture::PictureSeat<'a>>,
    is_draining: bool,
    icon_picker_open: bool,
    icon_picker_state: &'a icon_picker::IconPickerState,
    icon_catalog: Option<&'a icon_picker::catalog::IconCatalogData>,
    /// The user's ordered bottom status bar (draft while the settings modal is
    /// open, else the saved profile). Order is paint order, left to right.
    statusline_components: Vec<StatusComponentSetting>,
    /// Configurable readings for either status bar, with the clock pre-formatted
    /// so the bar builder stays a pure function of its inputs.
    status_data: crate::app::statusline::data::StatusData<'a>,
    /// Slot for where each clickable top- or bottom-bar segment landed this
    /// frame, read by the hit test in `input.rs`.
    status_hits: &'a std::cell::RefCell<Vec<(crate::app::statusline::bar::StatusClick, Rect)>>,
    home_selected: bool,
    /// Home's tile tree (`app/zen`): the current layout and its focus.
    home: &'a crate::app::zen::state::ZenState,
    /// Home's named layouts and the list over them while it is up.
    home_layouts: &'a crate::app::zen::presets::Layouts,
    layout_list: Option<&'a crate::app::zen::presets::LayoutList>,
    home_chat_tiles: Vec<crate::app::zen::ui::ZenChatTile<'a>>,
    /// What Home's `now` tile lists, while the page holds one.
    home_now: Option<crate::app::zen::now_ui::NowView<'a>>,
    home_pet_strip: Option<crate::app::pet::ui::PetView<'a>>,
    /// This session's pet while it is out, for the corner beside an open
    /// Arcade game.
    arcade_pet: Option<crate::app::pet::ui::Portrait>,
    home_active_friends: &'a [crate::app::chat::state::ActiveFriend],
    /// Today's board posts for the banner over Home's tiles; empty on a day
    /// the board has nothing.
    home_board_day: Vec<crate::app::calendar::banner::DayPost>,
    /// The day of headcount buckets for the pulse tile (`PresenceSession::history`).
    pulse_history: crate::app::presence::svc::History,
    /// The room each Home tile keeps to, while arrange mode names them.
    home_only_labels: Vec<Option<String>>,
    /// The pane beside this player's own running game, published for the
    /// click that opens its composer; cleared every frame like the hits.
    own_chat_hit: &'a std::cell::Cell<Option<Rect>>,
}

impl App {
    pub fn render(&mut self) -> anyhow::Result<Vec<u8>> {
        self.calendar.invalidate_geometry();
        // Computed up front: the method borrows all of `self`, which would
        // collide with the mutable field borrows the view structs hold below
        // (some door states are even taken out of `self` for the draw).
        use crate::app::door::hub::state::HubGame;
        let home_care = self.care_today();
        let pet_out = self.pet_out();
        // Only a page showing the `now` tile reads what it lists: every
        // other frame skips the work.
        let home_shows_now = self.home_shows_now();
        let (now_stops, now_attention) = match home_shows_now {
            true => (
                crate::app::workspace::cycle::stop_rows(self),
                self.attention_items(),
            ),
            false => (Vec::new(), Vec::new()),
        };
        let home_only_labels = match self.on_home() && self.home.arrange {
            true => self.home.only_labels(&self.chat.rooms),
            false => Vec::new(),
        };
        let home_board_day = match self.on_home() {
            true => self.home_board_day(),
            false => Vec::new(),
        };
        let lateania_live = HubGame::Lateania.live_screen(self).is_some();
        let realm_live = HubGame::Realm.live_screen(self).is_some();
        let nethack_live = HubGame::Nethack.live_screen(self).is_some();
        let dcss_live = HubGame::Dcss.live_screen(self).is_some();
        let brogue_live = HubGame::Brogue.live_screen(self).is_some();
        let darkroom_live = HubGame::Darkroom.live_screen(self).is_some();
        let greendragon_live = HubGame::GreenDragon.live_screen(self).is_some();
        // The watchable door whose screen is up, where this player's own
        // game shows its watchers and their chat.
        let own_screen_game =
            crate::app::door::spectate::state::SpectateGame::of_screen(self.screen);
        let own_chat_open = crate::app::door::spectate::input::open_own_chat_game(self);
        let foreground_overlay_open = self.foreground_overlay_open();
        let stream_keys = crate::app::video::svc::stream_keys(self);
        let video_sound = crate::app::video::svc::sound_switch(self);
        // Read before the views borrow `self` mutably below.
        let hears_music = self.paired_client_state().is_some();
        let crate::app::door::spectate::chat::WatcherCounts {
            own: own_watchers,
            held: held_watchers,
        } = crate::app::door::spectate::chat::watcher_counts(self);
        let is_runner = self.is_runner();
        let games_hub_roster = HubGame::roster(is_runner);
        // Away with the Tweak on: the piece covers everything this frame.
        let screensaver = self.screensaver();
        let ascii_clock = crate::app::ascii::piece::clock_now();
        // Clear last-frame mouse hit-test rects so screens that don't draw
        // them this frame can't leave a stale target behind.
        self.last_pet_rect.set(None);
        self.last_pet_frame.set(None);
        self.home.now_hits.borrow_mut().clear();
        self.own_chat_hit.set(None);
        self.bonsai.canvas_hit.set(None);
        self.own_chat_undrawn.set(false);
        self.chat.last_composer_rect.set(None);
        self.video.begin_frame();
        self.queue_picture.begin_frame();
        // `last_composer_viewport_top` is intentionally NOT reset here: it
        // replays ratatui-textarea's minimal-scroll rule, which needs the
        // previous frame's top to know when the viewport stays put. Clearing
        // it every frame would bottom-anchor the reconstruction at the cursor
        // and desync it from the widget's real (persistent) viewport whenever
        // the cursor moves up inside the visible window.
        self.chat.last_chat_hit_layout.set(None);
        self.leaderboard_page.clear_hit_regions();
        // A modal over the page would sit under the picture the CLI draws,
        // so no pane gives the stream a seat while one is up: its picture
        // hides and it plays on (`video::state::Seat`). Home's two popups
        // (the layouts list, the tile picker) are drawn over the tiles
        // without being app-wide modals, and hide it the same way.
        let home_popup_open = self.layout_list.is_some() || self.home.kind_picker.is_some();
        let stream_video = self
            .video
            .inline_slot()
            .filter(|_| !foreground_overlay_open && !home_popup_open);
        // The queue's picture is drawn by the CLI over the music tile, so
        // the tile gets no seat under anything drawn over Home, nor while
        // its tiles are being moved.
        let queue_picture_blocked = foreground_overlay_open
            || home_popup_open
            || self.home.arrange
            || self.haunt.breakthrough_playing();
        let queue_picture = crate::app::audio::picture::offered(self, queue_picture_blocked)
            .then(|| self.queue_picture.seat());

        // Init theme and layout sync — preview settings-modal draft live while open.
        let artboard_disclaimer_visible = self.artboard_disclaimer_visible();
        let artboard_gated = self.artboard_content_gated();
        let active_theme_id = if self.show_settings {
            self.settings_modal_state
                .draft()
                .theme_id
                .clone()
                .unwrap_or_else(|| self.profile_state.theme_id().to_string())
        } else {
            self.profile_state.theme_id().to_string()
        };
        theme::set_current_by_id(&active_theme_id);
        let text_brightness_adjustment = if self.show_settings {
            self.settings_modal_state.draft().text_brightness_adjustment
        } else {
            self.profile_state.profile().text_brightness_adjustment
        };
        theme::set_text_brightness_adjustment(text_brightness_adjustment);
        let ultimate_effects = self.ultimate_state.active_theme_effects();
        self.chat.refresh_composer_theme();
        self.directory_editor.refresh_theme();
        self.jobs.post.refresh_theme();

        // Synchronize terminal background color with theme bg_canvas if enabled
        let enabled = if self.show_settings {
            self.settings_modal_state.draft().enable_background_color
        } else {
            self.profile_state.profile().enable_background_color
        };
        // A `Color::Reset` canvas (the terminal-default theme) hands the
        // background to the terminal on purpose, so it never drives OSC 11:
        // painting it as a hex would pin the session to black and defeat both
        // the user's own background and any transparency they run with.
        let current_bg = match (enabled, theme::BG_CANVAS()) {
            (false, _) | (true, Color::Reset) => None,
            (true, canvas) => Some(canvas),
        };

        if current_bg != self.last_terminal_bg {
            let cmd = if let Some(color) = current_bg {
                let hex = theme::color_to_hex(color);
                format!("\x1b]11;{}\x1b\\", hex).into_bytes()
            } else {
                b"\x1b]111\x1b\\".to_vec()
            };
            // While synced, an OSC 11 answer was the theme's canvas, not the
            // terminal's own: forget it and ask again once the reset puts the
            // terminal's back. A query a palette notice queued this frame
            // would go out ahead of the reset and bring the canvas back, so
            // it is dropped for the one behind the reset.
            if current_bg.is_none() {
                self.terminal_colors.bg = None;
                self.pending_terminal_commands
                    .retain(|command| command != terminal_colors::QUERY);
            }
            self.pending_terminal_commands.push(cmd);
            if current_bg.is_none() {
                terminal_colors::queue_query(&mut self.pending_terminal_commands);
            }
            self.last_terminal_bg = current_bg;
        }
        // After the sync above, which may just have dropped a stale background.
        theme::set_terminal_colors(self.terminal_colors);

        let area = Rect::new(0, 0, self.size.0, self.size.1);
        // Draft-aware live preview: the user-arranged bottom-left components;
        // the top bar is fixed.
        let statusline_components = self.statusline_components().to_vec();
        let shell_active_room = self.chat.selected_room_id;
        let synthetic_selected = self.chat.synthetic_entry_selected();
        let home_selected = dashboard_home_selected(
            self.chat.lounge_room_id(),
            shell_active_room,
            synthetic_selected,
        );
        let screen = self.screen;
        // Home's chat tiles: each one's room (resolved, so a room the
        // account left reads as the current room) and its label. The active
        // tile is the one the keys, the mouse, and the read marking act on,
        // and it draws the rail's selection, so its rule names that; the
        // others watch their bindings.
        let home_chat_rooms = crate::app::zen::input::home_chat_rooms(self);
        // A field borrow: the draw closure also holds `usermap` mutably.
        let rice = &self.home;
        let home_active_chat = rice.active_chat_index();
        let home_active_label = self.home_active_chat_label();
        let home_room_labels: Vec<String> = home_chat_rooms
            .iter()
            .enumerate()
            .map(|(index, source)| {
                if Some(index) == home_active_chat
                    && let Some(label) = &home_active_label
                {
                    return label.clone();
                }
                match source {
                    Some(crate::app::zen::state::ChatTileSource::News) => "news".to_string(),
                    Some(crate::app::zen::state::ChatTileSource::Room(room_id)) => self
                        .chat
                        .rooms
                        .iter()
                        .find(|(room, _)| room.id == *room_id)
                        .and_then(|(room, _)| room.slug.as_deref())
                        .map_or_else(|| "chat".to_string(), |slug| format!("#{slug}")),
                    None => "chat".to_string(),
                }
            })
            .collect();
        self.home_chat_rows_caches
            .resize_with(home_chat_rooms.len(), Default::default);
        // The house jukebox for the clubhouse and nightcap pages: the
        // USER'S SELECTED station when it is a house mount, else the house
        // `chill` mount (the jukebox never goes quiet because someone is
        // tuned to Nightride). Both watches are marked seen here so the
        // tick's `has_changed` repaint gate rests.
        let selected_radio_station = self.selected_radio_station;
        let now_playing: Option<NowPlaying> = self.now_playing_rx.as_mut().and_then(|rx| {
            let map = rx.borrow_and_update();
            use late_core::radio::Provider;
            let mount = match selected_radio_station.provider() {
                Provider::House => selected_radio_station.as_str(),
                Provider::Nightride
                | Provider::Plaza
                | Provider::CodeRadio
                | Provider::RadioParadise
                | Provider::Fip
                | Provider::RadioSwiss => "chill",
            };
            map.get(mount).cloned()
        });
        if let Some(rx) = self.radio_meta_rx.as_mut() {
            rx.borrow_and_update();
        }
        let radio_now_playing: Option<String> = self.station_now_playing(selected_radio_station);
        let stations_rows: Vec<crate::app::audio::stations_modal::ui::StationRow> =
            if self.stations_modal_state.is_open() {
                self.stations_modal_state
                    .stations()
                    .into_iter()
                    .map(
                        |station| crate::app::audio::stations_modal::ui::StationRow {
                            now_playing: self.station_now_playing(station),
                            station,
                        },
                    )
                    .collect()
            } else {
                Vec::new()
            };
        let paired_client = self.paired_client_state();
        let eq_state =
            crate::app::audio::viz::eq_state(paired_client.as_ref(), self.audio.live_bands());
        let paired_cli_supports_voice = self.paired_cli_supports_voice();
        // Asked only while the modal is up: it takes the registry lock.
        let quit_confirm_can_restart =
            self.show_quit_confirm && crate::app::handoff::svc::can_request_move(self);
        let banner = self.active_banner().cloned();
        let title_offers_hop = crate::app::workspace::cycle::title_offers_hop(self);
        // First contact, stage 1 (`app/deadchannel/haunt`): a live glitch
        // burst swaps a clock character or two for the glyph alphabet.
        let clock = crate::app::deadchannel::haunt::ui::apply_clock_glitch(
            &self.haunt,
            self.marquee_tick,
            clock_text(self.profile_state.profile().timezone.as_deref()),
        );
        // Stage 2's live hit, threaded into every chat message surface.
        let name_flicker =
            crate::app::deadchannel::haunt::ui::name_flicker_for(&self.haunt, self.marquee_tick);
        // The username directory snapshot is refreshed on the ~1s tick
        // cadence (tick.rs), where its pointer-compare also bumps the row
        // cache epoch; renders read the stored Arc only.
        let username_directory_snapshot = self.last_username_directory.clone();
        let render_usernames = crate::usernames::UsernameLookup::new(
            self.chat.usernames(),
            username_directory_snapshot.as_deref(),
        );
        let chat_usernames = &render_usernames;
        // One watch chat is on show at a time: the watched player's room on
        // the Games hub, this player's own room over their running game.
        let watch_chat_room_id = match (self.screen, own_screen_game) {
            (Screen::Games, _) => self.spectate_chat_room_id(),
            (_, Some(game)) => self.own_watch_chat_room_id(game),
            (_, None) => None,
        };
        // Unread in the chat F4 opens here while it is shut, for the frame
        // title's `F4 chat` hint: the player's own watch room over their
        // game on screen, the watched player's room beside an open watch,
        // the world's chat on the Realm board.
        let shut_chat_room_id = match (self.screen, own_screen_game) {
            (Screen::Realm, _) => match self.realm.shown_chat_room_id() {
                Some(_) => None,
                None => self.realm.chat_room_id(),
            },
            (Screen::Games, _) => match self.spectate_state.as_ref() {
                Some(state) => match state.shown_chat_room_id() {
                    Some(_) => None,
                    None => state.chat_room_id(),
                },
                None => None,
            },
            (_, Some(game)) if own_chat_open.is_none() => self.own_watch_chat_room_id(game),
            (_, Some(_) | None) => None,
        };
        let chat_title_unread = shut_chat_room_id
            .map(|room_id| self.chat.unread_counts.get(&room_id).copied().unwrap_or(0));
        // The command a watcher suggested for this player's own Zork game,
        // which F3 types (`door/zork/suggest.rs`).
        let own_suggestion = match own_screen_game {
            Some(crate::app::door::spectate::state::SpectateGame::Zork) => {
                crate::app::door::zork::suggest::waiting(self).map(|suggestion| suggestion.command)
            }
            Some(
                crate::app::door::spectate::state::SpectateGame::Dcss
                | crate::app::door::spectate::state::SpectateGame::Nethack
                | crate::app::door::spectate::state::SpectateGame::Brogue,
            )
            | None => None,
        };
        let chat_countries = self.chat.countries();
        let bonsai_glyphs = self.chat.bonsai_glyphs();
        let ladder_marks = self.chat.ladder_marks();
        let chat_badges = self.chat.chat_badges();
        let profile_award_badges = self.chat.profile_award_badges();
        let message_reactions = self.chat.message_reactions();
        let message_gilds = self.chat.message_gilds();
        let voice_snapshot = self.voice.snapshot();
        // Presence values are recomputed on the ~1s tick cadence
        // (`tick.rs`), not per frame; reads here are owned-memory only.
        let online_count = self.online_count;
        let terminal_image_protocol = self.terminal_image_protocol();
        let image_modal = self
            .chat
            .image_modal()
            .map(|modal| chat::ui::ImageModalView {
                message_id: modal.message_id,
                url: modal.url.as_str(),
                preview: self.chat.inline_image_cache.get(&modal.message_id),
                terminal_image: terminal_image_protocol.and_then(|protocol| {
                    self.chat
                        .terminal_image_for_message(modal.message_id)
                        .filter(|image| image.supports_protocol(protocol))
                }),
                terminal_image_protocol,
            });
        let dashboard_room = shell_active_room.and_then(|room_id| self.chat.room_by_id(room_id));
        let dashboard_messages = shell_active_room
            .map(|room_id| self.chat.messages_for_room(room_id))
            .unwrap_or(&[]);
        let dashboard_selected_image_message = shell_active_room
            .is_some_and(|room_id| self.chat.selected_message_has_inline_image_in_room(room_id));
        let dashboard_active_poll =
            shell_active_room.and_then(|room_id| self.chat.active_poll_for_room(room_id));
        // The live games on the watchable doors: the hub rail's live rows,
        // and a live strip source.
        let live_rows = self.live_games.live_rows();
        let home_now = match home_shows_now {
            true => {
                let live_now = chrono::Utc::now();
                Some(crate::app::zen::now_ui::NowView {
                    stops: now_stops,
                    shared_board: crate::app::field::ui::now_card(&field_view(&self.field)),
                    attention: now_attention,
                    strip: self.live.view(
                        &self.daily,
                        &self.audio,
                        &self.chat.live_streams,
                        &live_rows,
                        &self.live_games,
                        &self.realm,
                    ),
                    fresh: self.live.fresh(),
                    live_rows: crate::app::live::panel::rows(
                        &self.chat.live_streams,
                        &live_rows,
                        self.chat.news.all_articles(),
                        self.chat.news.reads(),
                        self.live_games.open_watches(),
                        self.live.showing(),
                        crate::app::live::pick::Viewer {
                            user_id: self.user_id,
                            username: &self.profile_state.profile().username,
                        },
                        live_now,
                    ),
                    live_now,
                    tables: crate::app::lobby::daily::panel::daily_feed_rows(&self.daily),
                    counts: crate::app::lobby::daily::panel::daily_panel_props(
                        &self.daily,
                        self.lobby.glow(),
                    ),
                })
            }
            false => None,
        };
        let dashboard_voice_channel_id = shell_active_room
            .and_then(|room_id| self.chat.voice_channels_by_room_id.get(&room_id))
            .map(|channel| channel.id);
        let voice_badge =
            crate::app::voice::ui::global_voice_badge(voice_snapshot, self.user_id, |channel_id| {
                self.chat
                    .voice_channels_by_room_id
                    .iter()
                    .find_map(|(room_id, channel)| {
                        (channel.id == channel_id).then(|| {
                            self.chat
                                .rooms
                                .iter()
                                .find_map(|(room, _)| {
                                    (room.id == *room_id).then(|| {
                                        room.slug
                                            .as_ref()
                                            .map(|slug| format!("#{slug}"))
                                            .unwrap_or_else(|| channel.display_name.clone())
                                    })
                                })
                                .unwrap_or_else(|| channel.display_name.clone())
                        })
                    })
            });
        // Status bar inputs. Formatted here, once, so the draw path reads no
        // wall clock and a frame stays reproducible from its inputs.
        let status_local_now = crate::app::common::time::timezone_now(
            chrono::Utc::now(),
            self.profile_state.profile().timezone.as_deref(),
        );
        let status_clock_24 = status_local_now.format("%H:%M").to_string();
        let status_clock_ampm = status_local_now.format("%-I:%M %P").to_string();
        let status_date_short = status_local_now.format("%a %-d %b").to_string();
        let status_date_full = status_local_now.format("%A, %-d %B").to_string();
        let status_date_iso = status_local_now.format("%Y-%m-%d").to_string();
        // What the live strip shows, in a line, built only while the bar
        // carries the Live segment.
        let status_live = if statusline_components.iter().any(|setting| {
            setting.enabled
                && setting.component == late_core::models::statusline::StatusComponent::Live
        }) {
            self.live
                .view(
                    &self.daily,
                    &self.audio,
                    &self.chat.live_streams,
                    &live_rows,
                    &self.live_games,
                    &self.realm,
                )
                .map(|strip| crate::app::live::ui::status_text(&strip))
        } else {
            None
        };
        let (status_quests_daily, status_quests_weekly) = self.quest_state.open_counts();
        let status_station_name = match self.paired_source {
            late_core::models::user::AudioSource::Radio => selected_radio_station.label(),
            late_core::models::user::AudioSource::Youtube => "youtube",
        };
        let status_youtube_track = match self.paired_source {
            late_core::models::user::AudioSource::Youtube => {
                crate::app::common::music_dock::youtube_track(&self.audio.queue_snapshot())
            }
            late_core::models::user::AudioSource::Radio => None,
        };
        let status_station_track = match self.paired_source {
            late_core::models::user::AudioSource::Radio => radio_now_playing.as_deref(),
            late_core::models::user::AudioSource::Youtube => status_youtube_track.as_deref(),
        };
        // The lounge's spawn (`deadchannel/lounge`) as the scene above the
        // #lounge card's composer, for a runner only.
        let dashboard_lounge = if home_selected && is_runner {
            let now_ms = crate::app::presence::svc::now_ms();
            self.lounge.showing(now_ms).map(|spawn| {
                crate::app::deadchannel::lounge::ui::scene(
                    spawn,
                    self.lounge.word(),
                    self.user_id,
                    &self.runner_looks,
                    now_ms,
                )
            })
        } else {
            None
        };
        let dashboard_view = chat::ui::DashboardChatView {
            activity_ticker: self.chat.activity_ticker(),
            room: dashboard_room,
            messages: dashboard_messages,
            live_streams: &self.chat.live_streams,
            overlay: self.chat.overlay(),
            image_modal,
            rows_cache: &mut self.dashboard_chat_rows_cache,
            rows_versions: chat::ui::ChatRowsVersions {
                room_id: shell_active_room,
                room_version: shell_active_room
                    .map(|room_id| self.chat.room_version(room_id))
                    .unwrap_or(0),
                chat_ctx_epoch: self.chat.context_epoch(),
                app_ctx_epoch: self.chat_ctx_epoch,
            },
            usernames: chat_usernames,
            countries: chat_countries,
            friend_user_ids: self.chat.friend_user_ids(),
            live_user_ids: &self.chat.live_user_ids,
            message_reactions,
            message_gilds,
            dividers: crate::app::chat::ui::ChatDividers {
                afk_line: shell_active_room
                    .and_then(|room_id| self.chat.afk_lines.get(&room_id).copied()),
                left_app: self.chat.device_left_at(),
            },
            current_user_id: self.user_id,
            voice_channel_id: dashboard_voice_channel_id,
            voice_snapshot,
            voice_paired_cli_supports_voice: paired_cli_supports_voice,
            show_flag_fallback: self.profile_state.profile().show_flag_fallback,
            selected_message_id: self.chat.selected_message_id,
            selected_image_message: dashboard_selected_image_message,
            highlighted_message_id: self.chat.highlighted_message_id,
            reaction_picker_active: self.chat.is_reaction_leader_active(),
            composer: self.chat.composer(),
            composing: self.chat.composing,
            lounge: dashboard_lounge,
            mention_matches: &self.chat.mention_ac.matches,
            mention_selected: self.chat.mention_ac.selected,
            mention_active: self.chat.mention_ac.active,
            reply_author: self.chat.reply_target().map(|reply| reply.author.as_str()),
            is_editing: self.chat.edited_message_id.is_some(),
            bonsai_glyphs,
            ladder_marks,
            chat_badges,
            profile_award_badges,
            drunk_levels: &self.drunk_levels,
            name_flair: &self.name_flair,
            runner_looks: &self.runner_looks,
            away_user_ids: &self.away_user_ids,
            name_flicker,
            translations: &self.chat.translations,
            translation_hidden: &self.chat.translation_hidden,
            spoilers_revealed: &self.chat.spoilers_revealed,
            active_poll: dashboard_active_poll,
            stream_room_drawn: Some(self.video.stream_row_drawn()),
            stream_video,
            stream_keys,
            inline_images: &self.chat.inline_image_cache,
            news_cards: self.chat.news.lounge_cards(),
            news_pictures: self.chat.news.pictures(),
            gallery_cards: self.gallery_cards.cards(),
            spar_cards: self.spar_cards.cards(),
            artboard_gated,
            keep_composer_focused: self.profile_state.profile().keep_composer_focused,
            composer_rect_slot: Some(&self.chat.last_composer_rect),
            composer_viewport_top_slot: Some(&self.chat.last_composer_viewport_top),
            chat_hit_slot: Some(&self.chat.last_chat_hit_layout),
            selection_scroll: Some(&self.chat.selection_scroll),
        };
        // The News list, for the page's chat and for every Home chat tile
        // holding News: the same list with the same cursor.
        let news_list_view = || chat::news::ui::ArticleListView {
            articles: self.chat.news.displayed_articles(),
            saved_len: self.chat.news.saved_len(),
            saved_count: self.chat.news.saved_count(),
            selected_index: self.chat.news.selected_index(),
            marker: self.chat.news.marker(),
            watch_positions: self.chat.news.watch_positions(),
            pictures: self.chat.news.pictures(),
            mine_only: self.chat.news.mine_only(),
            scroll: Some(self.chat.news.list_scroll()),
        };
        let news_view = news_list_view();
        let feeds_view = chat::feeds::ui::FeedListView {
            entries: self.chat.feeds.all_entries(),
            selected_index: self.chat.feeds.selected_index(),
            has_feeds: self.chat.feeds.has_feeds(),
            marker_read_at: self.chat.feeds.marker_read_at(),
            scroll: self.chat.feeds.list_scroll(),
        };
        let discover_view = chat::discover::ui::DiscoverListView {
            items: self.chat.discover.visible_items(),
            selected_index: self.chat.discover.selected_index(),
            loading: self.chat.discover.is_loading(),
            filtering: self.chat.discover.is_filtering(),
            query: self.chat.discover.query(),
            sort: self.chat.discover.sort(),
        };
        let notifications_view = chat::notifications::ui::NotificationListView {
            items: self.chat.notifications.all_items(),
            selected_index: self.chat.notifications.selected_index(),
            read_on_open: self.chat.notifications.read_on_open(),
        };
        let showcase_view = chat::showcase::ui::ShowcaseListView {
            items: self.chat.showcase.all_items(),
            selected_index: self.chat.showcase.selected_index(),
            current_user_id: self.user_id,
            is_admin: self.chat.showcase.is_admin(),
            marker_read_at: self.chat.showcase.marker_read_at(),
            mine_only: self.chat.showcase.mine_only(),
        };
        let showcase_unread_count = self.chat.showcase.unread_count();
        let web_base_url = self.web_url.as_str();
        let listen_url = crate::app::state::listen_url(&self.web_url);
        let radio_nudge = match paired_client {
            Some(_) => None,
            None => Some(crate::app::audio::nudge::line(&listen_url)),
        };
        let work_view = chat::work::ui::WorkListView {
            items: self.chat.work.all_items(),
            selected_index: self.chat.work.selected_index(),
            current_user_id: self.user_id,
            is_admin: self.chat.work.is_admin(),
            marker_read_at: self.chat.work.marker_read_at(),
            profile_base_url: web_base_url,
            mine_only: self.chat.work.mine_only(),
        };
        let work_unread_count = self.chat.work.unread_count();
        let news_reader = self.chat.reader();
        let piece_modal = self.gallery_cards.modal();
        let video_modal = self.video.modal();
        let selected_image_message = self
            .chat
            .selected_room_id
            .is_some_and(|room_id| self.chat.selected_message_has_inline_image_in_room(room_id));
        let selected_room_active_poll = if !self.chat.synthetic_entry_selected() {
            self.chat
                .selected_room_id
                .and_then(|room_id| self.chat.active_poll_for_room(room_id))
        } else {
            None
        };
        let chat_view = chat::ui::ChatRenderInput {
            activity_ticker: self.chat.activity_ticker(),
            feeds_selected: self.chat.feeds_selected,
            feeds_processing: self.chat.feeds.processing(),
            feeds_unread_count: self.chat.feeds.unread_count(),
            feeds_view,
            cyberspace_selected: self.chat.cyberspace_selected,
            cyberspace_notifications_selected: self.chat.cyberspace_notifications_selected,
            cyberspace_feeds_unread: self.chat.cyberspace.unread_entries(),
            cyberspace_notifications_unread: self.chat.cyberspace.unread_notifications(),
            cyberspace_unread_saturated: self.chat.cyberspace.unread_saturated(),
            cyberspace_rooms: self.chat.cyberspace.pinned_rooms(),
            cyberspace_room_selected: self.chat.cyberspace_room_selected,
            cyberspace_mail: self.chat.cyberspace.pinned_cmail(),
            cyberspace_mail_selected: self.chat.cyberspace_mail_selected,
            cyberspace: Some(&self.chat.cyberspace),
            news_selected: self.chat.news_selected,
            news_unread_count: self.chat.news.unread_count(),
            news_view,
            discover_selected: self.chat.discover_selected,
            discover_view,
            rows_cache: &mut self.active_room_rows_cache,
            room_versions: self.chat.room_versions(),
            chat_ctx_epoch: self.chat.context_epoch(),
            app_ctx_epoch: self.chat_ctx_epoch,
            chat_rooms: self.chat.rooms.as_slice(),
            live_streams: &self.chat.live_streams,
            stream_playing: self.video.playing_stream_room(),
            overlay: self.chat.overlay(),
            image_modal,
            usernames: chat_usernames,
            countries: chat_countries,
            friend_user_ids: self.chat.friend_user_ids(),
            live_user_ids: &self.chat.live_user_ids,
            ignored_user_ids: self.chat.ignored_user_ids(),
            sticky_unread_dm: self.chat.sticky_unread_dm,
            message_reactions,
            message_gilds,
            inline_images: &self.chat.inline_image_cache,
            news_cards: self.chat.news.lounge_cards(),
            news_pictures: self.chat.news.pictures(),
            gallery_cards: self.gallery_cards.cards(),
            spar_cards: self.spar_cards.cards(),
            artboard_gated,
            afk_lines: &self.chat.afk_lines,
            device_left_at: self.chat.device_left_at(),
            unread_counts: &self.chat.unread_counts,
            room_last_message_at: &self.chat.room_last_message_at,
            favorite_room_ids: &self.profile_state.profile().favorite_room_ids,
            active_room_effects: self.shop_state.active_room_effects(),
            active_poll: selected_room_active_poll,
            collapsed_sections: &self.chat.collapsed_sections,
            selected_room_id: self.chat.selected_room_id,
            room_jump_active: self.chat.room_jump_active,
            room_section_prefix_armed: self.room_section_prefix_armed,
            rail_scroll_nudge: self.chat.rail_scroll_nudge(),
            selected_message_id: self.chat.selected_message_id,
            selected_image_message,
            reaction_picker_active: self.chat.is_reaction_leader_active(),
            highlighted_message_id: self.chat.highlighted_message_id,
            composer: self.chat.composer(),
            composing: self.chat.composing,
            current_user_id: self.user_id,
            show_flag_fallback: self.profile_state.profile().show_flag_fallback,
            cursor_visible: self.chat.cursor_visible(),
            mention_matches: &self.chat.mention_ac.matches,
            mention_selected: self.chat.mention_ac.selected,
            mention_active: self.chat.mention_ac.active,
            reply_author: self.chat.reply_target().map(|reply| reply.author.as_str()),
            is_editing: self.chat.edited_message_id.is_some(),
            bonsai_glyphs,
            ladder_marks,
            chat_badges,
            profile_award_badges,
            drunk_levels: &self.drunk_levels,
            name_flair: &self.name_flair,
            runner_looks: &self.runner_looks,
            away_user_ids: &self.away_user_ids,
            name_flicker,
            translations: &self.chat.translations,
            translation_hidden: &self.chat.translation_hidden,
            spoilers_revealed: &self.chat.spoilers_revealed,
            news_composer: self.chat.news.composer(),
            news_composing: self.chat.news.composing(),
            news_processing: self.chat.news.processing(),
            notifications_selected: self.chat.notifications_selected,
            notifications_unread_count: self.chat.notifications.unread_count(),
            notifications_view,
            voice_channels_by_room_id: &self.chat.voice_channels_by_room_id,
            voice_snapshot,
            voice_paired_cli_supports_voice: paired_cli_supports_voice,
            showcase_selected: self.chat.showcase_selected,
            showcase_unread_count,
            showcase_view,
            showcase_state: Some(&self.chat.showcase),
            work_selected: self.chat.work_selected,
            work_unread_count,
            work_view,
            work_state: Some(&self.chat.work),
            stream_room_drawn: Some(self.video.stream_row_drawn()),
            stream_video,
            stream_keys,
            keep_composer_focused: self.profile_state.profile().keep_composer_focused,
            composer_rect_slot: Some(&self.chat.last_composer_rect),
            composer_viewport_top_slot: Some(&self.chat.last_composer_viewport_top),
            chat_hit_slot: Some(&self.chat.last_chat_hit_layout),
            selection_scroll: Some(&self.chat.selection_scroll),
        };
        self.settings_modal_state
            .set_modal_width(settings_modal::ui::MODAL_WIDTH);
        let daily_chat_view =
            self.daily
                .board_chat_room_id()
                .map(|chat_room_id| chat::ui::EmbeddedRoomChatView {
                    messages_inset: 1,
                    title: "Match Chat",
                    messages: self.chat.messages_for_room(chat_room_id),
                    overlay: self.chat.overlay(),
                    image_modal,
                    rows_cache: &mut self.daily_chat_rows_cache,
                    rows_versions: chat::ui::ChatRowsVersions {
                        room_id: Some(chat_room_id),
                        room_version: self.chat.room_version(chat_room_id),
                        chat_ctx_epoch: self.chat.context_epoch(),
                        app_ctx_epoch: self.chat_ctx_epoch,
                    },
                    usernames: chat_usernames,
                    countries: chat_countries,
                    friend_user_ids: self.chat.friend_user_ids(),
                    live_user_ids: &self.chat.live_user_ids,
                    message_reactions,
                    message_gilds,
                    inline_images: &self.chat.inline_image_cache,
                    news_cards: self.chat.news.lounge_cards(),
                    news_pictures: self.chat.news.pictures(),
                    gallery_cards: self.gallery_cards.cards(),
                    spar_cards: self.spar_cards.cards(),
                    artboard_gated,
                    dividers: crate::app::chat::ui::ChatDividers {
                        afk_line: self.chat.afk_lines.get(&chat_room_id).copied(),
                        left_app: self.chat.device_left_at(),
                    },
                    current_user_id: self.user_id,
                    voice_channel_id: self
                        .chat
                        .voice_channels_by_room_id
                        .get(&chat_room_id)
                        .map(|channel| channel.id),
                    voice_snapshot,
                    voice_paired_cli_supports_voice: paired_cli_supports_voice,
                    show_flag_fallback: self.profile_state.profile().show_flag_fallback,
                    selected_message_id: self.chat.selected_message_id,
                    selected_image_message: self
                        .chat
                        .selected_message_has_inline_image_in_room(chat_room_id),
                    highlighted_message_id: self.chat.highlighted_message_id,
                    reaction_picker_active: self.chat.is_reaction_leader_active(),
                    composer: self.chat.composer(),
                    composer_inert: chat::ui::ComposerInert::No,
                    composing: self.chat.composing,
                    mention_matches: &self.chat.mention_ac.matches,
                    mention_selected: self.chat.mention_ac.selected,
                    mention_active: self.chat.mention_ac.active,
                    reply_author: self.chat.reply_target().map(|reply| reply.author.as_str()),
                    is_editing: self.chat.edited_message_id.is_some(),
                    bonsai_glyphs,
                    ladder_marks,
                    chat_badges,
                    profile_award_badges,
                    drunk_levels: &self.drunk_levels,
                    name_flair: &self.name_flair,
                    away_user_ids: &self.away_user_ids,
                    name_flicker,
                    translations: &self.chat.translations,
                    translation_hidden: &self.chat.translation_hidden,
                    spoilers_revealed: &self.chat.spoilers_revealed,
                    keep_composer_focused: self.profile_state.profile().keep_composer_focused,
                    composer_rect_slot: Some(&self.chat.last_composer_rect),
                    composer_viewport_top_slot: Some(&self.chat.last_composer_viewport_top),
                    chat_hit_slot: Some(&self.chat.last_chat_hit_layout),
                    selection_scroll: Some(&self.chat.selection_scroll),
                });
        let house_chat_view =
            self.house
                .chat_room_id()
                .map(|chat_room_id| chat::ui::EmbeddedRoomChatView {
                    messages_inset: 1,
                    title: "Table Chat",
                    messages: self.chat.messages_for_room(chat_room_id),
                    overlay: self.chat.overlay(),
                    image_modal,
                    rows_cache: &mut self.house_chat_rows_cache,
                    rows_versions: chat::ui::ChatRowsVersions {
                        room_id: Some(chat_room_id),
                        room_version: self.chat.room_version(chat_room_id),
                        chat_ctx_epoch: self.chat.context_epoch(),
                        app_ctx_epoch: self.chat_ctx_epoch,
                    },
                    usernames: chat_usernames,
                    countries: chat_countries,
                    friend_user_ids: self.chat.friend_user_ids(),
                    live_user_ids: &self.chat.live_user_ids,
                    message_reactions,
                    message_gilds,
                    inline_images: &self.chat.inline_image_cache,
                    news_cards: self.chat.news.lounge_cards(),
                    news_pictures: self.chat.news.pictures(),
                    gallery_cards: self.gallery_cards.cards(),
                    spar_cards: self.spar_cards.cards(),
                    artboard_gated,
                    dividers: crate::app::chat::ui::ChatDividers {
                        afk_line: self.chat.afk_lines.get(&chat_room_id).copied(),
                        left_app: self.chat.device_left_at(),
                    },
                    current_user_id: self.user_id,
                    voice_channel_id: self
                        .chat
                        .voice_channels_by_room_id
                        .get(&chat_room_id)
                        .map(|channel| channel.id),
                    voice_snapshot,
                    voice_paired_cli_supports_voice: paired_cli_supports_voice,
                    show_flag_fallback: self.profile_state.profile().show_flag_fallback,
                    selected_message_id: self.chat.selected_message_id,
                    selected_image_message: self
                        .chat
                        .selected_message_has_inline_image_in_room(chat_room_id),
                    highlighted_message_id: self.chat.highlighted_message_id,
                    reaction_picker_active: self.chat.is_reaction_leader_active(),
                    composer: self.chat.composer(),
                    composer_inert: chat::ui::ComposerInert::No,
                    composing: self.chat.composing,
                    mention_matches: &self.chat.mention_ac.matches,
                    mention_selected: self.chat.mention_ac.selected,
                    mention_active: self.chat.mention_ac.active,
                    reply_author: self.chat.reply_target().map(|reply| reply.author.as_str()),
                    is_editing: self.chat.edited_message_id.is_some(),
                    bonsai_glyphs,
                    ladder_marks,
                    chat_badges,
                    profile_award_badges,
                    drunk_levels: &self.drunk_levels,
                    name_flair: &self.name_flair,
                    away_user_ids: &self.away_user_ids,
                    name_flicker,
                    translations: &self.chat.translations,
                    translation_hidden: &self.chat.translation_hidden,
                    spoilers_revealed: &self.chat.spoilers_revealed,
                    keep_composer_focused: self.profile_state.profile().keep_composer_focused,
                    composer_rect_slot: Some(&self.chat.last_composer_rect),
                    composer_viewport_top_slot: Some(&self.chat.last_composer_viewport_top),
                    chat_hit_slot: Some(&self.chat.last_chat_hit_layout),
                    selection_scroll: Some(&self.chat.selection_scroll),
                });
        // The world's chat on the realm board, while it is up; hidden, the
        // frame title counts what has been said since (`chat_title_unread`).
        let realm_chat = match (self.realm.chat_room_id(), self.realm.shown_chat_room_id()) {
            (None, _) => crate::app::door::realm::ui::RealmChatPane::Absent,
            (Some(_), None) => crate::app::door::realm::ui::RealmChatPane::Hidden,
            (Some(_), Some(chat_room_id)) => crate::app::door::realm::ui::RealmChatPane::Shown(
                Box::new(chat::ui::EmbeddedRoomChatView {
                    messages_inset: 1,
                    title: "Realm Chat",
                    messages: self.chat.messages_for_room(chat_room_id),
                    overlay: self.chat.overlay(),
                    image_modal,
                    rows_cache: &mut self.realm_chat_rows_cache,
                    rows_versions: chat::ui::ChatRowsVersions {
                        room_id: Some(chat_room_id),
                        room_version: self.chat.room_version(chat_room_id),
                        chat_ctx_epoch: self.chat.context_epoch(),
                        app_ctx_epoch: self.chat_ctx_epoch,
                    },
                    usernames: chat_usernames,
                    countries: chat_countries,
                    friend_user_ids: self.chat.friend_user_ids(),
                    live_user_ids: &self.chat.live_user_ids,
                    message_reactions,
                    message_gilds,
                    inline_images: &self.chat.inline_image_cache,
                    news_cards: self.chat.news.lounge_cards(),
                    news_pictures: self.chat.news.pictures(),
                    gallery_cards: self.gallery_cards.cards(),
                    spar_cards: self.spar_cards.cards(),
                    artboard_gated,
                    dividers: crate::app::chat::ui::ChatDividers {
                        afk_line: self.chat.afk_lines.get(&chat_room_id).copied(),
                        left_app: self.chat.device_left_at(),
                    },
                    current_user_id: self.user_id,
                    voice_channel_id: self
                        .chat
                        .voice_channels_by_room_id
                        .get(&chat_room_id)
                        .map(|channel| channel.id),
                    voice_snapshot,
                    voice_paired_cli_supports_voice: paired_cli_supports_voice,
                    show_flag_fallback: self.profile_state.profile().show_flag_fallback,
                    selected_message_id: self.chat.selected_message_id,
                    selected_image_message: self
                        .chat
                        .selected_message_has_inline_image_in_room(chat_room_id),
                    highlighted_message_id: self.chat.highlighted_message_id,
                    reaction_picker_active: self.chat.is_reaction_leader_active(),
                    composer: self.chat.composer(),
                    composer_inert: chat::ui::ComposerInert::No,
                    composing: self.chat.composing,
                    mention_matches: &self.chat.mention_ac.matches,
                    mention_selected: self.chat.mention_ac.selected,
                    mention_active: self.chat.mention_ac.active,
                    reply_author: self.chat.reply_target().map(|reply| reply.author.as_str()),
                    is_editing: self.chat.edited_message_id.is_some(),
                    bonsai_glyphs,
                    ladder_marks,
                    chat_badges,
                    profile_award_badges,
                    drunk_levels: &self.drunk_levels,
                    name_flair: &self.name_flair,
                    away_user_ids: &self.away_user_ids,
                    name_flicker,
                    translations: &self.chat.translations,
                    translation_hidden: &self.chat.translation_hidden,
                    spoilers_revealed: &self.chat.spoilers_revealed,
                    keep_composer_focused: self.profile_state.profile().keep_composer_focused,
                    composer_rect_slot: Some(&self.chat.last_composer_rect),
                    composer_viewport_top_slot: Some(&self.chat.last_composer_viewport_top),
                    chat_hit_slot: Some(&self.chat.last_chat_hit_layout),
                    selection_scroll: Some(&self.chat.selection_scroll),
                }),
            ),
        };
        // The watch chat: the column beside the watched screen for a
        // watcher, over their own game for the player, while F4 has it up.
        let watch_chat_view =
            watch_chat_room_id.map(|chat_room_id| chat::ui::EmbeddedRoomChatView {
                messages_inset: 1,
                title: "Watch Chat",
                messages: self.chat.messages_for_room(chat_room_id),
                overlay: self.chat.overlay(),
                image_modal,
                rows_cache: &mut self.watch_chat_rows_cache,
                rows_versions: chat::ui::ChatRowsVersions {
                    room_id: Some(chat_room_id),
                    room_version: self.chat.room_version(chat_room_id),
                    chat_ctx_epoch: self.chat.context_epoch(),
                    app_ctx_epoch: self.chat_ctx_epoch,
                },
                usernames: chat_usernames,
                countries: chat_countries,
                friend_user_ids: self.chat.friend_user_ids(),
                live_user_ids: &self.chat.live_user_ids,
                message_reactions,
                message_gilds,
                inline_images: &self.chat.inline_image_cache,
                news_cards: self.chat.news.lounge_cards(),
                news_pictures: self.chat.news.pictures(),
                gallery_cards: self.gallery_cards.cards(),
                spar_cards: self.spar_cards.cards(),
                artboard_gated,
                dividers: crate::app::chat::ui::ChatDividers {
                    afk_line: self.chat.afk_lines.get(&chat_room_id).copied(),
                    left_app: self.chat.device_left_at(),
                },
                current_user_id: self.user_id,
                voice_channel_id: self
                    .chat
                    .voice_channels_by_room_id
                    .get(&chat_room_id)
                    .map(|channel| channel.id),
                voice_snapshot,
                voice_paired_cli_supports_voice: paired_cli_supports_voice,
                show_flag_fallback: self.profile_state.profile().show_flag_fallback,
                selected_message_id: self.chat.selected_message_id,
                selected_image_message: self
                    .chat
                    .selected_message_has_inline_image_in_room(chat_room_id),
                highlighted_message_id: self.chat.highlighted_message_id,
                reaction_picker_active: self.chat.is_reaction_leader_active(),
                composer: self.chat.composer(),
                composer_inert: chat::ui::ComposerInert::No,
                composing: self.chat.composing,
                mention_matches: &self.chat.mention_ac.matches,
                mention_selected: self.chat.mention_ac.selected,
                mention_active: self.chat.mention_ac.active,
                reply_author: self.chat.reply_target().map(|reply| reply.author.as_str()),
                is_editing: self.chat.edited_message_id.is_some(),
                bonsai_glyphs,
                ladder_marks,
                chat_badges,
                profile_award_badges,
                drunk_levels: &self.drunk_levels,
                name_flair: &self.name_flair,
                away_user_ids: &self.away_user_ids,
                name_flicker,
                translations: &self.chat.translations,
                translation_hidden: &self.chat.translation_hidden,
                spoilers_revealed: &self.chat.spoilers_revealed,
                keep_composer_focused: self.profile_state.profile().keep_composer_focused,
                composer_rect_slot: Some(&self.chat.last_composer_rect),
                composer_viewport_top_slot: Some(&self.chat.last_composer_viewport_top),
                chat_hit_slot: Some(&self.chat.last_chat_hit_layout),
                selection_scroll: Some(&self.chat.selection_scroll),
            });
        // Every chat tile draws a composer, focused or not: an input box
        // that appears and disappears as the focus walks moves every row
        // under the reader. Only the active tile's composer is live, so the
        // rest measure this empty one and keep a fixed height.
        let idle_composer = ratatui_textarea::TextArea::default();
        let home_chat_tiles: Vec<crate::app::zen::ui::ZenChatTile<'_>> = home_chat_rooms
            .iter()
            .zip(home_room_labels.iter())
            .zip(self.home_chat_rows_caches.iter_mut())
            .enumerate()
            .map(|(index, ((source, label), rows_cache))| {
                use crate::app::zen::{state::ChatTileSource, ui::ChatTileView};
                let active = Some(index) == home_active_chat;
                let view = match *source {
                    None => None,
                    // A tile that only watches: the scroll the list carries
                    // between draws is the page's, the two windows differ.
                    Some(ChatTileSource::News) => {
                        Some(ChatTileView::News(chat::news::ui::ArticleListView {
                            scroll: None,
                            ..news_list_view()
                        }))
                    }
                    Some(ChatTileSource::Room(chat_room_id)) => {
                        Some(ChatTileView::Room(chat::ui::EmbeddedRoomChatView {
                            // The tile's border is already the column of air.
                            messages_inset: 0,
                            title: label.as_str(),
                            messages: self.chat.messages_for_room(chat_room_id),
                            overlay: if active { self.chat.overlay() } else { None },
                            image_modal: if active { image_modal } else { None },
                            rows_cache,
                            rows_versions: chat::ui::ChatRowsVersions {
                                room_id: Some(chat_room_id),
                                room_version: self.chat.room_version(chat_room_id),
                                chat_ctx_epoch: self.chat.context_epoch(),
                                app_ctx_epoch: self.chat_ctx_epoch,
                            },
                            usernames: chat_usernames,
                            countries: chat_countries,
                            friend_user_ids: self.chat.friend_user_ids(),
                            live_user_ids: &self.chat.live_user_ids,
                            message_reactions,
                            message_gilds,
                            inline_images: &self.chat.inline_image_cache,
                            news_cards: self.chat.news.lounge_cards(),
                            news_pictures: self.chat.news.pictures(),
                            gallery_cards: self.gallery_cards.cards(),
                            spar_cards: self.spar_cards.cards(),
                            artboard_gated,
                            dividers: crate::app::chat::ui::ChatDividers {
                                afk_line: self.chat.afk_lines.get(&chat_room_id).copied(),
                                left_app: self.chat.device_left_at(),
                            },
                            current_user_id: self.user_id,
                            voice_channel_id: self
                                .chat
                                .voice_channels_by_room_id
                                .get(&chat_room_id)
                                .map(|channel| channel.id),
                            voice_snapshot,
                            voice_paired_cli_supports_voice: paired_cli_supports_voice,
                            show_flag_fallback: self.profile_state.profile().show_flag_fallback,
                            selected_message_id: if active {
                                self.chat.selected_message_id
                            } else {
                                None
                            },
                            selected_image_message: active
                                && self
                                    .chat
                                    .selected_message_has_inline_image_in_room(chat_room_id),
                            highlighted_message_id: if active {
                                self.chat.highlighted_message_id
                            } else {
                                None
                            },
                            reaction_picker_active: active && self.chat.is_reaction_leader_active(),
                            composer: if active {
                                self.chat.composer()
                            } else {
                                &idle_composer
                            },
                            composer_inert: match active {
                                true => chat::ui::ComposerInert::No,
                                false => chat::ui::ComposerInert::ZenTile,
                            },
                            composing: active && self.chat.composing,
                            mention_matches: &self.chat.mention_ac.matches,
                            mention_selected: self.chat.mention_ac.selected,
                            mention_active: active && self.chat.mention_ac.active,
                            reply_author: if active {
                                self.chat.reply_target().map(|reply| reply.author.as_str())
                            } else {
                                None
                            },
                            is_editing: active && self.chat.edited_message_id.is_some(),
                            bonsai_glyphs,
                            ladder_marks,
                            chat_badges,
                            profile_award_badges,
                            drunk_levels: &self.drunk_levels,
                            name_flair: &self.name_flair,
                            away_user_ids: &self.away_user_ids,
                            name_flicker,
                            translations: &self.chat.translations,
                            translation_hidden: &self.chat.translation_hidden,
                            spoilers_revealed: &self.chat.spoilers_revealed,
                            keep_composer_focused: self
                                .profile_state
                                .profile()
                                .keep_composer_focused,
                            composer_rect_slot: active.then_some(&self.chat.last_composer_rect),
                            composer_viewport_top_slot: active
                                .then_some(&self.chat.last_composer_viewport_top),
                            chat_hit_slot: active.then_some(&self.chat.last_chat_hit_layout),
                            selection_scroll: active.then_some(&self.chat.selection_scroll),
                        }))
                    }
                };
                // The headline pinned to the room the tile shows. The
                // active tile shows the rail's selection (as its label
                // does), and it is the one tile `o` works on.
                let pin_room = match active {
                    true => match self.chat.synthetic_entry_selected() {
                        true => None,
                        false => self.chat.selected_room_id,
                    },
                    false => source.and_then(ChatTileSource::room_id),
                };
                crate::app::zen::ui::ZenChatTile {
                    label: label.clone(),
                    pin: pin_room
                        .and_then(|room_id| self.chat.pin_in_room(room_id))
                        .map(|pin| chat::ui::PinTitle {
                            line: pin.line.as_str(),
                            keyed: active,
                        }),
                    stream_badge: source
                        .and_then(ChatTileSource::room_id)
                        .and_then(|room_id| {
                            self.chat
                                .live_streams
                                .iter()
                                .find(|stream| stream.room_id == room_id)
                                .map(chat::ui::stream_count_badge)
                        }),
                    view,
                }
            })
            .collect();

        let home_pet_strip = pet_out.then_some(crate::app::pet::ui::PetView {
            state: &self.pet_state,
            pet_rect_slot: Some(&self.last_pet_rect),
            frame_slot: Some(&self.last_pet_frame),
        });
        let arcade_pet = pet_out.then(|| self.pet_state.portrait());
        // The clubhouse has no chat panel: #lounge messages float over their
        // authors' heads and the shared composer block pins to the bottom.
        // Both are only assembled while that screen is up.
        let clubhouse_lounge_id = if screen == Screen::Clubhouse {
            self.chat.lounge_room_id()
        } else {
            None
        };
        let clubhouse_lounge_messages: &[late_core::models::chat_message::ChatMessage] =
            clubhouse_lounge_id
                .map(|lounge_id| self.chat.messages_for_room(lounge_id))
                .unwrap_or(&[]);
        // The bar out back is the same shape: its hidden room's tail on the
        // wall, and the composer only once this session holds a stool.
        let nightcap_room_id = if screen == Screen::Nightcap {
            self.chat.nightcap_room_id()
        } else {
            None
        };
        let nightcap_messages: &[late_core::models::chat_message::ChatMessage] = nightcap_room_id
            .map(|room_id| self.chat.messages_for_room(room_id))
            .unwrap_or(&[]);
        let embedded_composer_room = match screen {
            Screen::Clubhouse => clubhouse_lounge_id,
            Screen::Nightcap => nightcap_room_id.filter(|_| self.nightcap.compose_allowed()),
            _ => None,
        };
        let embedded_composer = embedded_composer_room.map(|_| chat::ui::ComposerBlockView {
            composer: self.chat.composer(),
            composing: self.chat.composing,
            selected_message: false,
            selected_image_message: false,
            reaction_picker_active: false,
            reply_author: self.chat.reply_target().map(|reply| reply.author.as_str()),
            is_editing: self.chat.edited_message_id.is_some(),
            mention_active: self.chat.mention_ac.active,
            mention_matches: &self.chat.mention_ac.matches,
            mention_selected: self.chat.mention_ac.selected,
            keep_composer_focused: self.profile_state.profile().keep_composer_focused,
            inert: chat::ui::ComposerInert::No,
            idle_hint: chat::ui::ComposerIdleHint::Scene,
        });
        let (clubhouse_composer, nightcap_composer) = match screen {
            Screen::Clubhouse => (embedded_composer, None),
            Screen::Nightcap => (None, embedded_composer),
            _ => (None, None),
        };
        let mut terminal_image_frame = TerminalImageFrame::default();

        // Persistent raster cleanup, pre-frame phase. iTerm2/Sixel — unlike
        // Kitty — have no delete-by-id protocol, so prior pixels can persist
        // until the covered cells are rewritten. Compute
        // the wipe HERE so the bytes land in `shared` BEFORE ratatui's frame
        // diff. ratatui's normal cell writes then overwrite the wiped area
        // with the correct new content. See `pre_frame_persistent_raster_wipe_bytes`.
        //
        // Read each modal flag individually instead of passing `self` to a
        // helper — `dashboard_view` already holds `&mut self.dashboard_chat_rows_cache`
        // so the borrow checker rejects an `&self` reborrow here.
        let image_modal_msg_id = self.chat.image_modal().map(|m| m.message_id);
        let overlay_blocks_raster = self.show_settings
            || self.show_quit_confirm
            || self.show_mod_modal
            || self.show_hub_modal
            || self.show_profile_modal
            || self.show_sheet_modal
            || self.show_poll_modal
            || self.show_gild_modal
            || self.chat.cyberspace.modal_active()
            || self.show_bonsai_modal
            || self.show_pet_modal
            || self.show_aquarium_modal
            || self.show_lobby_modal
            || self.paper.modal_visible()
            || self.comeback.is_open()
            || self.clubhouse.whats_next.is_some()
            || self.show_help
            || self.show_ultimate_modal
            || self.show_splash
            || screensaver.is_some()
            || news_reader.is_some()
            || piece_modal.is_some()
            || video_modal.is_some()
            || self.icon_picker_open
            || self.room_search_modal_state.is_open()
            || self.booth_modal_state.is_open()
            || self.stations_modal_state.is_open()
            || self.stream_modal.is_some()
            || self.chat.history_modal.is_open();
        let suppress_new_raster = self.show_settings
            || self.show_mod_modal
            || self.show_hub_modal
            || self.show_profile_modal
            || self.show_sheet_modal
            || self.show_poll_modal
            || self.show_gild_modal
            || self.chat.cyberspace.modal_active()
            || self.show_bonsai_modal
            || self.show_pet_modal
            || self.show_aquarium_modal
            || self.show_lobby_modal
            || self.paper.modal_visible()
            || self.comeback.is_open()
            || self.clubhouse.whats_next.is_some()
            || self.show_help
            || self.show_ultimate_modal
            || self.show_splash
            || screensaver.is_some()
            || news_reader.is_some()
            || piece_modal.is_some()
            || video_modal.is_some()
            || self.icon_picker_open
            || self.room_search_modal_state.is_open()
            || self.booth_modal_state.is_open()
            || self.stations_modal_state.is_open()
            || self.stream_modal.is_some()
            || self.chat.history_modal.is_open();
        // The chess boards' piece images need no tag: the cells a piece
        // leaves are redrawn inside the frame (`redraw_vacated_persistent_raster`
        // below). The slot stays for a raster whose pixels must go before
        // the frame draws.
        let non_modal_image_tag: Option<u64> = None;
        let pre_wipe = self
            .terminal_image_render_state
            .pre_frame_persistent_raster_wipe_bytes(
                image_modal_msg_id,
                overlay_blocks_raster,
                screen as u16,
                non_modal_image_tag,
                terminal_image_protocol,
            );
        if !pre_wipe.is_empty() {
            use std::io::Write;
            let _ = self.shared.write_all(&pre_wipe);
        }

        let zork_live = self
            .zork_state
            .as_ref()
            .is_some_and(|state| state.is_running());
        let terminal = &mut self.terminal;
        // Taken out so the draw dispatch can hold &mut and call set_viewport
        // with the exact content_area before blitting.
        let mut rebels_state_taken = self.rebels_state.take();
        let mut nethack_state_taken = self.nethack_state.take();
        let mut dcss_state_taken = self.dcss_state.take();
        let mut brogue_state_taken = self.brogue_state.take();
        let mut usurper_state_taken = self.usurper_state.take();
        let mut dopewars_state_taken = self.dopewars_state.take();
        let mut bashquest_state_taken = self.bashquest_state.take();
        let mut codekeep_state_taken = self.codekeep_state.take();
        let mut zork_state_taken = self.zork_state.take();

        let draw_result = terminal
            .draw(|frame| {
                Self::draw(
                    frame,
                    area,
                    screen,
                    DrawContext {
                        calendar: &self.calendar,
                        dashboard_view,
                        chat_view,
                        arcade: self.arcade,
                        title_offers_hop,
                        door_delete_confirm: self.door_delete_confirm,
                        usernames: chat_usernames,
                        daily_chat_view,
                        house: &self.house,
                        house_chat_view,
                        games_hub_roster,
                        games_hub_selected: self.games_hub_state.selected(games_hub_roster),
                        games_hub_scroll: self.games_hub_state.scroll(),
                        games_hub_max_scroll: self.games_hub_state.max_scroll(),
                        payout_timers: self.games_hub_state.timers().map(|timers| {
                            crate::app::games::chips::cooldown::CooldownView {
                                timers,
                                now: chrono::Utc::now(),
                            }
                        }),
                        door_rc_modal: self
                            .door_rc_modal
                            .map(|game| (game, self.door_rcs.get(&game).map(String::as_str))),
                        rebels_enabled: self.rebels_enabled,
                        nethack_enabled: self.nethack_enabled,
                        dcss_enabled: self.dcss_enabled,
                        brogue_enabled: self.brogue_enabled,
                        usurper_enabled: self.usurper_enabled,
                        dopewars_enabled: self.dopewars_enabled,
                        bashquest_enabled: self.bashquest_enabled,
                        codekeep_enabled: self.codekeep_enabled,
                        zork_enabled: self.zork_enabled,
                        lateania_state: self.lateania_state.as_ref(),
                        lateania_online: self.lateania_service.player_count(),
                        lateania_slots: self.lateania_service.character_slots(self.user_id),
                        lateania_slot_cursor: self.lateania_slot_cursor,
                        lateania_live,
                        realm_live,
                        nethack_live,
                        dcss_live,
                        brogue_live,
                        zork_live,
                        darkroom_live,
                        greendragon_live,
                        spectate_state: self.spectate_state.as_ref(),
                        live_rows,
                        own_watchers,
                        held_watchers,
                        watch_chat_view,
                        own_chat_open,
                        foreground_overlay_open,
                        chat_title_unread,
                        own_suggestion,
                        greendragon_state: self.greendragon_state.as_ref(),
                        darkroom_state: self.darkroom_state.as_ref(),
                        rebels_state: rebels_state_taken.as_mut(),
                        nethack_state: nethack_state_taken.as_mut(),
                        dcss_state: dcss_state_taken.as_mut(),
                        brogue_state: brogue_state_taken.as_mut(),
                        usurper_state: usurper_state_taken.as_mut(),
                        dopewars_state: dopewars_state_taken.as_mut(),
                        bashquest_state: bashquest_state_taken.as_mut(),
                        codekeep_state: codekeep_state_taken.as_mut(),
                        zork_state: zork_state_taken.as_mut(),
                        terminal_image_protocol,
                        twenty_forty_eight_state: &self.twenty_forty_eight_state,
                        tetris_state: &self.tetris_state,
                        snake_state: &self.snake_state,
                        rubiks_cube_state: &self.rubiks_cube_state,
                        session_daily_wins: &self.session_daily_wins,
                        sliding_puzzle_state: &self.sliding_puzzle_state,
                        le_word_state: &self.le_word_state,
                        traffic_state: &self.traffic_state,
                        sudoku_state: &self.sudoku_state,
                        nonogram_state: &self.nonogram_state,
                        solitaire_state: &self.solitaire_state,
                        minesweeper_state: &self.minesweeper_state,
                        netwalk_state: &self.netwalk_state,
                        chess_puzzle_state: &self.chess_puzzle_state,
                        word_wheel_state: &self.word_wheel_state,
                        quartets_state: &self.quartets_state,
                        dartboard_state: self.dartboard_state.as_ref(),
                        scratchpad: self.scratchpad.as_ref(),
                        directory_state: &self.directory_state,
                        jobs_state: &self.jobs,
                        viewer_langs: &self.profile_state.profile().langs,
                        viewer_has_country: self.profile_state.profile().country.is_some(),
                        clubhouse_state: &self.clubhouse,
                        clubhouse_own_username: self.profile_state.profile().username.as_str(),
                        nightcap_state: &self.nightcap,
                        clubhouse_name_flair: &self.name_flair,
                        clubhouse_lounge_messages,
                        clubhouse_graybeard_id: self.clubhouse_graybeard_id,
                        clubhouse_bot_id: self.clubhouse_bot_id,
                        clubhouse_composer,
                        nightcap_messages,
                        nightcap_composer,
                        drunk_levels: &self.drunk_levels,
                        city_state: &self.city,
                        city_look: self
                            .runner_looks
                            .get(&self.user_id)
                            .map(|entry| &entry.look),
                        city_sheet: self.fight.sheet.as_ref(),
                        city_scene: self.fight.scene.as_ref(),
                        city_picker: self.fight.picker.as_ref(),
                        city_lookout: &self.fight.lookout,
                        city_till: self.fight.till.as_deref(),
                        city_tailor: crate::app::deadchannel::tailor::ui::MirrorView {
                            draft: self.tailor.draft.as_ref(),
                            word: self.tailor.word.as_deref(),
                            changed: self.tailor.changed(),
                            saving: self.tailor.saving,
                        },
                        city_poster: crate::app::deadchannel::poster::ui::PosterView {
                            bench: &self.poster.bench,
                            hung: self.poster.hung,
                            writing: self.poster.writing,
                            word: self.poster.word.as_deref(),
                        },
                        city_ring: crate::app::deadchannel::ring::ui::RingView::new(
                            &self.ring,
                            &self.presence.records,
                            &self.runner_looks,
                            &self.away_user_ids,
                            self.user_id,
                            self.fight.sheet.as_ref(),
                        ),
                        city_guide: &self.guide.state,
                        city_street: &self.street.view,
                        city_own_user_id: self.user_id,
                        city_runner_looks: &self.runner_looks,
                        clubhouse_overlay: self.chat.overlay(),
                        artboard_interacting: self.artboard_interacting,
                        artboard_disclaimer_visible,
                        artboard_disclaimer_choices: &self.artboard_disclaimer_choices,
                        leaderboard: &self.leaderboard,
                        now_playing: now_playing.as_ref(),
                        paired_client: paired_client.as_ref(),
                        radio_nudge: radio_nudge.as_deref(),
                        eq_state,
                        clock: &clock,
                        bonsai: &self.bonsai,
                        banner: banner.as_ref(),
                        is_admin: self.is_admin,
                        is_moderator: self.is_moderator,
                        show_settings: self.show_settings,
                        settings_modal_state: &self.settings_modal_state,
                        show_quit_confirm: self.show_quit_confirm,
                        quit_confirm_can_restart,
                        show_mod_modal: self.show_mod_modal,
                        show_hub_modal: self.show_hub_modal,
                        aquarium_state: &self.aquarium_state,
                        aquarium_care: &self.aquarium_care,
                        field: &self.field,
                        leaderboard_page: &self.leaderboard_page,
                        quest_state: &self.quest_state,
                        shop_state: &self.shop_state,
                        mod_modal_state: &self.mod_modal_state,
                        show_profile_modal: self.show_profile_modal,
                        profile_modal_state: &self.profile_modal_state,
                        is_runner,
                        show_sheet_modal: self.show_sheet_modal,
                        sheet_modal_state: &self.sheet_modal_state,
                        show_poll_modal: self.show_poll_modal,
                        poll_modal_state: &self.poll_modal_state,
                        show_gild_modal: self.show_gild_modal,
                        gild_modal_state: &self.gild_modal_state,
                        cyberspace_modal: self
                            .chat
                            .cyberspace
                            .modal_active()
                            .then_some(&self.chat.cyberspace),
                        show_bonsai_modal: self.show_bonsai_modal,
                        pet_care: self.show_pet_modal.then_some(crate::app::pet::ui::PetView {
                            state: &self.pet_state,
                            pet_rect_slot: Some(&self.last_pet_rect),
                            frame_slot: Some(&self.last_pet_frame),
                        }),
                        pet_spar_sheet: self.spar_cards.sheet(),
                        roam_pet: (pet_out && !self.show_pet_modal).then_some(
                            crate::app::pet::ui::PetView {
                                state: &self.pet_state,
                                pet_rect_slot: Some(&self.last_pet_rect),
                                frame_slot: Some(&self.last_pet_frame),
                            },
                        ),
                        reef_view: self.show_aquarium_modal.then_some(
                            crate::app::hub::aquarium::ui::TankView {
                                state: &self.aquarium_state,
                                care: &self.aquarium_care,
                            },
                        ),
                        show_lobby_modal: self.show_lobby_modal,
                        lobby: &self.lobby,
                        daily: &self.daily,
                        realm: &self.realm,
                        realm_chat: Some(realm_chat),
                        paper_modal: self.paper.modal.as_ref(),
                        stream_modal: self.stream_modal.as_ref(),
                        show_help: self.show_help,
                        usermap: &mut self.usermap,
                        help_modal_state: &self.help_modal_state,
                        show_ultimate_modal: self.show_ultimate_modal,
                        ultimate_state: &self.ultimate_state,
                        show_splash: self.show_splash,
                        screensaver,
                        ascii_clock,
                        splash_ticks: self.splash_ticks,
                        splash_hint: &self.splash_hint,
                        splash_piece: self.splash_piece.as_ref(),
                        whisper: crate::app::deadchannel::haunt::ui::whisper_frame_for(
                            &self.haunt,
                            self.splash_ticks,
                            &self.splash_hint,
                        ),
                        breakthrough: crate::app::deadchannel::haunt::ui::breakthrough_frame_for(
                            &self.haunt,
                            self.marquee_tick,
                        ),
                        listen_url: &listen_url,
                        comeback: self.comeback.open(),
                        hears_music,
                        room_search_modal_open: self.room_search_modal_state.is_open(),
                        room_search_modal_state: &self.room_search_modal_state,
                        room_info_modal_open: self.room_info_modal_state.is_open(),
                        room_info_modal_state: &self.room_info_modal_state,
                        directory_editor: &self.directory_editor,
                        tag_picker: &self.tag_picker,
                        piece_picker: &self.piece_picker,
                        showcase_items: self.chat.showcase.all_items(),
                        booth_modal_open: self.booth_modal_state.is_open(),
                        booth_modal_state: &self.booth_modal_state,
                        booth_snapshot: self.audio.queue_snapshot(),
                        queue_picture,
                        booth_favorites: self.audio.booth_favorites(),
                        booth_submit_enabled: self.audio.booth_submit_enabled(),
                        stations_modal_open: self.stations_modal_state.is_open(),
                        stations_modal_state: &self.stations_modal_state,
                        stations_rows,
                        youtube_source_count: self.audio.youtube_source_count(),
                        radio_source_count: self.audio.radio_source_count(),
                        paired_source: self.paired_source,
                        selected_radio_station,
                        radio_slots: self.radio_slots,
                        radio_now_playing: radio_now_playing.as_deref(),
                        online_count,
                        marquee_tick: self.marquee_tick,
                        chat_state: &self.chat,
                        user_id: self.user_id,
                        news_reader,
                        piece_modal,
                        video_modal,
                        video_sound,
                        is_draining: self.is_draining.load(std::sync::atomic::Ordering::Relaxed),
                        icon_picker_open: self.icon_picker_open,
                        icon_picker_state: &self.icon_picker_state,
                        icon_catalog: self.icon_catalog.as_ref(),
                        statusline_components,
                        status_data: crate::app::statusline::data::StatusData {
                            clock_24: &status_clock_24,
                            clock_ampm: &status_clock_ampm,
                            hour: chrono::Timelike::hour(&status_local_now),
                            date_short: &status_date_short,
                            date_full: &status_date_full,
                            date_iso: &status_date_iso,
                            chip_balance: self.chip_balance,
                            mentions_unread: self.chat.notifications.unread_count(),
                            dms_unread: self.chat.unread_dm_count(),
                            pot_size: self.pot_view.open.then_some(self.pot_view.size),
                            pot_draws_in: self
                                .pot_view
                                .open
                                .then_some(self.pot_view.draws_in.as_str()),
                            online_count,
                            turns_waiting: self.daily.my_turn_matches().len(),
                            station_name: status_station_name,
                            station_track: status_station_track,
                            quests_open_daily: status_quests_daily,
                            quests_open_weekly: status_quests_weekly,
                            care_due: home_care.due_count(),
                            voice: voice_badge.as_deref(),
                            live: status_live.as_deref(),
                            username: self.profile_state.profile().username.as_str(),
                        },
                        status_hits: &self.last_status_hits,
                        home_selected,
                        home: rice,
                        home_layouts: &self.home_layouts,
                        layout_list: self.layout_list.as_ref(),
                        home_chat_tiles,
                        home_now,
                        home_pet_strip,
                        arcade_pet,
                        home_active_friends: &self.active_friends,
                        home_board_day,
                        pulse_history: self.presence.history.clone(),
                        home_only_labels,
                        own_chat_hit: &self.own_chat_hit,
                    },
                    &mut terminal_image_frame,
                );
                for effect in ultimate_effects {
                    crate::app::ultimates::apply_ultimate_postprocess(frame.buffer_mut(), effect);
                }
                self.terminal_image_render_state
                    .redraw_vacated_persistent_raster(
                        frame.buffer_mut(),
                        &terminal_image_frame,
                        suppress_new_raster,
                    );
            })
            .context("failed to draw frame");

        self.rebels_state = rebels_state_taken;
        self.nethack_state = nethack_state_taken;
        self.dcss_state = dcss_state_taken;
        self.brogue_state = brogue_state_taken;
        self.usurper_state = usurper_state_taken;
        self.dopewars_state = dopewars_state_taken;
        self.bashquest_state = bashquest_state_taken;
        self.codekeep_state = codekeep_state_taken;
        self.zork_state = zork_state_taken;
        draw_result?;
        // The queue's picture comes down first: its hide reaches the CLI
        // before the play that takes the screen from it.
        crate::app::audio::picture::sync(self, crate::app::audio::picture::SeatStep::Hides);
        // The draw recorded the watch player's body; the paired CLI hears
        // about any play, move, or stop that implies.
        crate::app::video::svc::sync(self);
        // And it comes back last, behind the stop that frees the screen.
        crate::app::audio::picture::sync(self, crate::app::audio::picture::SeatStep::Places);

        // Feed the modal's image capacity (recorded during draw) back into
        // chat state so the next frame's Sixel fetch encodes to fit.
        self.chat
            .set_image_modal_capacity(terminal_image_frame.modal_capacity());

        let image_commands = self.terminal_image_render_state.build_commands(
            terminal_image_protocol,
            &terminal_image_frame,
            suppress_new_raster,
        );
        self.pending_terminal_commands.extend(image_commands);

        // Emit OSC 52 clipboard sequence if a copy was requested.
        // Format: \x1b]52;c;<base64>\x07
        if let Some(text) = self.pending_clipboard.take() {
            use base64::Engine;
            let encoded = base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
            self.pending_terminal_commands
                .push(format!("\x1b]52;c;{}\x07", encoded).into_bytes());
        }

        // Emit OSC 777/OSC 9 desktop notifications queued by producers this
        // tick; the outbox applies notify_kinds, cooldown, format, and bell.
        if let Some(payload) = self.notify_outbox.drain(self.profile_state.profile()) {
            self.pending_terminal_commands.push(payload);
        }

        Ok(self.shared.take())
    }

    fn active_banner(&self) -> Option<&Banner> {
        self.banner.as_ref().filter(|b| b.is_active())
    }

    fn draw(
        frame: &mut Frame,
        area: Rect,
        screen: Screen,
        mut ctx: DrawContext<'_>,
        terminal_images: &mut TerminalImageFrame,
    ) {
        if ctx.show_splash {
            // No status bars on the splash: keep the click slots in step with
            // what is actually on screen.
            ctx.status_hits.borrow_mut().clear();
            let msg = "take a break, grab a coffee";
            // Animate typing the message (1 char per tick instead of 1 char per 2 ticks)
            let len = msg.len();
            let visible_len = ctx.splash_ticks.max(1).min(len);
            let mut text = msg[..visible_len].to_string();

            if visible_len < len {
                if ctx.splash_ticks % 4 < 2 {
                    text.push('█');
                } else {
                    text.push(' ');
                }
            } else if ctx.splash_ticks % 16 < 8 {
                text.push('█');
            } else {
                text.push(' ');
            }

            // Measure with the same word wrapping used to draw the hint.
            // Its extra rows come out of the space below the splash first.
            let hint = match &ctx.whisper {
                Some(whisper) => whisper.hint.as_deref(),
                None => Some(ctx.splash_hint),
            }
            .map(|text| {
                ratatui::widgets::Paragraph::new(text)
                    .style(Style::default().fg(theme::TEXT_DIM()))
                    .centered()
                    .wrap(ratatui::widgets::Wrap { trim: true })
            });
            let hint_height = hint.as_ref().map_or(0, |hint| {
                hint.line_count(area.width).min(usize::from(area.height)) as u16
            });

            // The day's wall piece takes the cup's place when the
            // terminal has room for it; the typed line stays under either.
            // A held door (the haunt's whisper) always gets the cup: the
            // piece layout leaves no row between the line and the hint for
            // the voiced line.
            let piece_area = ratatui::layout::Layout::vertical([
                ratatui::layout::Constraint::Min(0),
                ratatui::layout::Constraint::Length(hint_height.max(1).saturating_add(2)),
            ])
            .split(area);
            let piece_drawn = match (ctx.splash_piece, &ctx.whisper) {
                (Some(piece), None) => crate::app::artboard::gallery::ui::draw_splash_piece(
                    frame,
                    piece_area[0],
                    piece,
                ),
                (Some(_), Some(_)) | (None, _) => false,
            };

            let splash_bottom = if piece_drawn {
                let line_area = Rect::new(piece_area[1].x, piece_area[1].y, piece_area[1].width, 1);
                frame.render_widget(
                    ratatui::widgets::Paragraph::new(ratatui::text::Line::from(
                        ratatui::text::Span::styled(text, Style::default().fg(theme::TEXT_MUTED())),
                    ))
                    .centered(),
                    line_area,
                );
                line_area.bottom()
            } else {
                let steam_frames = [
                    ["   (  )   ", "    )(    "],
                    ["    )(    ", "   (  )   "],
                    ["   )  (   ", "    )(    "],
                    ["    )(    ", "   (  )   "],
                ];
                let steam = &steam_frames[(ctx.splash_ticks / 6) % steam_frames.len()];
                let base = [" .------. ", "|      |`\\", "|      | /", " `----'   "];

                let mut lines = Vec::new();
                for s in steam {
                    lines.push(ratatui::text::Line::from(ratatui::text::Span::styled(
                        *s,
                        Style::default().fg(theme::TEXT_FAINT()),
                    )));
                }
                for b in &base {
                    lines.push(ratatui::text::Line::from(ratatui::text::Span::styled(
                        *b,
                        Style::default().fg(theme::TEXT_DIM()),
                    )));
                }
                lines.push(ratatui::text::Line::from(""));
                lines.push(ratatui::text::Line::from(ratatui::text::Span::styled(
                    text,
                    Style::default().fg(theme::TEXT_MUTED()),
                )));

                let p = ratatui::widgets::Paragraph::new(lines).centered();
                let layout = ratatui::layout::Layout::vertical([
                    ratatui::layout::Constraint::Fill(1),
                    ratatui::layout::Constraint::Length(8),
                    ratatui::layout::Constraint::Fill(1),
                ])
                .split(area);

                // On short, narrow screens the wrapped hint may need some
                // of the cup's usual space. Move the cup up before clipping it.
                let mut cup_area = layout[1];
                let cup_bottom = area.bottom().saturating_sub(hint_height);
                cup_area.height = cup_area.height.min(cup_bottom.saturating_sub(area.y));
                cup_area.y = cup_area.y.min(cup_bottom.saturating_sub(cup_area.height));
                frame.render_widget(p, cup_area);
                cup_area.bottom()
            };
            let gap = area.bottom().saturating_sub(splash_bottom);
            let hint_y =
                (splash_bottom + (gap * 3 / 4)).min(area.bottom().saturating_sub(hint_height));
            // While the whisper holds the door the hint may be mid-dissolve
            // (or gone); otherwise it draws as-is.
            if let Some(hint) = hint
                && hint_y < area.bottom()
            {
                let hint_area = Rect::new(area.x, hint_y, area.width, hint_height);
                frame.render_widget(hint, hint_area);
            }
            if let Some(whisper) = &ctx.whisper {
                crate::app::deadchannel::haunt::ui::draw_splash_whisper(
                    frame,
                    area,
                    splash_bottom,
                    whisper,
                    ctx.splash_ticks,
                );
            }
            return;
        }

        // Away: the screensaver covers the page, its frame, and every modal.
        // Nothing under it is clickable, and the input that dismisses it is
        // swallowed (`App::handle_input`).
        if let Some(piece) = ctx.screensaver {
            ctx.status_hits.borrow_mut().clear();
            frame.render_widget(Clear, area);
            crate::app::ascii::ui::draw_piece(frame, area, piece, ctx.ascii_clock);
            return;
        }

        let inner = {
            let title = app_frame_title(screen, &ctx);
            let title_width = line_width(&title) as u16;
            let mut block = Block::default()
                .title(title)
                .borders(Borders::ALL)
                .border_style(Style::default().fg(theme::BORDER_ACTIVE()));
            // Bottom first: the top bar skips whatever the bottom one painted.
            let mut status_hits = Vec::new();
            let mut painted_on_bottom = Vec::new();
            let (bottom_bar, sponsor_title) =
                app_frame_bottom_titles(&ctx.statusline_components, &ctx.status_data, area);
            if let Some(bar) = bottom_bar {
                painted_on_bottom = bar.painted;
                status_hits.extend(bar.hits);
                block = block.title_bottom(bar.line);
            }
            if let Some(sponsor_title) = sponsor_title {
                block = block.title_bottom(sponsor_title);
            }
            if let Some(bar) = crate::app::statusline::bar::build_top_status_bar(
                &ctx.status_data,
                area,
                title_width,
                &painted_on_bottom,
            ) {
                status_hits.extend(bar.hits);
                block = block.title_top(bar.line);
            }
            *ctx.status_hits.borrow_mut() = status_hits;

            let inner = app_frame_inner_area(area);
            frame.render_widget(block, area);
            frame.render_widget(Clear, inner);
            inner
        };

        let foreground_overlay_open = ctx.foreground_overlay_open;
        // The tour stops that write into a real surface: the two modals take
        // the header themselves, the practice table, the dungeon fight and
        // today's board get it drawn across the top of the page.
        let tour_header = crate::app::clubhouse::ui::tour_header(
            ctx.clubhouse_state.tutorial,
            crate::app::clubhouse::ui::table_stop(inner, ctx.daily.practice_played()),
            ctx.clubhouse_state.tour_fight.won(),
            crate::app::clubhouse::ui::board_stop(
                inner,
                ctx.netwalk_state.is_solved(),
                ctx.clubhouse_state.board_skip_asked,
                chrono::Utc::now(),
            ),
        );
        // On the Arcade a stop that holds a modal (the House route's lobby
        // stop) has the modal take the header; only a stop without one
        // draws it across the page.
        let board_area = match (&tour_header, screen) {
            (Some(header), Screen::DailyMatch | Screen::Games) => header.draw_above(frame, inner),
            (Some(header), Screen::Arcade)
                if ctx.clubhouse_state.tour_modal()
                    == crate::app::clubhouse::state::TourModal::None =>
            {
                header.draw_above(frame, inner)
            }
            (Some(_), _) | (None, _) => inner,
        };
        match screen {
            // Home: its rail, chat and panels as tiles, inside the
            // frame.
            Screen::Dashboard => {
                let home = crate::app::zen::ui::HomeView {
                    chat_view: ctx.chat_view,
                    dashboard_view: ctx.dashboard_view,
                    home_selected: ctx.home_selected,
                };
                let view = crate::app::zen::ui::ZenView {
                    zen: ctx.home,
                    home_layouts: ctx.home_layouts,
                    layout_list: ctx.layout_list,
                    music: crate::app::common::music_dock::MusicStageProps {
                        paired_client: ctx.paired_client,
                        queue: &ctx.booth_snapshot,
                        source: ctx.paired_source,
                        selected_station: ctx.selected_radio_station,
                        radio_slots: ctx.radio_slots,
                        radio_now_playing: ctx.radio_now_playing,
                        youtube_source_count: ctx.youtube_source_count,
                        radio_source_count: ctx.radio_source_count,
                        marquee_tick: ctx.marquee_tick,
                        picture: ctx.queue_picture,
                    },
                    now: ctx.home_now.take(),
                    only_labels: &ctx.home_only_labels,
                    bonsai: &ctx.bonsai.tree,
                    tank: crate::app::hub::aquarium::ui::TankView {
                        state: ctx.aquarium_state,
                        care: ctx.aquarium_care,
                    },
                    pet: ctx.home_pet_strip.take(),
                    chats: std::mem::take(&mut ctx.home_chat_tiles),
                    eq_state: ctx.eq_state,
                    presence: crate::app::presence::ui::PresenceView {
                        clock: ctx.clock,
                        online: ctx.online_count,
                        friends: ctx.home_active_friends,
                        history: &ctx.pulse_history,
                    },
                    date: ctx.status_data.date_full,
                    activity: ctx.chat_state.activity_ticker(),
                    board_day: &ctx.home_board_day,
                    wall_tick: ctx.marquee_tick,
                    ascii_clock: ctx.ascii_clock,
                };
                crate::app::zen::ui::draw_rice(frame, inner, view, home, terminal_images);
            }
            Screen::Artboard => {
                if ctx.artboard_disclaimer_visible {
                    // The tour's own stop box offers show or skip; the
                    // page under it stays bare so no art shows.
                    if ctx.clubhouse_state.tutorial_forced_step().is_some() {
                        frame.render_widget(ratatui::widgets::Clear, inner);
                    } else {
                        artboard::disclaimer::draw(frame, inner, ctx.artboard_disclaimer_choices);
                    }
                } else if let Some(state) = ctx.dartboard_state {
                    artboard::ui::draw_game(frame, inner, state, ctx.artboard_interacting);
                }
            }
            Screen::Calendars => crate::app::calendar::ui::draw(frame, inner, ctx.calendar),
            // The tour's dungeon stop plays its fight where the hub would be.
            Screen::Games if tour_header.is_some() => crate::app::clubhouse::fight::draw(
                frame,
                board_area,
                &ctx.clubhouse_state.tour_fight,
                ctx.clubhouse_state.username(),
            ),
            // An open watch takes the whole page, the hub's rail included.
            Screen::Games if ctx.spectate_state.is_some_and(|state| state.is_open()) => {
                if let Some(state) = ctx.spectate_state {
                    crate::app::door::spectate::ui::draw(
                        frame,
                        inner,
                        &crate::app::door::spectate::ui::SpectateView {
                            state,
                            row: state
                                .row_in(&ctx.live_rows)
                                .map(|index| &ctx.live_rows[index]),
                            watchers: ctx.held_watchers,
                        },
                        crate::app::door::spectate::ui::WatchPane::Open(
                            ctx.watch_chat_view.take().map(Box::new),
                        ),
                        terminal_images,
                    );
                }
            }
            Screen::Games => {
                // The rail's selection sits on a live row while this session
                // previews one; the preview then draws in the landing's place.
                let live_selected = ctx
                    .spectate_state
                    .and_then(|state| state.row_in(&ctx.live_rows));
                crate::app::door::hub::ui::draw_games_hub(
                    frame,
                    inner,
                    &crate::app::door::hub::ui::HubView {
                        roster: ctx.games_hub_roster,
                        selected: ctx.games_hub_selected,
                        scroll: ctx.games_hub_scroll,
                        max_scroll: ctx.games_hub_max_scroll,
                        cooldowns: ctx.payout_timers,
                        delete_confirm: ctx.door_delete_confirm,
                        rebels_enabled: ctx.rebels_enabled,
                        nethack_enabled: ctx.nethack_enabled,
                        dcss_enabled: ctx.dcss_enabled,
                        brogue_enabled: ctx.brogue_enabled,
                        usurper_enabled: ctx.usurper_enabled,
                        dopewars_enabled: ctx.dopewars_enabled,
                        bashquest_enabled: ctx.bashquest_enabled,
                        codekeep_enabled: ctx.codekeep_enabled,
                        zork_enabled: ctx.zork_enabled,
                        lateania_online: ctx.lateania_online,
                        lateania_slots: ctx.lateania_slots.clone(),
                        lateania_slot_cursor: ctx.lateania_slot_cursor,
                        lateania_live: ctx.lateania_live,
                        realm_live: ctx.realm_live,
                        realm: ctx.realm,
                        nethack_live: ctx.nethack_live,
                        dcss_live: ctx.dcss_live,
                        brogue_live: ctx.brogue_live,
                        zork_live: ctx.zork_live,
                        darkroom_live: ctx.darkroom_live,
                        greendragon_live: ctx.greendragon_live,
                        live: &ctx.live_rows,
                        live_selected,
                        watching: ctx.spectate_state.is_some(),
                        rc_modal: ctx.door_rc_modal.map(|(game, content)| {
                            crate::app::door::hub::ui::RcModalView { game, content }
                        }),
                        night_city: crate::app::deadchannel::city::landing::LandingView {
                            sheet: ctx.city_sheet,
                            street: ctx.city_street,
                            own_user_id: ctx.city_own_user_id,
                            tick: ctx.marquee_tick,
                            cooldowns: ctx.payout_timers,
                        },
                    },
                );
                if let (Some(state), Some(pane)) = (
                    ctx.spectate_state,
                    crate::app::door::hub::ui::watch_pane_area(inner),
                ) {
                    crate::app::door::spectate::ui::draw(
                        frame,
                        pane,
                        &crate::app::door::spectate::ui::SpectateView {
                            state,
                            row: live_selected.map(|index| &ctx.live_rows[index]),
                            watchers: ctx.held_watchers,
                        },
                        crate::app::door::spectate::ui::WatchPane::Preview,
                        terminal_images,
                    );
                }
            }
            Screen::Lateania => {
                crate::app::door::lateania::screen::GAME.draw(
                    frame,
                    inner,
                    &crate::app::door::lateania::screen::LateaniaScreenView {
                        delete_confirm: ctx.door_delete_confirm,
                        state: ctx.lateania_state,
                        usernames: ctx.usernames,
                        online: ctx.lateania_online,
                        slots: &ctx.lateania_slots,
                        slot_cursor: ctx.lateania_slot_cursor,
                        cooldowns: ctx.payout_timers,
                    },
                    terminal_images,
                );
            }
            Screen::GreenDragon => {
                crate::app::door::greendragon::screen::GAME.draw(
                    frame,
                    inner,
                    &crate::app::door::greendragon::screen::GreenDragonScreenView {
                        delete_confirm: ctx.door_delete_confirm,
                        state: ctx.greendragon_state,
                    },
                    terminal_images,
                );
            }
            Screen::Darkroom => {
                crate::app::door::darkroom::screen::GAME.draw(
                    frame,
                    inner,
                    &crate::app::door::darkroom::screen::DarkroomScreenView {
                        delete_confirm: ctx.door_delete_confirm,
                        state: ctx.darkroom_state,
                    },
                    terminal_images,
                );
            }
            Screen::Rebels => {
                if let Some(state) = ctx.rebels_state {
                    // Size the proxy PTY to the exact widget area before blitting
                    // so the vt100 grid matches what we draw.
                    state.set_viewport(inner);
                    crate::app::door::rebels::render::draw_page(frame, inner, state);
                }
            }
            // The watchable doors: while F4 has the watchers' chat open over
            // a running game it is a column on the right, off the PTY where
            // the game keeps its minimum screen beside it, else drawn over
            // the game's right side.
            Screen::Nethack => {
                if let Some(state) = ctx.nethack_state.as_deref_mut() {
                    let (game_area, own_chat) = own_chat_split(
                        crate::app::door::spectate::state::SpectateGame::Nethack,
                        ctx.own_chat_open.is_some() && state.is_running(),
                        inner,
                    );
                    // Size the child PTY to the exact widget area before blitting.
                    state.set_viewport(game_area);
                    crate::app::door::nethack::render::draw_page(frame, game_area, state);
                    ctx.own_chat_hit.set(own_chat.map(|own_chat| own_chat.pane));
                    if let Some(own_chat) = own_chat {
                        crate::app::door::spectate::ui::draw_chat_column(
                            frame,
                            crate::app::door::spectate::state::SpectateGame::Nethack,
                            crate::app::door::spectate::ui::ChatSide::Player { suggestion: None },
                            own_chat,
                            ctx.watch_chat_view.take(),
                            ctx.own_watchers,
                            terminal_images,
                        );
                    }
                }
            }
            Screen::Dcss => {
                if let Some(state) = ctx.dcss_state.as_deref_mut() {
                    let (game_area, own_chat) = own_chat_split(
                        crate::app::door::spectate::state::SpectateGame::Dcss,
                        ctx.own_chat_open.is_some() && state.is_running(),
                        inner,
                    );
                    // Size the child PTY to the exact widget area before blitting.
                    state.set_viewport(game_area);
                    crate::app::door::dcss::render::draw_page(frame, game_area, state);
                    ctx.own_chat_hit.set(own_chat.map(|own_chat| own_chat.pane));
                    if let Some(own_chat) = own_chat {
                        crate::app::door::spectate::ui::draw_chat_column(
                            frame,
                            crate::app::door::spectate::state::SpectateGame::Dcss,
                            crate::app::door::spectate::ui::ChatSide::Player { suggestion: None },
                            own_chat,
                            ctx.watch_chat_view.take(),
                            ctx.own_watchers,
                            terminal_images,
                        );
                    }
                }
            }
            Screen::Brogue => {
                if let Some(state) = ctx.brogue_state.as_deref_mut() {
                    let (game_area, own_chat) = own_chat_split(
                        crate::app::door::spectate::state::SpectateGame::Brogue,
                        ctx.own_chat_open.is_some() && state.is_running(),
                        inner,
                    );
                    // Size the child PTY to the exact widget area before blitting.
                    state.set_viewport(game_area);
                    crate::app::door::brogue::render::draw_page(frame, game_area, state);
                    ctx.own_chat_hit.set(own_chat.map(|own_chat| own_chat.pane));
                    if let Some(own_chat) = own_chat {
                        crate::app::door::spectate::ui::draw_chat_column(
                            frame,
                            crate::app::door::spectate::state::SpectateGame::Brogue,
                            crate::app::door::spectate::ui::ChatSide::Player { suggestion: None },
                            own_chat,
                            ctx.watch_chat_view.take(),
                            ctx.own_watchers,
                            terminal_images,
                        );
                    }
                }
            }
            Screen::Usurper => {
                if let Some(state) = ctx.usurper_state.as_deref_mut() {
                    // Size the child PTY to the exact widget area before blitting.
                    state.set_viewport(inner);
                    crate::app::door::usurper::render::draw_page(frame, inner, state);
                }
            }
            Screen::Dopewars => {
                if let Some(state) = ctx.dopewars_state {
                    // Size the child PTY to the exact widget area before blitting.
                    state.set_viewport(inner);
                    crate::app::door::dopewars::render::draw_page(frame, inner, state);
                }
            }
            Screen::Bashquest => {
                if let Some(state) = ctx.bashquest_state.as_deref_mut() {
                    // Size the child PTY to the exact widget area before blitting.
                    state.set_viewport(inner);
                    crate::app::door::bashquest::render::draw_page(frame, inner, state);
                }
            }
            Screen::Zork => {
                if let Some(state) = ctx.zork_state.as_deref_mut() {
                    // The game on screen makes room for its watchers; the
                    // menus keep the whole area.
                    let (game_area, own_chat) = own_chat_split(
                        crate::app::door::spectate::state::SpectateGame::Zork,
                        ctx.own_chat_open.is_some() && state.game_visible(),
                        inner,
                    );
                    state.set_viewport(game_area);
                    crate::app::door::zork::render::draw_page(frame, game_area, state);
                    ctx.own_chat_hit.set(own_chat.map(|own_chat| own_chat.pane));
                    if let Some(own_chat) = own_chat {
                        crate::app::door::spectate::ui::draw_chat_column(
                            frame,
                            crate::app::door::spectate::state::SpectateGame::Zork,
                            crate::app::door::spectate::ui::ChatSide::Player {
                                suggestion: ctx.own_suggestion.as_deref(),
                            },
                            own_chat,
                            ctx.watch_chat_view.take(),
                            ctx.own_watchers,
                            terminal_images,
                        );
                    }
                }
            }
            Screen::Codekeep => {
                if let Some(state) = ctx.codekeep_state {
                    state.set_viewport(inner);
                    crate::app::door::codekeep::render::draw_page(frame, inner, state);
                }
            }
            Screen::Profiles => {
                crate::app::directory::ui::draw_directory_page(
                    frame,
                    inner,
                    crate::app::directory::ui::DirectoryPageView {
                        directory: ctx.directory_state,
                        jobs: ctx.jobs_state,
                        usermap: &mut *ctx.usermap,
                        viewer_langs: ctx.viewer_langs,
                        viewer_has_country: ctx.viewer_has_country,
                        projects: ctx.chat_view.showcase_view.items,
                        people: ctx.chat_view.work_view.items,
                        work_marker: ctx.chat_view.work_view.marker_read_at,
                        showcase_marker: ctx.chat_view.showcase_view.marker_read_at,
                        current_user_id: ctx.chat_view.work_view.current_user_id,
                        can_moderate: ctx.chat_view.work_view.is_admin,
                        can_retract_jobs: ctx.is_admin || ctx.is_moderator,
                        profile_base_url: ctx.chat_view.work_view.profile_base_url,
                    },
                );
            }
            Screen::Arcade => {
                let today = chrono::Utc::now().date_naive();
                let today_statuses = ctx.leaderboard.user_daily_statuses.on(today);
                crate::app::arcade::ui::draw_arcade_hub(
                    frame,
                    board_area,
                    &crate::app::arcade::ui::ArcadeHubView {
                        arcade: ctx.arcade,
                        field: field_view(ctx.field),
                        twenty_forty_eight_state: ctx.twenty_forty_eight_state,
                        tetris_state: ctx.tetris_state,
                        snake_state: ctx.snake_state,
                        rubiks_cube_state: ctx.rubiks_cube_state,
                        sliding_puzzle_state: ctx.sliding_puzzle_state,
                        le_word_state: ctx.le_word_state,
                        traffic_state: ctx.traffic_state,
                        sudoku_state: ctx.sudoku_state,
                        nonogram_state: ctx.nonogram_state,
                        solitaire_state: ctx.solitaire_state,
                        minesweeper_state: ctx.minesweeper_state,
                        netwalk_state: ctx.netwalk_state,
                        chess_puzzle_state: ctx.chess_puzzle_state,
                        word_wheel_state: ctx.word_wheel_state,
                        quartets_state: ctx.quartets_state,
                        daily_completion: today_statuses.get(&ctx.user_id),
                        session_daily_completion: ctx.session_daily_wins.today(),
                        quest_state: ctx.quest_state,
                        today_statuses,
                        starred_today: ctx.leaderboard.user_daily_statuses.starred_on(today),
                        usernames: ctx.usernames,
                        user_id: ctx.user_id,
                        username: ctx.clubhouse_own_username,
                        image_protocol: ctx.terminal_image_protocol,
                        pet: ctx.arcade_pet,
                        wall_tick: ctx.marquee_tick,
                    },
                    terminal_images,
                );
            }
            Screen::Leaderboard => crate::app::leaderboard::ui::draw(
                frame,
                inner,
                &crate::app::leaderboard::ui::LeaderboardPageView {
                    state: ctx.leaderboard_page,
                    data: ctx.leaderboard,
                    user_id: ctx.user_id,
                },
            ),
            Screen::Clubhouse => crate::app::clubhouse::ui::draw(
                frame,
                inner,
                crate::app::clubhouse::ui::ClubhouseView {
                    state: ctx.clubhouse_state,
                    own_username: ctx.clubhouse_own_username,
                    name_flair: ctx.clubhouse_name_flair,
                    now_playing: ctx.now_playing,
                    lounge_messages: ctx.clubhouse_lounge_messages,
                    graybeard_user_id: ctx.clubhouse_graybeard_id,
                    bot_user_id: ctx.clubhouse_bot_id,
                    composer: ctx.clubhouse_composer.take(),
                    overlay: ctx.clubhouse_overlay,
                },
            ),
            Screen::City => crate::app::deadchannel::city::ui::draw(
                frame,
                inner,
                crate::app::deadchannel::city::ui::CityView {
                    state: ctx.city_state,
                    own_username: ctx.clubhouse_own_username,
                    look: ctx.city_look,
                    sheet: ctx.city_sheet,
                    scene: ctx.city_scene,
                    picker: ctx.city_picker,
                    lookout: ctx.city_lookout,
                    till: ctx.city_till,
                    tailor: ctx.city_tailor,
                    poster: ctx.city_poster,
                    ring: ctx.city_ring,
                    guide: ctx.city_guide,
                    own_user_id: ctx.city_own_user_id,
                    street: ctx.city_street,
                    runner_looks: ctx.city_runner_looks,
                    usernames: ctx.usernames,
                },
            ),
            Screen::Nightcap => crate::app::clubhouse::nightcap::ui::draw(
                frame,
                inner,
                crate::app::clubhouse::nightcap::ui::NightcapView {
                    state: ctx.nightcap_state,
                    messages: ctx.nightcap_messages,
                    usernames: ctx.usernames,
                    drunk_levels: ctx.drunk_levels,
                    now_playing: ctx.now_playing,
                    composer: ctx.nightcap_composer.take(),
                },
            ),
            Screen::DailyMatch => crate::app::lobby::daily::board_ui::draw(
                frame,
                board_area,
                ctx.daily,
                ctx.terminal_image_protocol,
                terminal_images,
                ctx.daily_chat_view.take(),
            ),
            Screen::Realm => crate::app::door::realm::ui::draw(
                frame,
                inner,
                ctx.realm,
                ctx.realm_chat
                    .take()
                    .unwrap_or(crate::app::door::realm::ui::RealmChatPane::Absent),
                terminal_images,
            ),
            Screen::HouseTable => crate::app::lobby::house::ui::draw(
                frame,
                inner,
                ctx.house.client(),
                ctx.usernames,
                ctx.house_chat_view.take(),
                terminal_images,
            ),
            Screen::Scratchpad => {
                if let Some(scratchpad) = ctx.scratchpad {
                    crate::app::scratchpad::ui::draw(frame, inner, scratchpad);
                }
            }
        }

        if foreground_overlay_open {
            terminal_images.clear();
        }

        // Free-roaming pet on non-Home pages (Arcade menu, Games, People,
        // Leaderboards, Calendars) in the top-right spare corner when no modal
        // covers it. (While playing an Arcade game, Arcade draws `draw_beside_pet`.)
        let roam_page = matches!(
            screen,
            Screen::Games | Screen::Profiles | Screen::Leaderboard | Screen::Calendars
        ) || (screen == Screen::Arcade && !ctx.arcade.is_playing_game);
        if roam_page && let Some(roam_pet) = &ctx.roam_pet {
            crate::app::pet::roam::draw_page_roamer(frame, inner, roam_pet);
        }

        // The first-visit tour's page-stop box (top-right). The clubhouse
        // draws its own tutorial overlays; toasts draw after, so they win
        // the corner while they last.
        if screen != Screen::Clubhouse {
            crate::app::clubhouse::ui::draw_tour_overlay(
                frame,
                inner,
                ctx.clubhouse_state.tutorial,
                ctx.clubhouse_state.tour_route,
                screen,
                ctx.artboard_disclaimer_visible,
                || {
                    let today = chrono::Utc::now().date_naive();
                    crate::app::arcade::week::Week::today(
                        today,
                        ctx.leaderboard.user_daily_statuses.starred_on(today),
                        ctx.quest_state.rung_standing(today),
                        ctx.user_id,
                    )
                },
            );
        }

        // Toast banner overlay at top of content area
        let banner = if ctx.is_draining {
            Some(Banner {
                message:
                    "⚠️ Server updating! Press 'q' to quit, then reconnect to join the new pod."
                        .to_string(),
                kind: BannerKind::Error,
                created_at: std::time::Instant::now(),
            })
        } else {
            ctx.banner.cloned()
        };

        if let Some(banner) = banner {
            let color = match banner.kind {
                BannerKind::Success => theme::SUCCESS(),
                BannerKind::Error => theme::ERROR(),
                BannerKind::Info => theme::AMBER(),
            };
            // leading space (1) + icon (2) + message + border padding (4)
            let msg_w = text_layout::width(&banner.message)
                .saturating_add(7)
                .min(u16::MAX as usize) as u16;
            let toast_w = msg_w.max(20).min(inner.width);
            // Centred, not right-aligned: screens with a right-hand info rail
            // (the realm board's territory/points panel, for one) had their
            // most important column covered by every toast.
            let toast_x = inner.x + inner.width.saturating_sub(toast_w) / 2;
            let toast_area = Rect::new(toast_x, inner.y, toast_w, 3);
            frame.render_widget(Clear, toast_area);
            let notif_block = Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(color));
            let notif_inner = notif_block.inner(toast_area);
            frame.render_widget(notif_block, toast_area);
            draw_banner(frame, notif_inner, &banner);
        }

        crate::app::calendar::ui::draw_modal(frame, inner, ctx.calendar);

        if ctx.show_settings {
            settings_modal::ui::draw(frame, inner, ctx.settings_modal_state);
        }

        if ctx.show_mod_modal {
            mod_modal::ui::draw(frame, inner, ctx.mod_modal_state);
        }

        if ctx.show_hub_modal {
            crate::app::hub::ui::draw(
                frame,
                inner,
                crate::app::hub::ui::HubDrawProps {
                    shop_state: ctx.shop_state,
                    aquarium_care: ctx.aquarium_care,
                },
            );
        }

        if ctx.show_profile_modal {
            profile_modal::ui::draw(
                frame,
                inner,
                ctx.profile_modal_state,
                ctx.is_runner,
                ctx.marquee_tick,
            );
        }

        if ctx.show_sheet_modal {
            sheet_modal::ui::draw(frame, inner, ctx.sheet_modal_state);
        }

        if ctx.show_poll_modal {
            chat::polls::ui::draw_modal(frame, inner, ctx.poll_modal_state);
        }

        if ctx.show_gild_modal {
            chat::gild::ui::draw_modal(
                frame,
                inner,
                ctx.gild_modal_state,
                ctx.status_data.chip_balance,
            );
        }

        if let Some(cyberspace_modal) = ctx.cyberspace_modal {
            chat::cyberspace::ui::draw_modal(frame, inner, cyberspace_modal);
        }

        if ctx.show_bonsai_modal {
            bonsai::modal_ui::draw(frame, inner, ctx.bonsai, ctx.marquee_tick);
        }

        if let Some(pet_care) = &ctx.pet_care {
            crate::app::pet::modal_ui::draw(frame, inner, pet_care, ctx.pet_spar_sheet);
        }

        if let Some(reef_view) = &ctx.reef_view {
            crate::app::hub::aquarium::ui::draw_full_view(
                frame,
                inner,
                reef_view,
                chrono::Utc::now().date_naive(),
            );
        }

        if ctx.show_lobby_modal {
            crate::app::lobby::modal_ui::draw(
                frame,
                inner,
                ctx.lobby,
                ctx.daily,
                ctx.house,
                tour_header.as_ref(),
            );
        }

        // One-time arcade-name claim modal, over the door landings that need a
        // handle before playing (visibility is decided by the door state).
        if screen == Screen::Nethack
            && let Some(state) = ctx.nethack_state.as_deref()
            && state.name_modal_visible()
        {
            crate::app::door::landing::draw_name_modal(
                frame,
                inner,
                state.handle_status(),
                state.entry_input(),
            );
        }
        if screen == Screen::Dcss
            && let Some(state) = ctx.dcss_state.as_deref()
            && state.name_modal_visible()
        {
            crate::app::door::landing::draw_name_modal(
                frame,
                inner,
                state.handle_status(),
                state.entry_input(),
            );
        }
        if screen == Screen::Brogue
            && let Some(state) = ctx.brogue_state.as_deref()
            && state.name_modal_visible()
        {
            crate::app::door::landing::draw_name_modal(
                frame,
                inner,
                state.handle_status(),
                state.entry_input(),
            );
        }
        if screen == Screen::Usurper
            && let Some(state) = ctx.usurper_state.as_deref()
            && state.name_modal_visible()
        {
            crate::app::door::landing::draw_name_modal(
                frame,
                inner,
                state.handle_status(),
                state.entry_input(),
            );
        }
        if screen == Screen::Bashquest
            && let Some(state) = ctx.bashquest_state.as_deref()
            && state.name_modal_visible()
        {
            crate::app::door::landing::draw_name_modal(
                frame,
                inner,
                state.handle_status(),
                state.entry_input(),
            );
        }
        if screen == Screen::Zork
            && let Some(state) = ctx.zork_state.as_deref()
            && state.name_modal_visible()
        {
            crate::app::door::landing::draw_name_modal(
                frame,
                inner,
                state.handle_status(),
                state.entry_input(),
            );
        }

        if ctx.show_help {
            help_modal::ui::draw(frame, inner, ctx.help_modal_state, ctx.listen_url);
        }

        // The box the tour ends on, over the chat it landed in.
        if let Some(menu) = &ctx.clubhouse_state.whats_next {
            crate::app::clubhouse::whats_next::ui::draw(frame, inner, menu);
        }

        // A comeback moment's box, over the page the login landed on and
        // under the guide its Enter opens.
        if let Some(moment) = ctx.comeback {
            crate::app::comeback::ui::draw(
                frame,
                inner,
                &crate::app::comeback::ui::View {
                    moment,
                    hears: ctx.hears_music,
                    listen_url: ctx.listen_url,
                },
            );
        }

        if ctx.show_ultimate_modal {
            crate::app::ultimates::draw(frame, inner, ctx.ultimate_state, ctx.shop_state);
        }

        if ctx.show_quit_confirm {
            quit_confirm::ui::draw(frame, inner, ctx.quit_confirm_can_restart);
            push_quit_confirm_sayonara_placement(
                inner,
                ctx.quit_confirm_can_restart,
                ctx.terminal_image_protocol,
                terminal_images,
            );
        }

        if let Some(reader) = ctx.news_reader {
            chat::news::reader::ui::draw(frame, inner, reader);
        }

        if let Some(modal) = ctx.piece_modal {
            crate::app::artboard::gallery::card::ui::draw_modal(frame, inner, modal);
        }

        // Over the whole terminal, not the app frame: Full is every cell.
        if let Some(modal) = ctx.video_modal {
            crate::app::video::ui::draw(frame, area, modal, ctx.video_sound);
        }

        if ctx.room_search_modal_open {
            room_search_modal::ui::draw(
                frame,
                inner,
                ctx.room_search_modal_state,
                ctx.chat_state,
                ctx.user_id,
            );
        }

        // Drawn after the search modal: a jump too old to land in the room
        // opens history over the top of whatever was showing.
        if ctx.chat_state.history_modal.is_open() {
            crate::app::chat::history_modal::ui::draw(frame, inner, &ctx.chat_state.history_modal);
        }

        if ctx.room_info_modal_open {
            room_info_modal::ui::draw(frame, inner, ctx.room_info_modal_state);
        }

        if ctx.directory_editor.is_open() {
            let projects =
                crate::app::directory::editor::state::projects_of(ctx.showcase_items, ctx.user_id);
            crate::app::directory::editor::ui::draw(
                frame,
                inner,
                &crate::app::directory::editor::ui::EditorView {
                    state: ctx.directory_editor,
                    projects: &projects,
                    viewer_name: ctx.clubhouse_own_username,
                },
            );
        }

        if ctx.jobs_state.post.is_open() {
            crate::app::jobs::ui::draw_post_form(frame, inner, &ctx.jobs_state.post);
        }

        // Over the settings modal, the profile editor, and the post form,
        // whichever opened it.
        if ctx.tag_picker.is_open() {
            crate::app::tag_picker::ui::draw(frame, inner, ctx.tag_picker);
        }

        // Over Home, from an ascii tile.
        if ctx.piece_picker.is_open() {
            crate::app::ascii::picker::ui::draw(frame, inner, ctx.piece_picker);
        }

        if ctx.booth_modal_open {
            crate::app::audio::booth::ui::draw(
                frame,
                inner,
                ctx.booth_modal_state,
                &crate::app::audio::booth::ui::BoothView {
                    snapshot: &ctx.booth_snapshot,
                    favorites: ctx.booth_favorites,
                    submit_enabled: ctx.booth_submit_enabled,
                    is_staff: ctx.is_admin || ctx.is_moderator,
                    nudge: ctx.radio_nudge,
                },
            );
        }

        // The tour holds this modal open through a quit confirm, and it would
        // draw over the prompt.
        if ctx.stations_modal_open && !ctx.show_quit_confirm {
            crate::app::audio::stations_modal::ui::draw(
                frame,
                inner,
                ctx.stations_modal_state,
                &crate::app::audio::stations_modal::ui::StationsView {
                    rows: &ctx.stations_rows,
                    current: ctx.selected_radio_station,
                    slots: ctx.radio_slots,
                    source: ctx.paired_source,
                    nudge: ctx.radio_nudge,
                },
                tour_header.as_ref(),
            );
        }

        if ctx.icon_picker_open
            && let Some(catalog) = ctx.icon_catalog
        {
            icon_picker::picker::render(frame, area, ctx.icon_picker_state, catalog);
        }

        // Stream handoff modal (publisher URL from `/golive`, watch URL
        // from `/watch`, OBS details from `/golive obs`): topmost, since it
        // was just explicitly requested.
        match ctx.stream_modal {
            Some(crate::app::state::StreamModal::Qr(modal)) => {
                crate::app::common::qr::draw_qr_overlay(
                    frame,
                    inner,
                    &modal.url,
                    &modal.title,
                    &modal.subtitle,
                );
            }
            Some(crate::app::state::StreamModal::Obs(modal)) => {
                crate::app::stream::ui::draw_obs_overlay(
                    frame,
                    inner,
                    &modal.whip_url,
                    &modal.stream_key,
                    &modal.watch_url,
                );
            }
            None => {}
        }

        // The paper captures input before every ordinary modal, so it must
        // also be drawn above them, including a pending stream handoff.
        if let Some(modal) = ctx.paper_modal {
            crate::app::paper::ui::draw(frame, inner, modal);
        }

        // First contact's breakthrough (`app/deadchannel/haunt`): the whole
        // frame, over every modal.
        if let Some(breakthrough) = &ctx.breakthrough {
            crate::app::deadchannel::haunt::ui::draw_breakthrough(frame, area, breakthrough);
        }
    }
}

/// A watchable door's content area split between its game and the player's
/// own watch chat, when `chat_open` (F4 has it open and the game runs).
fn own_chat_split(
    game: crate::app::door::spectate::state::SpectateGame,
    chat_open: bool,
    area: Rect,
) -> (Rect, Option<crate::app::door::spectate::ui::ChatColumn>) {
    match chat_open {
        true => {
            let (game_area, own_chat) = crate::app::door::spectate::ui::chat_split(area, game);
            (game_area, Some(own_chat))
        }
        false => (area, None),
    }
}

/// The frame title's word for a game's shut chat (the watchable doors'
/// watch chat, the Realm board's), leading the game's own keys there so it
/// costs the game no row: `F4 chat`, or bright with what was said since it
/// was last open (`F4 chat (3 new)`). `unread` is `None` while there is
/// nothing to open (no room yet, or the chat is open).
fn chat_title_hint(unread: Option<i64>) -> Option<Span<'static>> {
    match unread? {
        0 => Some(Span::styled(
            "\u{b7} F4 chat ",
            Style::default().fg(theme::TEXT_DIM()),
        )),
        unread => Some(Span::styled(
            format!("\u{b7} F4 chat ({unread} new) "),
            Style::default()
                .fg(theme::AMBER())
                .add_modifier(Modifier::BOLD),
        )),
    }
}

/// What the frame title says around a player's own running game on a
/// watchable door: who is watching, then the chat's word.
fn own_game_title_hints(ctx: &DrawContext<'_>) -> Vec<Span<'static>> {
    crate::app::door::spectate::ui::watchers_title_hint(
        ctx.own_watchers,
        ctx.own_chat_open.is_some(),
    )
    .into_iter()
    .chain(chat_title_hint(ctx.chat_title_unread))
    .collect()
}

/// The numbered page tabs in the frame title, by the screen each one is.
const FRAME_TABS: [(Screen, &str); 8] = [
    (Screen::Clubhouse, "0"),
    (Screen::Dashboard, "1"),
    (Screen::Arcade, "2"),
    (Screen::Games, "3"),
    (Screen::Artboard, "4"),
    (Screen::Profiles, "5"),
    (Screen::Leaderboard, "6"),
    (Screen::Calendars, "7"),
];

/// A screen off the tab cycle lights the tab of its page (`Screen::page`): a
/// door keeps Games lit, the daily board keeps Home lit.
fn tab_is_lit(tab_screen: Screen, screen: Screen) -> bool {
    tab_screen == screen.page().screen()
}

fn app_frame_title(screen: Screen, ctx: &DrawContext<'_>) -> Line<'static> {
    let mut spans = vec![Span::styled(
        " late.sh ",
        Style::default()
            .fg(theme::TEXT_BRIGHT())
            .add_modifier(Modifier::BOLD),
    )];

    spans.push(Span::styled("| ", Style::default().fg(theme::BORDER_DIM())));
    for (idx, (tab_screen, key)) in FRAME_TABS.iter().enumerate() {
        if idx > 0 {
            spans.push(Span::raw(" "));
        }
        let active = tab_is_lit(*tab_screen, screen);
        let style = if active {
            Style::default()
                .fg(theme::BG_SELECTION())
                .bg(theme::AMBER())
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(theme::TEXT_DIM())
        };
        spans.push(Span::styled(*key, style));
    }

    let page_title = match screen {
        Screen::Dashboard => "Home",
        Screen::Games => "Games",
        Screen::Lateania => "Lateania",
        Screen::Rebels => "Rebels",
        Screen::Nethack => "NetHack",
        Screen::Dcss => "DCSS",
        Screen::Brogue => "Brogue",
        Screen::Usurper => "Usurper",
        Screen::Dopewars => "dopewars",
        Screen::Bashquest => "BashQuest",
        Screen::Codekeep => "CodeKeep",
        Screen::Zork => "Zork Trilogy",
        Screen::Darkroom => crate::app::door::darkroom::data::TITLE,
        Screen::GreenDragon => "Green Dragon",
        Screen::Arcade => "The Arcade",
        Screen::Artboard => "Artboard",
        Screen::Profiles => "People",
        Screen::Leaderboard => "Leaderboards",
        Screen::Calendars => "Calendars",
        Screen::Clubhouse => "Clubhouse",
        Screen::Nightcap => "Nightcap",
        Screen::City => "Undercity",
        Screen::DailyMatch => "Daily Match",
        Screen::HouseTable => "House Table",
        Screen::Realm => "Realm",
        Screen::Scratchpad => "Scratchpad",
    };
    spans.push(Span::styled(
        " | ",
        Style::default().fg(theme::BORDER_DIM()),
    ));
    spans.push(Span::styled(
        format!("{page_title} "),
        Style::default().fg(theme::TEXT_MUTED()),
    ));

    // The street's keys worth a hint: `f` steps into the static and `p`
    // opens patch from anywhere (`app/deadchannel/city/input.rs`), and the
    // street has its own guide (`app/deadchannel/guide`) on the site guide's
    // key. The chrome says so, the way the door games do.
    if screen == Screen::City {
        spans.push(Span::styled(
            "· f road · p patch · ? guide ",
            Style::default().fg(theme::TEXT_DIM()),
        ));
    }

    if screen == Screen::Lateania {
        spans.push(Span::styled(
            "by hardlygospel.github.io ",
            Style::default().fg(theme::TEXT_DIM()),
        ));
    }

    if screen == Screen::Rebels {
        spans.push(Span::styled(
            "by github.com/ricott1 ",
            Style::default().fg(theme::TEXT_DIM()),
        ));
    }

    if screen == Screen::Nethack {
        spans.push(Span::styled(
            "by nethack.org ",
            Style::default().fg(theme::TEXT_DIM()),
        ));
        // While a game is live, surface the leave/help keys in the chrome (it
        // sits outside the game grid, so it never covers glyphs). Players who
        // skipped the launcher otherwise mash Esc trying to get out.
        let in_game = ctx
            .nethack_state
            .as_deref()
            .is_some_and(|state| state.is_running());
        if in_game {
            spans.extend(own_game_title_hints(ctx));
            spans.push(Span::styled(
                "· ? help · S save · ` step out · #quit ",
                Style::default().fg(theme::TEXT_DIM()),
            ));
        }
    }

    if screen == Screen::Dcss {
        spans.push(Span::styled(
            "by crawl.develz.org ",
            Style::default().fg(theme::TEXT_DIM()),
        ));
        // While a game is live, surface the leave/help keys in the chrome (it
        // sits outside the game grid, so it never covers glyphs). Players who
        // skipped the launcher otherwise mash Esc trying to get out.
        let in_game = ctx
            .dcss_state
            .as_deref()
            .is_some_and(|state| state.is_running());
        if in_game {
            spans.extend(own_game_title_hints(ctx));
            spans.push(Span::styled(
                "· ? help · S save · ` step out · Ctrl-Q abandon ",
                Style::default().fg(theme::TEXT_DIM()),
            ));
        }
    }

    if screen == Screen::Brogue {
        spans.push(Span::styled(
            "by tmewett/BrogueCE ",
            Style::default().fg(theme::TEXT_DIM()),
        ));
        // While a game is live, surface the leave/help keys in the chrome (it
        // sits outside the game grid, so it never covers glyphs). Players who
        // skipped the launcher otherwise mash Esc trying to get out.
        let in_game = ctx
            .brogue_state
            .as_deref()
            .is_some_and(|state| state.is_running());
        if in_game {
            spans.extend(own_game_title_hints(ctx));
            spans.push(Span::styled(
                "\u{b7} ? help \u{b7} S save \u{b7} ` step out \u{b7} Q abandon ",
                Style::default().fg(theme::TEXT_DIM()),
            ));
        }
    }

    if screen == Screen::Usurper {
        spans.push(Span::styled(
            "by usurper.info ",
            Style::default().fg(theme::TEXT_DIM()),
        ));
        // While a game is live, surface the leave key in the chrome (it sits
        // outside the game grid, so it never covers glyphs). Players who
        // skipped the launcher otherwise mash Esc trying to get out.
        let in_game = ctx
            .usurper_state
            .as_deref()
            .is_some_and(|state| state.is_running());
        if in_game {
            spans.push(Span::styled(
                "\u{b7} menus list their keys \u{b7} Q quits at the main menus ",
                Style::default().fg(theme::TEXT_DIM()),
            ));
        }
    }

    if screen == Screen::Dopewars {
        spans.push(Span::styled(
            "by dopewars.sourceforge.io ",
            Style::default().fg(theme::TEXT_DIM()),
        ));
        // While a game is live, surface the leave key in the chrome (it sits
        // outside the game grid, so it never covers glyphs). Players who skipped
        // the launcher otherwise mash Esc trying to get out.
        let in_game = ctx
            .dopewars_state
            .as_deref()
            .is_some_and(|state| state.is_running());
        if in_game {
            spans.push(Span::styled(
                "· Ctrl-C quit ",
                Style::default().fg(theme::TEXT_DIM()),
            ));
        }
    }

    if screen == Screen::Bashquest {
        spans.push(Span::styled(
            "by github.com/hardlygospel/bashquest ",
            Style::default().fg(theme::TEXT_DIM()),
        ));
        // While a game is live, surface the leave key in the chrome (it sits
        // outside the game grid, so it never covers glyphs). Players who
        // skipped the launcher otherwise mash Esc trying to get out.
        let in_game = ctx
            .bashquest_state
            .as_deref()
            .is_some_and(|state| state.is_running());
        if in_game {
            spans.push(Span::styled(
                "\u{b7} Ctrl-C quit ",
                Style::default().fg(theme::TEXT_DIM()),
            ));
        }
    }

    if screen == Screen::Zork
        && ctx
            .zork_state
            .as_deref()
            .is_some_and(|state| state.game_visible())
    {
        // The ways out lead after the chat's word: every key belongs to the
        // story, and an 80 column title cuts the tail.
        spans.extend(own_game_title_hints(ctx));
        spans.push(Span::styled(
            "· ` step out · QUIT quit · RESTORE menu · SAVE manual save ",
            Style::default().fg(theme::TEXT_DIM()),
        ));
    }
    // The Realm board's chat and an open watch's, put away: the same word
    // every game with a chat carries in the title.
    if screen == Screen::Realm || screen == Screen::Games {
        spans.extend(chat_title_hint(ctx.chat_title_unread));
    }
    if screen == Screen::Codekeep {
        spans.push(Span::styled(
            "by github.com/tooyipjee/codekeep ",
            Style::default().fg(theme::TEXT_DIM()),
        ));
        let in_game = ctx
            .codekeep_state
            .as_deref()
            .is_some_and(|state| state.is_running());
        if in_game {
            spans.push(Span::styled(
                "· Ctrl-C save & quit ",
                Style::default().fg(theme::TEXT_DIM()),
            ));
        }
    }

    if screen == Screen::Dashboard {
        append_home_title_extras(&mut spans, ctx);
    }

    // The clubhouse tavern draws no widget chrome of its own, so the
    // keybinds live up here.
    if screen == Screen::Clubhouse {
        spans.push(Span::styled(
            "· Tab/0-7 pages · arrows/hjkl walk · Enter interact · i say · s sit · w wave · x dance · n out back ",
            Style::default().fg(theme::TEXT_DIM()),
        ));
    }

    if screen == Screen::Arcade && ctx.arcade.is_playing_game {
        append_arcade_title_extras(&mut spans, ctx);
    }

    if ctx.title_offers_hop {
        spans.push(Span::styled(
            "· ` hop in & out ",
            Style::default().fg(theme::TEXT_DIM()),
        ));
    }

    if screen == Screen::Artboard {
        spans.push(Span::styled(
            "by github.com/mevanlc ",
            Style::default().fg(theme::TEXT_DIM()),
        ));
        let gallery_focus = ctx
            .dartboard_state
            .map(|state| (state.gallery().focus(), state.gallery().is_framing()));
        let hints: &[(&str, &str)] = if ctx.artboard_disclaimer_visible {
            if ctx.clubhouse_state.tutorial_forced_step().is_some() {
                &[("S", "show"), ("Enter", "skip")]
            } else {
                &[("V", "view"), ("A", "always view"), ("B", "back to chat")]
            }
        } else if ctx.artboard_interacting {
            &[
                ("active", "draw"),
                ("Space", "drop"),
                ("Esc", "view"),
                ("Ctrl+\\", "owners"),
                ("Ctrl+P", "help"),
            ]
        } else {
            match gallery_focus {
                Some((_, true)) => &[
                    ("framing", "select your work"),
                    ("Shift+arrows/drag", "frame"),
                    ("Enter", "hang"),
                    ("Esc", "cancel"),
                ],
                Some((crate::app::artboard::gallery::state::Focus::Rail, _)) => {
                    &[("rail", "j/k"), ("Enter", "open"), ("Tab", "next page")]
                }
                Some((crate::app::artboard::gallery::state::Focus::Archive, _)) => &[
                    ("archives", "j/k travel"),
                    ("Enter", "board"),
                    ("Esc", "rail"),
                ],
                Some((crate::app::artboard::gallery::state::Focus::List, _)) => &[
                    ("gallery", "j/k"),
                    ("v", "applaud"),
                    ("Enter", "full frame"),
                    ("Esc", "rail"),
                ],
                Some((crate::app::artboard::gallery::state::Focus::Piece, _)) => {
                    &[("piece", "j/k next"), ("v", "applaud"), ("Esc", "back")]
                }
                Some((crate::app::artboard::gallery::state::Focus::Canvas, _)) | None => &[
                    ("view", "pan"),
                    ("Alt+arrows/R-drag", "pan"),
                    ("i", "edit"),
                    ("Esc", "rail"),
                ],
            }
        };
        // The page's own help is Ctrl+P once content has been accepted
        // (`?` is the global guide, here as everywhere).
        let help_hint: &[(&str, &str)] =
            if ctx.artboard_interacting || ctx.artboard_disclaimer_visible {
                &[]
            } else {
                &[("Ctrl+P", "help")]
            };
        for (key, desc) in hints.iter().chain(help_hint) {
            let key_color = if ctx.artboard_disclaimer_visible {
                match *key {
                    "V" => ratatui::style::Color::Yellow,
                    "A" => ratatui::style::Color::Red,
                    "B" => ratatui::style::Color::Green,
                    _ => theme::AMBER_DIM(),
                }
            } else {
                theme::AMBER_DIM()
            };
            spans.push(Span::styled("· ", Style::default().fg(theme::BORDER_DIM())));
            spans.push(Span::styled(
                *key,
                Style::default().fg(key_color).add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::styled(
                format!(" {desc} "),
                Style::default().fg(theme::TEXT_DIM()),
            ));
        }
    }

    if screen == Screen::Scratchpad {
        spans.push(Span::styled(
            "by github.com/minavtafreshi ",
            Style::default().fg(theme::TEXT_DIM()),
        ));
    }

    // People's title bar is only how to move between its sections; what
    // can be done in the current section is the page's footer.
    if screen == Screen::Profiles {
        let hints: &[(&str, &str)] = &[("[ ]", "section")];
        for (key, desc) in hints {
            spans.push(Span::styled("· ", Style::default().fg(theme::BORDER_DIM())));
            spans.push(Span::styled(
                *key,
                Style::default()
                    .fg(theme::AMBER_DIM())
                    .add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::styled(
                format!(" {desc} "),
                Style::default().fg(theme::TEXT_DIM()),
            ));
        }
    }

    Line::from(spans)
}

fn append_arcade_title_extras(spans: &mut Vec<Span<'static>>, ctx: &DrawContext<'_>) {
    let dim = Style::default().fg(theme::TEXT_DIM());

    spans.push(Span::styled("· ", Style::default().fg(theme::TEXT_DIM())));
    spans.push(Span::styled(
        format!(
            "{} ",
            ctx.arcade
                .game_selection
                .title(ctx.arcade.shared_screen(ctx.field))
        ),
        Style::default().fg(theme::TEXT_BRIGHT()),
    ));
    if ctx.arcade.game_selection == LobbyCard::Game(ArcadeGame::Score(ScoreGame::Snake)) {
        spans.push(Span::styled("by github.com/AndreLobato ", dim));
    }
}

fn append_home_title_extras(spans: &mut Vec<Span<'static>>, ctx: &DrawContext<'_>) {
    if let Some(label) = chat::ui::home_title_room_label(&ctx.chat_view) {
        spans.push(Span::styled("· ", Style::default().fg(theme::TEXT_DIM())));
        spans.push(Span::styled(
            format!("{label} "),
            Style::default().fg(theme::TEXT_BRIGHT()),
        ));
    }
}

fn line_width(line: &Line<'_>) -> usize {
    line.width()
}

/// The two titles sharing the app frame's bottom border row: the user's
/// status bar on the left and the sponsor line on the right.
///
/// The sponsor's link is set aside first and the bar gets the rest of the
/// row; segments with no room there are dropped (`statusline::bar::fit`).
/// The one thing that flexes is the sponsor's own "thanks for hanging out",
/// shown only when the fitted bar leaves room for it. A row too narrow for
/// the link at all goes to the bar.
fn app_frame_bottom_titles(
    components: &[StatusComponentSetting],
    data: &crate::app::statusline::data::StatusData<'_>,
    area: Rect,
) -> (
    Option<crate::app::statusline::bar::StatusBar>,
    Option<Line<'static>>,
) {
    let row_width = area.width.saturating_sub(2);
    let link_width = line_width(&sponsor_line(false)) as u16;
    let reserved_for_sponsor = match link_width <= row_width {
        true => link_width,
        false => 0,
    };
    let bar = crate::app::statusline::bar::build_status_bar(
        components,
        data,
        crate::app::statusline::bar::Placement::BottomLeft,
        area,
        reserved_for_sponsor,
    );
    let bar_width = match &bar {
        Some(bar) => line_width(&bar.line),
        None => 0,
    };
    let sponsor = app_frame_sponsor_title(usize::from(row_width).saturating_sub(bar_width));
    (bar, sponsor)
}

/// The sponsor line for the room it is given: with its thanks when that
/// fits, the bare link when only that does, nothing when neither does.
fn app_frame_sponsor_title(sponsor_width: usize) -> Option<Line<'static>> {
    [sponsor_line(true), sponsor_line(false)]
        .into_iter()
        .find(|line| line_width(line) <= sponsor_width)
}

fn sponsor_line(include_thanks: bool) -> Line<'static> {
    let mut spans = Vec::new();
    if include_thanks {
        spans.push(Span::styled(
            " thanks for hanging out ",
            Style::default().fg(theme::TEXT_DIM()),
        ));
        spans.push(Span::styled("☕", Style::default().fg(theme::AMBER())));
    }
    // The link carries its own blank cell on each side: this line is drawn
    // over the bottom border, so without them the `─` glyphs on either side
    // get swallowed into the URL by terminals that linkify what they see.
    spans.push(Span::styled(
        " https://late.sh/thanks ",
        Style::default().fg(theme::AMBER_DIM()),
    ));
    Line::from(spans).right_aligned()
}

#[cfg(test)]
#[path = "render_test.rs"]
mod render_test;

/// The shared board as the frame reads it: the session's state and the clock
/// its ration and ages are told against.
fn field_view(
    field: &crate::app::field::state::FieldState,
) -> crate::app::field::ui::FieldView<'_> {
    let now = chrono::Utc::now();
    crate::app::field::ui::FieldView {
        state: field,
        today: now.date_naive(),
        now,
    }
}
