# Bonsai Context

## Metadata
- Scope: `late-ssh/src/app/bonsai`
- Purpose: local working context for the bonsai branch-graph system.
- Status: Live for every account, planted at first login.
- Parent context: `../../../../CONTEXT.md`

The user-facing name is "Bonsai".

---

## 1. Scope

The bonsai is a persistent branch graph that every account owns:

```text
seed + persistent branch graph + vigor/stress/care actions -> rendered ASCII tree
```

The tree is not a finite ladder of predefined pictures. The visible structure is a persistent record of player decisions: watering, wiring, pruning, pinching, stress, recovery, and future growth.

---

## 2. File Map

```text
late-ssh/src/app/bonsai/
|-- mod.rs              # Module declarations only
|-- state.rs            # Pure state machine: branch graph, growth simulation, care actions, badge scoring
|-- session.rs          # A session's render mirror, its cursor, and the requests it sends the service
|-- render.rs           # The graph renderer (modal canvas, profile section), the fitted preview, the sway, Home's bonsai tile (draw_tile)
|-- modal_ui.rs         # Care workbench modal
|-- modal_input.rs      # Modal key handling
|-- svc.rs              # The one writer: locked actions, the daily chip payout, the change listener, activity events
`-- CONTEXT.md          # This file
```

Related files:

```text
late-core/migrations/056_create_bonsai_v2.sql     # the table, created under its old name
late-core/migrations/177_one_bonsai_for_everyone.sql
late-core/src/models/bonsai.rs                    # `Tree` on `bonsai_trees`: `ensure`, `lock`, `store`, `notify_changed`
late-core/src/models/bonsai_decay_protection.rs   # the Bonsai Decay Shield window
late-core/src/models/user.rs                      # the chat badge join
late-ssh/src/app/profile_modal/
late-ssh/src/app/render.rs
late-ssh/src/app/input.rs
late-ssh/src/app/tick.rs
late-ssh/src/session_bootstrap.rs
late-ssh/src/ssh.rs
late-ssh/src/app/chat/svc.rs
```

---

## 3. Current Architecture

Persistence (the replica rule applied: truth lives in Postgres):
- Table: `bonsai_trees` (created as `bonsai_v2_trees` by migration 056, renamed by 177). One row per user.
- Stores `seed`, `last_watered`, `is_alive`, `vigor`, `water_stress`, `last_simulated_date`, `branch_graph` JSONB, `selected_branch_id`, `mode`, precomputed `badge_glyph`, `planted_at`, and `state_revision`.
- `BonsaiService` is the only writer, and every write has one shape (`lock_settled`, then `Tree::store`): open a transaction, `Tree::ensure` (plants the bare root for an account with no row), `Tree::lock` (`SELECT ... FOR UPDATE`), build a `BonsaiState` from the locked row, `settle` it to today, run the rule, `Tree::store`, `Tree::notify_changed`, commit. Two sessions, or two replicas, acting at once run one after the other on the same tree. Nothing writes a tree from a private copy.
- `state_revision` is owned by `Tree::store` (`state_revision + 1`): it counts stored writes and nothing else. It is not a write guard; the row lock is.
- `BonsaiService::ensure_tree` runs at every session bootstrap: the same locked shape with no action, so the elapsed-day catch-up, the repot, and a badge the current ladder scores differently are stored once however many sessions log in together. A death found there fires `ActivityKind::BonsaiLost` (private).
- `BonsaiService::act_task(user_id, BonsaiCommand, reply)` is the orchestration entry for a care action: span `bonsai.act_task`, the `late_ssh_bonsai_actions_total{action,result}` counter (`stored` / `refused` / `failed`), error logging, activity events after the commit, and the `BonsaiOutcome` sent back to the asking session. `act` is the work half and returns data.
- Every action settles first, so a session left open across midnight pays its dry days before the action lands. A tree that dies in that settle takes no action on top: the session sees it dead, and the next `w` replants.
- Watering is once per UTC day, and the locked row is the only witness: `BonsaiState::apply` refuses with "Already watered today" when the row's `last_watered` is today. The first watering returns `Applied::Watered`, and `act` credits `ChipMove::BonsaiWatered` (200, `source_ref` the date) in the same transaction as the store that stamps `last_watered`, so the day can never be spent without the credit landing. The answer's message says "Watered (+200 chips)".

Session state:
- `App::bonsai` is a `BonsaiSession` (`session.rs`): `tree`, a `BonsaiState` used as a render mirror, plus the channels. `w` on Home opens the care modal (`open_bonsai_modal_globally`) when not composing, whether or not a bonsai tile is on the page; no other page answers it; `Ctrl+B` does nothing.
- A key press never changes the mirror's tree. `modal_input.rs` calls `BonsaiSession::request(BonsaiAction)`, which sends the action with the branch under this session's cursor; one action is out at a time, and a press made while its answer is pending is dropped (every `act_task` holds a pooled connection while it waits for the row lock, so key repeat must not queue one per press). The mirror moves when `BonsaiSession::tick` (called from `App::tick`) drains the answer. The care modal rides `HOT_TICK`, so the answer shows within a frame or two of the commit.
- The selection cursor, `message` and `canvas_hit` (where the last frame drew the modal's canvas) are the only per-session state. Tab, the wheel and a click move the cursor in memory and write nothing. Tab and the wheel walk live tips; a click picks any live branch but the root segment. When a newer tree is installed, a mid-branch pick stays while its branch lives, and a cursor that stood on a tip only stays on a tip (`select_or_keep`, `CursorSpot`), so a tip that grew is never silently a bigger cut. The row's `selected_branch_id` is whatever the last action stored; a branch command names its branch (`BonsaiCommand::Branch { branch_id, .. }`), so an action lands on the branch the acting session was looking at. When that branch is gone (another session pruned it), the action is refused with "Selected branch vanished"; it never falls back to the row's stored cursor.
- Cross-session and cross-replica freshness: `BonsaiService::start_notify_worker` (fed by the process listener, `pg_listener.rs`) turns `bonsai_changed` payloads (the owner's user id) into a process-local `broadcast<Uuid>`. A session that sees its own id asks for `reload_task`; a lagged receiver reloads too. `BonsaiSession::install` drops a tree whose `state_revision` is older than the mirror's, because a reload and an action answer race and can arrive out of order.
- A change committed while the process listener is reconnecting is not replayed (bonsai does nothing on a resync): an idle second session's mirror lags until its owner's next action or change, both of which carry the stored tree. No action is ever decided from the mirror, so a lagging mirror is a display issue only.
- A failed bootstrap load draws `BonsaiState::fallback` (revision -1, "Bonsai is still loading"); the first answer or change notice replaces it. It cannot write anything: no mirror can.
- There is no in-session tick: growth comes from watering and from the settle only.
- The Bonsai Decay Shield (`bonsai_decay_shield_two_weeks`, a `bonsai_consumable`) is read fresh by the service for every settle; the mirror's copy is refreshed from the shop snapshot on tick. `simulate_day` skips the stress and vigor cost on a covered day.

Rendering:
- One plotter, `plot_tree`, puts the graph's cells (branches, then leaf pads, a pad drawn whether or not a shoot has budded out of it) into a grid with the trunk base above the last row at the center column. `render_ascii` adds the pot and is the true render; `canvas_lines` is that at `CANVAS_WIDTH` x `CANVAS_HEIGHT`, which the Home bonsai tile at half the canvas width or more (cut evenly around the trunk when the tile is smaller), the care modal (with the selection highlighted: every cell `x` would remove, so a tip alone or a mid-branch pick with all that grows out of it; `center_lines` leading it inside the wider frame) and the share snippet draw 1:1. The growth rules keep every tip (and its leaf pad reach) inside the canvas, so the modal never cuts anything off.
- The profile's bonsai section draws the true canvas, never the preview: `canvas_lines_in` renders it at its one size, centered in a wider space and cut evenly on both sides around the trunk in a narrower one. Never scaled.
- A Home bonsai tile narrower than half the canvas (`draw_bonsai_inline`) draws `render_preview_lines`: the true canvas fitted by `render_fitted_ascii` into a block the size of the area, less the footer row, kept to an odd width so the trunk stays over the middle of the pot. `PREVIEW_WIDTH` 21 by `PREVIEW_HEIGHT` 13 is the smallest block, below which nothing draws. It never invents anything. When the tree fits, it is the modal's own glyphs, trimmed around the trunk. When it does not, one integer scale factor is applied to both axes so the block keeps the modal's proportions (a wide tree comes out squat, never tall and thin); bare rows (structure only, no foliage, nothing mid-pinch) are dropped from the pot upward, the trunk base always kept, only as far as needed to stop the height forcing a larger factor than the width already does. A preview cell that gathered one sample keeps that sample's glyph; several samples resolve to the dominant kind, foliage as density glyphs (`@` / `*` / `#` by count), structure as its commonest glyph. The preview pot is `[=====]`.
- The modal, Home's bonsai tile, and the profile's bonsai section all apply `apply_sway` off the wall tick and ride the `ANIM_HALF_TICK` tier (the quarter tier once the session has been idle five minutes). The profile modal takes `wall_tick` in `draw`, and `tick.rs` marks it changed on the `anim_half` edge while it shows a tree (`ProfileModalState::bonsai()`).
- The care modal is sized to the canvas (`CANVAS_WIDTH + 12` by `CANVAS_HEIGHT + 7`): the tree, a blank row, two status rows, a two-row key footer. The status row ends with the branch count against the cap (`42/128 branches`), which reads `128/128 full: cut to make room` at the cap. A left click on Home's bonsai tile opens the modal (`app/input.rs::handle_bonsai_click`) and waters a living tree (`modal_input.rs::water_from_tile_click`); a dead tree only opens it, so a replant stays the `w` key.
- Profile views and session mirrors are both `BonsaiState::view_only`: the row settled to today in memory, for drawing. `BonsaiState` has no way to write.
- Child branches do not redraw their parent joint cell; only root segments draw their starting cell. This keeps one-cell graph segments from visually collapsing into uneven long ASCII runs.

Chat badge:
- `bonsai_trees.badge_glyph` is joined in `User::list_chat_author_metadata` as `bonsai_badge_glyph`; `chat/svc.rs` shows it when non-empty. No row yet (a user who has not logged in since migration 177) or an empty glyph (a dead tree) shows nothing.
- Every locked write stores the freshly scored `badge_glyph`, and `ensure_tree` stores when the current ladder scores the loaded tree differently, so trees migrate across badge-threshold changes without requiring a care action.

---

## 4. Branch Graph Model

`BonsaiGraph` stores:

```text
version
next_id
branches: Vec<Branch>
```

`Branch` stores:

```text
id
parent_id
start_x/start_y
end_x/end_y
thickness
age
vigor
status
bend_x/bend_y
last_pruned_day
ramification
last_pinched_age
```

Statuses:
- `Growing`: normal live branch/tip.
- `Wired`: live branch/tip with remembered directional bias.
- `Pinched`: compact branch that was just pinched and will not grow.
- `NeedsPinch`: compact branch ready for the next pinch step.
- `LeafPad`: terminal growth converted into compact foliage.
- `Cut`: legacy pruned segment; new cuts remove segments instead of leaving scars.
- `Deadwood`: dead retained structure.

Important concept: user actions should affect future geometry, not only the current frame. Wiring sets bend memory. Cutting removes the selected branch and descendants. Pinching marks the selected tip as compact growth; it must be pinched three times over separate growth moments to become a leaf pad, and pinched branches do not keep extending. Splitting marks the selected tip for the next growth wave; it forks only if both target cells are open.

Branches are stored as one-cell growth segments. Growth adds a new child segment instead of extending the selected branch endpoint, so selecting/cutting a branch id targets that exact segment and descendants downstream from it.

Branch cap: `MAX_BRANCHES = 128` (`state.rs`, raised from 96 when back-budding arrived). Every branch-adding path checks it independently, defense-in-depth rather than one gate: `BonsaiGraph::add_branch`, `grow_tips_once` and `grow_tip_once` before spending a growth-wave slot, the side-shoot spawn, `split_tip_once` (`+2` since a split needs two new branches), `bud_once`, and the graph-normalize/migration path. At the cap growth silently adds nothing, and the care modal's status row says "full: cut to make room" (`BonsaiState::is_full`) so a still tree reads as a prompt, not a bug; steering, pinching, cutting, and splitting still work, and any cut reopens growth. `grow_graph_once` has no early return at the cap on purpose: the wave still ages branches and turns a set pinch into `NeedsPinch`, so pinching keeps cycling on a full tree (it once froze there, because the cap check sat above that bookkeeping). Deadwood keeps its cells: it is not selectable and not cuttable today. The chat badge score is presence-derived from the graph (branch length plus leaf-pad weight, see section 7), so it is bounded by this same cap.

---

## 5. Simulation

Main state values:
- `vigor`: overall growth strength.
- `water_stress`: dry/neglect pressure.
- `last_simulated_date`: UTC date used to catch up elapsed daily growth.
- `last_watered`: UTC daily watering gate.

The pot:
- Every growth target must satisfy `target_in_canvas`: `|x| <= TIP_MAX_ABS_X` (38) and `1 <= y <= TIP_MAX_Y` (23), checked in `growth_target_is_open`, the one choke point every branch-adding path goes through. A leaf pad reaches 2 cells sideways and 1 up, hence the margin inside the 81 x 26 canvas, which is wider than tall because a bonsai spreads and a cell is twice as tall as wide. The canvas is the care modal's tree area, so the restriction is the frame the player is looking at.
- Length budgets (`run_budget` by `order_and_run`): the trunk and first arms run 4 single-file cells, the next two orders 3, deeper 2. A tip at its budget forks (`split_tip_once`) when a fork is open; when it is not, it extends one cell as usual and is asked to fork again next wave, so a crowded crown creeps toward the canvas edge rather than dying in place (the canvas bound and the branch cap are the only hard stops). A steer stores the key's direction as the tip's bend, replacing any lean it had (one inherited from a wired parent included), and `growth_step` reads a bend as an absolute direction: `↑` is straight up however the segment leans. A wired tip (status `Wired`) extends where it was told, once: the wire is spent on that extension (the tip returns to `Growing`), and the new segment inherits the bend as a lean for one more cell (its own child gets no bend), so a steer is a two-cell bend that then forks on budget like any other tip. A child that inherited `Wired` would turn a steered arm into an unforking pole. `split_candidates` draws each fork's two arms from a seeded roll, one arm per side: the trunk's fork is mostly both-rising with the odd level arm; deeper forks mix both rising, one level, both level, and occasionally one drooping arm, so a crown is not a ladder of `\ /`.
- `trunk_step`: the trunk goes straight, leans one cell to the seed's side, then straight, and forks at four cells.
- `natural_steps`: a free tip (not wired, not the trunk) meanders around its heading with a seeded roll per step: keep going, one notch toward level, one notch toward up, and at order 4+ sometimes a droop. Young orders mostly climb, deeper orders drift level and hang. The rolled step comes first and the others follow as fallbacks when a cell is taken, so a taken cell costs the wave nothing. The other diagonal is the last fallback. `candidate_steps` is the one list of steps a tip would take (wire, trunk, or meander), and `tip_can_grow` checks exactly that list, so the wave filter, the bud gate, and the growth itself can never disagree (if they disagree, the oldest tip the filter accepts but the meander never tries is picked every wave, fails every wave, and starves the rest). `tip_parked`: a tip against the ceiling or a side wall grows nothing (a wire can still pull it back in), does not hold the bud gate, and the tree's energy goes to buds, which prefer room. Nothing slides or climbs along the pot.
- The bud gate counts only shoots that can still grow (`tip_can_grow`: the straight step or any level or rising step has an open cell), so tips parked against the pot or wedged in the crown never hold the gate shut. Bud sites are ordered by `open_run`, the empty level run the shoot would face on its side, so new arms go toward empty space rather than into the crown.
- Back-budding (`bud_once`, run at the end of every growth wave, including waves with no growing tip at all): two kinds of site at `end_y >= 2`. A live interior segment carrying exactly one live child throws a shoot leaning away from that child. A leaf pad with no shoot yet throws one out of its foliage (the renderer keeps drawing the pad; `plot_leaf_pad` does not require the pad to be a tip). Watering buds one site, a plain day one on a one-in-four roll, a dry day none; vigor under 40 or stress 60+ buds nothing, and neither does a tree with `MAX_OPEN_SHOOTS` (4) growing or wired tips still open off the trunk: tend the shoots you have and the tree offers more, which is what keeps an admin-watered tree from outrunning anyone's pinching. This is what puts foliage at every height and keeps a pinched-out tree in play: pinch the shoot three times and the pad has moved outward by a cell, denser.
- `repot_into_canvas` runs in `settle`: branches whose end lies outside the canvas are cut with their descendants (trunk untouched), and the service stores the result.

Growth paths:
- Daily catch-up happens in `BonsaiState::settle` via `apply_elapsed_days(today)`, under the row lock at login and before every action.
- Watering grants vigor, reduces stress, and triggers extra growth attempts. There is no passive in-session growth.
- Dry elapsed days increase stress, reduce vigor, and can create wild growth or deadwood.
- Each growth event is a small wave, not a single tip: split-marked tips resolve first, then the selected tip, then the other live tips in rotation (`growth_tip_order`): the tip that has waited longest since it appeared (highest `age`) goes first, tips with nowhere to grow (`tip_can_grow`) are skipped so they never waste a slot, and the tiebreak hash is salted with `graph.next_id` so repeated waterings on one day never pick the same favourites. Water/high vigor grows the broadest wave; stress can narrow it.

Per-day rates (`simulate_day`):
- Dry day: `water_stress += 11` (clamp 0..120), `vigor -= 7` (floor 0).
- Watered day: `water_stress -= 4` (floor 0), `vigor += 2` (cap 100).
- Watering action (`water`): `water_stress -= 35` (floor 0), `vigor += 18` (cap 100), plus a growth wave.
- Pinch: `vigor -= 2`. Cut: `vigor -= 4`, except a fresh trim, which is free: every segment the cut removes is `Growing` or `Wired` and at most `FRESH_SHOOT_MAX_AGE` (3) waves old, about two days. Snipping new extension is upkeep; cutting established wood or pinched foliage still costs. Without it a finished shape could never reach full vigor, since every watering grows shoots that cost more to remove than the watering gave.

Current death model:
- If `water_stress >= 100` and `vigor == 0`, the tree is marked dead and weak tips become deadwood.
- This is intentionally less binary than a flat dry-day cutoff.
- Survival without watering: `water_stress` crosses 100 by ~dry day 10, so `vigor == 0` is the gate. Vigor reaches 0 after `ceil(vigor / 7)` dry days, giving a death window of about 10 dry days from a fresh plant (vigor 70) up to 15 dry days from full health (vigor 100).

---

## 6. Input Model

Modal keys:

```text
w          water or replant if dead
tab / n    select next live branch
shift-tab  select previous live branch
wheel      scroll-select previous/next live branch
click      select the live branch under the pointer, mid-branch included
←↓↑→ / hjkl steer selected tip's future growth
y / u      steer selected tip up-left / up-right
x          prune selected branch (free on fresh growth, see section 5)
p          pinch selected tip toward a leaf pad; needs 3 pinches over time
s          split selected tip on next growth if both target cells are open
c          copy share snippet
?          open Bonsai help
q / Esc    close
```

Current interaction limitations:
- A left click only selects, never acts: a cut cannot be undone. `modal_ui.rs::CanvasHit` turns the frame position into a canvas cell, undoing the sway of the frame that was drawn (`sway_offset`, shared with `apply_sway`), and `render.rs::branch_at` picks the branch on that cell, or from empty canvas the nearest live one within two columns or one row. The root segment, deadwood and the pot pick nothing.
- A branch behind the tips can only be cut: steer, pinch and split refuse it. Tab from there lands on a tip it leads to.
- Wiring records future growth bias; it does not instantly extend the branch.
- Pruning the trunk is intentionally blocked in the prototype.
- If the tree is dead, the first `w` replants and returns; a later `w` waters.
- Foliage is earned: pinch a tip, wait for it to become ready again, and repeat until the third pinch turns it into a leaf pad.
- Splits are explicit: `s` marks a tip, and the next growth wave forks it only when both split target cells are unoccupied. High stress can still create messier random side shoots.

---

## 7. Badge Scoring

Badge intent: keep the familiar bonsai badge meaning "this person is invested here", but derive it from actual rendered/tree presence instead of a points ladder.

Current implementation:
- Computes graph presence from live branch length plus leaf-pad weight.
- Applies a health/stress multiplier.
- Maps score to the familiar glyph ladder:

```text
0-16      ·
17-40     sprout
41-80     sapling
81-150    pine
151-240   tree
241-360   blossom
361+      flower
```

These thresholds are doubled from the original prototype ladder; the final flower badge now requires a 361+ health-adjusted graph-presence score.

Dead trees return an empty badge.

Important invariant: a huge neglected mess should not automatically be prestigious. Health/stress must keep mattering.

---

## 8. Critical Invariants

- `mod.rs` stays declaration-only.
- Rendering comes from graph state, never from static ASCII stage templates.
- The stored row is the truth. Every write goes through `BonsaiService` under `Tree::lock`; a session never decides an action from its mirror and never writes. Do not add a save-from-memory path.
- The daily chips are paid in exactly one place, `BonsaiService::act` on `Applied::Watered`, in the transaction that stamps `last_watered`. No other path credits `ChipMove::BonsaiWatered`.
- Badge metadata must stay cheap for chat; use the persisted `badge_glyph`, not per-message graph rendering.
- The renderer must tolerate narrow areas without panics: out-of-grid cells are dropped, never indexed.
- The care modal shows the whole canvas 1:1, always; the growth rules guarantee it fits. Small surfaces show the preview, which reads the true canvas and never invents cells: when it must shrink, drop bare rows first, then scale both axes by one integer factor. No crop, no camera.
- Unit tests for `state.rs` and `render.rs` stay pure logic/rendering tests; `svc_test.rs` is the DB-backed slice (planting, settling, the once-a-day watering under concurrency), `session_test.rs` drives two mirrors of one account, and `late-core/src/models/bonsai_test.rs` pins the lock against lost updates.

---

## 9. Current Rough Edges

- Renderer is functional, not final art.
- Branch geometry is simple and can create awkward silhouettes.
- No seasonal cycles, flowering schedule, scar aging, root work, or repot mechanics yet.
- The budgets, bud rates, and canvas size are first guesses, tuned by feel.
- Deadwood cannot be selected or cut, so its cells are lost for the life of the tree. A jin-removal action (cut deadwood) is the obvious next care verb.
- `branch_graph` JSON has `version`, but no migration/upgrade path exists yet.

---

## 10. Desired Direction

The interesting version is a small horticulture sim, not a cosmetic randomizer:

- Let branches compete for vigor.
- Let neglected growth become recoverable-but-ugly before death.
- Make pruning create deadwood and back-budding without noisy scar glyphs.
- Make wiring affect future growth more than instant shape.
- Make leaf pads emerge from terminal tips and pinching history.
- Add seasonal overlays as renderer texture, not separate templates.
- Cut back to the fork: make `x` walk toward the trunk while each segment has a single live child, so a long single-file run goes in one press.
