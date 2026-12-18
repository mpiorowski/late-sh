// Key routing for Lateania.
//
// Key scheme:
//   - Before choosing a class: 1-5 pick Warrior/Mage/Cleric/Rogue/Ranger.
//   - Movement: w/a/s/d and arrows (N/S/E/W); < or , up and
//     > or . down (also shown as a hint in-game when a room has a vertical exit).
//   - Combat: space/x attack; 1-9 use the ability in that action-bar slot (0 is
//     slot 10; deeper rosters cast from the Abilities panel); Q quaffs the best
//     healing potion without leaving the view; C coats your weapon with the
//     coat the foe in front of you likes least; z flee.
//   - Companion care: G feeds and tends your own companion from anywhere
//     (20g; four loyalty-raising meals a UTC day, and past them it still
//     mends). ~ does the same, except that if a wild
//     adoptable creature shares the room and your own pet doesn't need
//     tending, ~ feeds it instead (Genesys) - five days running wins it
//     over as a stray, kept on top of any pet you already have.
//   - Villagers (Genesys): press o to talk to one and hear their line back
//     (sometimes plain colour, sometimes a real clue). Always announced up
//     front in the room description, never hidden behind a menu.
//   - Travel: r speaks the word of recall (free, warps to Embergate);
//     : fixes a personal waypoint here; / warps to it from anywhere (a gold
//     cost) - the far run back from the Frontier's deep levels doesn't have
//     to be walked every time.
//   - Death: while a corpse, r (or Enter) releases to the temple; g casts the
//     Resurrection rite on a fallen adventurer in the room (holy/nature classes).
//   - World: y works a resource node here (chop/mine/fish/forage/skin);
//     u opens the crafting panel where a craft station stands.
//   - Map: m cycles overhead field (pan around) -> land graph (which country
//     touches which, and how deep each one runs) -> closed; x marks the crosshair room as
//     where you're headed, and the room panel then names the next exit to
//     take until you get there; M toggles RPG mode (the live walk-around
//     field beside the room) on/off - off is a plain text MUD.
//   - = shows the room rail (the wide layout's side panel) full screen;
//     the phone layout has no rail, so this is how it reads the whole room.
//   - ! opens the Leaderboard: top adventurers currently online by level,
//     pvp kills, and gold (read-only). Not `?`, which late.sh reserves
//     globally for a cross-door help overlay.
//   - Panels: c character (lowercase only - C coats a weapon), v abilities,
//     o look, b shop, t inventory ("things"),
//     p the Stable (companion vendor) where one stands. In the Stable, Enter
//     buys the selected beast and x feeds/tends the one you have. q opens the
//     Animal Taming panel where a tameable wild beast roams (Enter attempts the
//     tame). n opens the housing ledger (buy a deed at the clerk, furnish a home
//     you own from inside).
//     In a list panel, 1-9 select a row, Enter activates (equip/use/buy),
//     w/s move the cursor, x sells (inventory). In the Abilities panel x
//     instead arms the selected ability for swapping (a second x swaps,
//     x on the same row cancels), and while armed r restores the natural
//     order. List panels auto-scroll to follow the cursor; [ / ] scroll
//     the cursor-less text panels.
//   - Chat: ' opens the say line, sent to the room by default. Lead the
//     message with "/z " (or "/zone ") for everyone in the same named zone,
//     or "/w " (or "/world ") for every adventurer in Lateania right now.
//     Always world-local - none of it reaches late.sh's own chat.
//   - Esc leaves the world for the Games hub.
//
// A full typed command prompt needs an input-capture mode; deferred.

use super::{
    classes::Class,
    state::{Panel, State},
    world::Dir,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputAction {
    Ignored,
    Handled,
    Leave,
    /// Backtick: leave the world (autosave, same as a confirmed Esc) and hop
    /// onward on the backtick workspace cycle, arming the recency window
    /// that keeps Lateania on the cycle for a quick rejoin.
    Detach,
}

/// Route a mouse event to the combat action bar. A left click on a chip runs the
/// same action its key would; everything else (other buttons, scroll, clicks off
/// a chip) is ignored so the keyboard-driven view is untouched.
pub fn handle_mouse(state: &mut State, mouse: crate::app::input::MouseEvent) -> bool {
    use crate::app::input::{MouseButton, MouseEventKind};
    if mouse.kind != MouseEventKind::Down || mouse.button != Some(MouseButton::Left) {
        return false;
    }
    // The archetype and attribute-point gates hold every key until a choice
    // is made (see `handle_key`); the chips drawn behind them are no way
    // round that.
    let view = state.view();
    if !view.archetype_choices.is_empty() || !view.score_offer.is_empty() {
        return false;
    }
    state.click_combat(mouse.x, mouse.y)
}

pub fn handle_key(state: &mut State, byte: u8) -> InputAction {
    // While composing a chat line, keys feed the line until Enter (send) or Esc
    // (cancel). This runs before the Esc-leaves check so Esc cancels compose
    // rather than leaving the world. Chat is world-local (never hits late.sh).
    if state.chat_active() {
        match byte {
            0x1B => state.chat_cancel(),
            b'\r' | b'\n' => state.chat_send(),
            0x7f | 0x08 => state.chat_backspace(),
            0x20..=0x7e => state.chat_push(byte as char),
            _ => {}
        }
        return InputAction::Handled;
    }
    // Lateania reserves Esc for returning to its landing page, but a single
    // stray Esc must never instantly drop a player out of a persistent
    // world: the first press only arms a short confirmation window (shown
    // in the title bar); a confirming second Esc within that window is what
    // actually leaves. `screen::handle_active_lateania_key` must route every
    // byte through this function (including Esc) for both the chat-cancel
    // check above and this confirm gate to ever run.
    if byte == 0x1B {
        if state.confirm_leave() {
            return InputAction::Leave;
        }
        state.arm_leave_confirm();
        return InputAction::Handled;
    }
    // Backtick detaches like the roguelike doors: a single press, no confirm
    // gate, because it hops between games rather than quitting, and the leave
    // it performs is the same autosaved leave Esc-Esc already allows (mid
    // combat included). Runs after the chat capture above so ` still types
    // into a say line.
    if byte == b'`' {
        return InputAction::Detach;
    }

    let view = state.view();
    if !view.joined {
        state.ensure_player_present();
        return InputAction::Handled;
    }

    // Class selection gate: until a class is chosen, w/s move the highlight and
    // Enter chooses it; 1-9 quick-pick the first nine; r rerolls the scores.
    if !view.classed {
        match byte {
            b'w' | b'W' | b'k' | b'K' => state.class_cursor_up(),
            b's' | b'S' | b'j' | b'J' => state.class_cursor_down(),
            b'\r' | b'\n' => state.choose_class_at_cursor(),
            b'1'..=b'9' => {
                let i = (byte - b'1') as usize;
                if i < Class::ALL.len() {
                    state.choose_class(Class::ALL[i]);
                } else {
                    return InputAction::Ignored;
                }
            }
            b'r' | b'R' => state.reroll(),
            _ => return InputAction::Ignored,
        }
        return InputAction::Handled;
    }

    // Dead gate: a fallen player is a corpse and can only wait for a
    // resurrection or release to the temple (r or Enter). Esc still leaves
    // (handled above).
    if view.dead {
        match byte {
            b'r' | b'R' | b'\r' | b'\n' => state.release(),
            _ => return InputAction::Ignored,
        }
        return InputAction::Handled;
    }

    // Archetype selection gate: once eligible at level 10, the view offers two
    // paths and nothing else is reachable until one is chosen. 1/2 pick.
    if !view.archetype_choices.is_empty() {
        match byte {
            b'1'..=b'9' => {
                let i = (byte - b'1') as usize;
                if i < view.archetype_choices.len() {
                    state.choose_archetype(i);
                } else {
                    return InputAction::Ignored;
                }
            }
            _ => return InputAction::Ignored,
        }
        return InputAction::Handled;
    }

    // Attribute point gate: an earned point is placed before anything else,
    // 1-6 on the six scores in sheet order. Sits behind the archetype gate,
    // which the view keeps exclusive (`score_offer` is empty while a
    // crossroads is open).
    if !view.score_offer.is_empty() {
        match byte {
            b'1'..=b'6' => state.spend_score_point((byte - b'1') as usize),
            _ => return InputAction::Ignored,
        }
        return InputAction::Handled;
    }

    let panel = state.panel();
    let in_list = matches!(
        panel,
        Panel::Inventory
            | Panel::Shop
            | Panel::Examine
            | Panel::Titles
            | Panel::Follow
            | Panel::Stable
            | Panel::Taming
            | Panel::Housing
            | Panel::Portal
            | Panel::Board
            | Panel::Services
            | Panel::Appearance
            | Panel::Crafting
            | Panel::Abilities
            | Panel::Quests
    );

    // Number keys: select a list row when a list panel is open, else use an ability.
    if (b'1'..=b'9').contains(&byte) {
        let n = (byte - b'1') as usize;
        if in_list {
            // Move cursor to the chosen row, then activate it.
            // (cursor_down/up keep us in-bounds; jump by stepping.)
            select_row(state, n);
            state.activate_selection();
        } else {
            state.use_ability(byte - b'0');
        }
        return InputAction::Handled;
    }

    // `0` reaches the tenth hotbar slot; rosters deeper than that cast from
    // the Abilities panel (v, then Enter on the row).
    if byte == b'0' && !in_list {
        state.use_ability(10);
        return InputAction::Handled;
    }

    // Batch-sell shortcuts, only inside the Inventory panel (so they don't shadow
    // the global meanings of A/C/J elsewhere): A = sell all loose gear, C = sell
    // commons, J = sell junk (anything that wouldn't improve you). All keep your
    // potions and equipped gear, and need a merchant present.
    if panel == Panel::Inventory {
        use super::svc::SellBatch;
        match byte {
            b'A' => {
                state.sell_batch(SellBatch::All);
                return InputAction::Handled;
            }
            b'C' => {
                state.sell_batch(SellBatch::Common);
                return InputAction::Handled;
            }
            b'J' | b'j' => {
                state.sell_batch(SellBatch::NonUpgrades);
                return InputAction::Handled;
            }
            _ => {}
        }
    }

    // In the Abilities panel, `x` arms a row for swapping; while one is armed,
    // `r` drops the custom order and returns the bar to its natural order. The
    // capture runs before `r`'s recall binding so swap mode temporarily owns the
    // key; anywhere else `r` still recalls.
    if panel == Panel::Abilities
        && state.ability_swap_source().is_some()
        && (byte == b'r' || byte == b'R')
    {
        state.ability_reset_order();
        return InputAction::Handled;
    }

    // The overhead world map captures pan keys (wasd/hjkl) and Enter (re-centre)
    // while it's open; every other key falls through, so panel keys still work
    // and `m` closes the map.
    if state.map_open() {
        match byte {
            b'w' | b'W' | b'k' | b'K' => {
                state.pan_map(0, -1);
                return InputAction::Handled;
            }
            b's' | b'S' | b'j' | b'J' => {
                state.pan_map(0, 1);
                return InputAction::Handled;
            }
            b'a' | b'A' | b'h' | b'H' => {
                state.pan_map(-1, 0);
                return InputAction::Handled;
            }
            b'd' | b'D' | b'l' | b'L' => {
                state.pan_map(1, 0);
                return InputAction::Handled;
            }
            b',' | b'<' => {
                state.change_map_level(1); // view a level up
                return InputAction::Handled;
            }
            b'.' | b'>' => {
                state.change_map_level(-1); // view a level down (underground)
                return InputAction::Handled;
            }
            b'\r' | b'\n' => {
                state.recenter_map();
                return InputAction::Handled;
            }
            b'x' | b'X' => {
                // Mark the crosshair room as where you're headed. The room
                // panel then carries the next exit to take until you arrive,
                // which is the one thing the picture can't say: a zone
                // boundary is a jump in the coordinate field, not a direction.
                state.toggle_map_dest();
                return InputAction::Handled;
            }
            b'q' => {
                // Toggle the active-quest overlay (`!` markers and border
                // arrows for quest targets). Captured here so a taming room
                // can't swallow the key while the map is open; `Q` stays
                // quaff, map open or not.
                state.toggle_map_quests();
                return InputAction::Handled;
            }
            _ => {}
        }
    }

    match byte {
        // Panels.
        b'c' => {
            state.toggle_panel(Panel::Character);
            InputAction::Handled
        }
        b'C' => {
            // Coat the weapon in one keystroke, the sibling of `Q`. Shift-c no
            // longer opens the character sheet; plain `c` still does, and the
            // game already splits three other pairs this way (q/Q, g/G, m/M).
            state.coat();
            InputAction::Handled
        }
        b'v' | b'V' => {
            state.toggle_panel(Panel::Abilities);
            InputAction::Handled
        }
        b't' | b'T' => {
            state.toggle_panel(Panel::Inventory);
            InputAction::Handled
        }
        b'b' | b'B' => {
            // Shop only opens where a merchant stands.
            if view.shop.is_some() {
                state.toggle_panel(Panel::Shop);
            }
            InputAction::Handled
        }
        b'p' | b'P' => {
            // The companion vendor only opens at a capital Stable.
            if view.stable.is_some() {
                state.toggle_panel(Panel::Stable);
            }
            InputAction::Handled
        }
        b'n' | b'N' => {
            // The housing ledger opens at the clerk or inside a home you own.
            if view.housing.is_some() {
                state.toggle_panel(Panel::Housing);
            }
            InputAction::Handled
        }
        b'q' => {
            // The Animal Taming panel opens where a tameable wild beast roams.
            if view.taming.is_some() {
                state.open_taming();
            }
            InputAction::Handled
        }
        b'Q' => {
            // Quaff the best healing potion in one keystroke - meant for combat,
            // so you never leave the view (and lose sight of the health bars)
            // just to drink. Works anywhere; a beast-taming room still tames on
            // lowercase `q`.
            state.quaff();
            InputAction::Handled
        }
        b'G' => {
            // Your own companion, always, wherever you stand. `~` is the
            // feed-whatever-matters key that courts strays.
            state.feed_companion();
            InputAction::Handled
        }
        b'~' => {
            // Feed and tend your companion, wherever you stand - no more
            // walking a downed pet all the way back to a capital's Stable.
            state.feed_pet();
            InputAction::Handled
        }
        b'i' | b'I' => {
            // The waystone menu opens when standing on a portal. (Moved off `y`,
            // which the gather action uses.)
            if view.portal.is_some() {
                state.open_portal();
            }
            InputAction::Handled
        }
        b'm' => {
            // Cycle the map: the pan-around overhead field, then the land graph
            // (every country and the roads between them), then closed.
            state.cycle_map();
            InputAction::Handled
        }
        b'M' => {
            // Toggle RPG mode: the live walk-around field beside the room, or a
            // plain text MUD when off.
            state.toggle_rpg_mode();
            InputAction::Handled
        }
        b'o' | b'O' => {
            // Open the Examine list (the "look at things" panel) and refresh the
            // room description in the log.
            state.toggle_panel(Panel::Examine);
            state.look();
            InputAction::Handled
        }
        b'k' | b'K' => {
            // Titles: a selectable list; choose which one to display.
            state.toggle_panel(Panel::Titles);
            InputAction::Handled
        }
        b'j' | b'J' => {
            // Quest journal (read-only).
            state.toggle_panel(Panel::Quests);
            InputAction::Handled
        }
        b'!' => {
            // Leaderboard: top adventurers currently online (read-only).
            // Not `?` - late.sh reserves that globally across every door
            // game for a cross-door help overlay
            // (`app::input::door_games_allows_global_help`), so a Lateania
            // binding on `?` is intercepted before this function ever runs.
            state.toggle_panel(Panel::Leaderboard);
            InputAction::Handled
        }
        b'=' => {
            // The room rail full screen: the phone layout has none, and this
            // gives it the rail's whole room summary without a second layout.
            state.toggle_panel(Panel::Rail);
            InputAction::Handled
        }
        b';' => {
            // Retreat to the nearest safe haven (out of combat only) - the
            // way back to a maze zone's gate without walking it.
            state.retreat();
            InputAction::Handled
        }
        b'r' | b'R' => {
            // Word of recall: warp back to the Town Square (out of combat only).
            state.recall();
            InputAction::Handled
        }
        b':' => {
            // Fix a personal waypoint here - the far run between Embergate and
            // the Frontier's deep levels for healing/resurrecting shouldn't be
            // a full re-walk every time.
            state.set_waypoint();
            InputAction::Handled
        }
        b'/' => {
            // Warp to the marked waypoint, from anywhere (a gold cost, unlike
            // the free word of recall).
            state.warp_to_waypoint();
            InputAction::Handled
        }
        b'f' | b'F' => {
            // Toggle auto-following another adventurer in the room.
            state.follow();
            InputAction::Handled
        }
        b'g' => {
            // Resurrection rite: revive the nearest fallen adventurer here.
            state.resurrect();
            InputAction::Handled
        }
        b'e' | b'E' => {
            // Open the appearance / bio builder.
            state.open_appearance();
            InputAction::Handled
        }
        b'y' | b'Y' => {
            // Work a resource node here (chop/mine/fish/forage/skin).
            state.gather();
            InputAction::Handled
        }
        b'u' | b'U' => {
            // The crafting panel opens where a craft station stands.
            if view.crafting.is_some() {
                state.toggle_panel(Panel::Crafting);
            }
            InputAction::Handled
        }
        b'\'' => {
            // Open the chat line: says to the room by default; lead with
            // "/z " (zone) or "/w " (world) to reach further. World-local
            // either way; never leaks into late.sh.
            state.open_chat();
            InputAction::Handled
        }
        b'\r' | b'\n' => {
            if in_list {
                state.activate_selection();
            } else {
                state.attack();
            }
            InputAction::Handled
        }
        // Cursor movement inside list panels; otherwise N/S movement.
        b'w' | b'W' => {
            if in_list {
                state.cursor_up();
            } else {
                state.go(Dir::North);
            }
            InputAction::Handled
        }
        b's' | b'S' => {
            if in_list {
                state.cursor_down();
            } else {
                state.go(Dir::South);
            }
            InputAction::Handled
        }
        b'a' | b'A' | b'h' | b'H' => {
            state.go(Dir::West);
            InputAction::Handled
        }
        b'd' | b'D' | b'l' | b'L' => {
            state.go(Dir::East);
            InputAction::Handled
        }
        b'<' | b',' => {
            state.go(Dir::Up);
            InputAction::Handled
        }
        b'>' | b'.' => {
            state.go(Dir::Down);
            InputAction::Handled
        }
        // Combat.
        b'x' | b'X' => {
            if panel == Panel::Follow {
                state.stop_follow();
            } else if panel == Panel::Appearance {
                // The secondary action cycles the trait the other way.
                state.cycle_appearance(-1);
            } else if panel == Panel::Abilities {
                // First press arms the selected ability for swapping; the
                // second press (on the target row) swaps them.
                state.ability_swap_selection();
            } else if in_list {
                state.sell_selection();
            } else if matches!(panel, Panel::Room | Panel::Rail | Panel::Character) {
                state.attack();
            }
            InputAction::Handled
        }
        b' ' => {
            state.attack();
            InputAction::Handled
        }
        b'z' | b'Z' => {
            state.flee();
            InputAction::Handled
        }
        // Scroll the side panel, in every panel, always: a cursor-less one
        // shifts its offset, a list walks its cursor (which drags the view).
        b'[' => {
            state.scroll_up();
            InputAction::Handled
        }
        b']' => {
            state.scroll_down();
            InputAction::Handled
        }
        _ => InputAction::Ignored,
    }
}

/// Move the list cursor to row `target` by stepping (keeps in-bounds clamping).
fn select_row(state: &mut State, target: usize) {
    let cur = state.cursor();
    if target > cur {
        for _ in 0..(target - cur) {
            state.cursor_down();
        }
    } else {
        for _ in 0..(cur - target) {
            state.cursor_up();
        }
    }
}

pub fn handle_arrow(state: &mut State, key: u8) -> bool {
    // Arrow keys do nothing while composing a chat line (they'd otherwise move).
    if state.chat_active() {
        return true;
    }
    // While the overhead map is open, arrows pan the camera instead of moving.
    if state.map_open() {
        match key {
            b'A' => state.pan_map(0, -1),
            b'B' => state.pan_map(0, 1),
            b'C' => state.pan_map(1, 0),
            b'D' => state.pan_map(-1, 0),
            _ => return false,
        }
        return true;
    }
    let in_list = matches!(
        state.panel(),
        Panel::Inventory
            | Panel::Shop
            | Panel::Examine
            | Panel::Titles
            | Panel::Follow
            | Panel::Stable
            | Panel::Taming
            | Panel::Housing
            | Panel::Portal
            | Panel::Board
            | Panel::Services
            | Panel::Appearance
            | Panel::Crafting
            | Panel::Abilities
            | Panel::Quests
    );
    match key {
        b'A' => {
            if in_list {
                state.cursor_up();
            } else {
                state.go(Dir::North);
            }
        }
        b'B' => {
            if in_list {
                state.cursor_down();
            } else {
                state.go(Dir::South);
            }
        }
        b'C' => state.go(Dir::East),
        b'D' => state.go(Dir::West),
        _ => return false,
    }
    true
}
