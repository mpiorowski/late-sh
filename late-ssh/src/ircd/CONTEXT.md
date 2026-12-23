# late.sh IRC Context

## Metadata
- Domain: embedded IRC server for late.sh chat
- Primary audience: LLM agents working in `late-ssh/src/ircd`, IRC token auth, or IRC/chat integration paths
- Status: Active
- Parent context: `../../../CONTEXT.md`
- Related context: `../app/chat/CONTEXT.md`

---

## 1. Scope

This file owns context for the embedded IRC daemon (`ircd`) that exposes late.sh chat to normal IRC clients.

Included here:
- IRC listener/config/TLS behavior.
- IRC registration and token auth.
- Nick/channel/DM projection between IRC protocol concepts and late.sh users/rooms.
- IRC command handling for messages, joins, parts, list/names/who/whois/whowas, modes, topic queries/refusals, ping/pong, MOTD, VERSION, TIME, LUSERS, USERHOST, ISON, AWAY, CAP compatibility, and moderation commands.
- IRC moderation mapping for kick, kill, ban, unban, and moderation event projection.
- Runtime IRC connection registry and forced-disconnect semantics.
- Performance constraints for IRC fanout over the shared chat event stream.

Out of scope:
- General chat service semantics, snapshots, message tails, room ordering, synthetic Home entries, and TUI chat UI. Those live in `late-ssh/src/app/chat/CONTEXT.md`.
- Core DB model ownership. IRC may use models from `late-core`, but model invariants belong near the model or the chat context.
- Production infra rollout policy beyond the config/env contracts documented here.

---

## 2. File Map

```text
late-ssh/src/ircd/
|-- mod.rs          # Module declarations only
|-- serve.rs        # TCP listener, optional TLS, accept loop, global socket cap, shutdown disconnect
|-- conn.rs         # Per-connection IRC registration, session state, commands, event projection
|-- history.rs      # CHATHISTORY parsing and history/target batch framing
|-- auth.rs         # PASS token auth, token lookup, user/IP server-ban checks
|-- registry.rs     # Process-local user -> IRC connection control handles
|-- proj.rs         # Pure room/channel/body/CTCP projection helpers
|-- replies.rs      # IRC numeric/server reply helpers
`-- motd.rs         # MOTD response text
```

`late-ssh/src/proxy_protocol.rs` owns the shared SSH/IRC PROXY v1 parser. IRC
must consume a trusted proxy header before rustls sees the stream.

Core model touchpoints:
- `late-core/src/models/irc_token.rs` stores one hashed IRC token per user.
- `chat_room.rs`, `chat_room_member.rs`, and `chat_message.rs` back channel/DM access and message delivery. The IRC channel predicate (which room kinds are channels, and for whom) is one SQL fragment in `chat_room.rs` shared by LIST, JOIN, and history reads; `proj::is_irc_channel_kind` is its Rust twin.
- `irc_history.rs` turns CHATHISTORY selections into bounded page reads; the history queries themselves live with their tables (`chat_message.rs` pages and anchors, `chat_room.rs` access and target discovery), each enforcing the viewer's current access.
- `room_ban.rs` and `server_ban.rs` back room/server moderation checks and ban-list projection.

App/service touchpoints:
- `late-ssh/src/main.rs` creates one `IrcRegistry`, injects it into `ChatService` and `ProfileService`, and spawns `ircd::serve::run` when `state.config.irc.enabled`.
- `late-ssh/src/config.rs` owns `IrcConfig` as profile literals (no `LATE_IRC_*` env vars).
- `late-ssh/src/app/chat/svc.rs` is the authoritative send/moderation/event service. IRC must use it instead of duplicating write paths.
- `late-ssh/src/app/profile/svc.rs` mints/revokes IRC tokens and disconnects live IRC sessions when token/account state changes.
- `late-ssh/src/moderation/session_effects.rs` disconnects IRC sessions for server kick/ban effects.

Keep `mod.rs` declaration-only; do not add a re-export layer.

---

## 3. Architecture

IRC is a separate protocol surface, not a separate chat backend.

The IRC listener runs inside the `late-ssh` process. That is intentional for the current implementation because IRC depends on in-process app services:
- `ChatService` for sends, moderation commands, and broadcast `ChatEvent` / `ModerationEvent` subscriptions.
- `ProfileService` plus `IrcRegistry` for token reset/revoke/account-delete disconnects.
- `State.active_users` and `State.username_directory` for presence and nick projection.
- Shared process shutdown/drain state.

Do not convert IRC to direct DB writes just to make it a separate cargo package. A DB-only daemon would bypass the authoritative chat/moderation service path and would need replacement infrastructure for realtime events, presence, and forced disconnects.

A good future split would be: extract shared chat/profile/moderation service interfaces out of late-ssh, add a real event bus, then run late-ircd as its own binary/pod. Without that extraction, same process is the pragmatic choice.

If IRC is split later, the split must include a cross-process event/control design such as Postgres `LISTEN/NOTIFY`, Redis/NATS, or an internal service API. Reusing `late-core` models alone is not sufficient.

---

## 4. Config And Listener

Config:
- Every profile sets `irc.enabled = true`; there is no `Default` impl.
- The dev profiles enable plaintext IRC on 6667 (6668 for dev2); the Makefile only keeps the matching compose port mapping.
- Docker Compose publishes the IRC port on `service-ssh`, the local edge, which forwards it to the ready late-ssh pod (`docker/fleet/haproxy.cfg`).
- TLS is enabled only when the profile sets both `tls_cert_path` and `tls_key_path` (prod: the mounted `irc-tls` secret, port 6697; dev: none, plaintext).
- A partial TLS cert/key pair is rejected by `Config::validate()` only when IRC itself is enabled, so disabled IRC must not break SSH/API startup.

Listener behavior:
- `serve.rs` binds `0.0.0.0:{port}`.
- If TLS config is present, each accepted socket is wrapped with rustls before registration.
- The profile's `irc.proxy_protocol` enables trusted PROXY v1 client-IP resolution before
  rustls. Only transport peers in `irc.proxy_trusted_cidrs` may supply a
  header; untrusted peers are treated as direct clients.
- A trusted peer that sends `PROXY UNKNOWN` or omits a header may still
  authenticate by account, but its transport address is not treated as a
  client address. This keeps ingress rollouts available without allowing a
  shared pod/node IP to enter active sessions or server bans.
- The accept loop enforces `max_conns_global` with a semaphore before TLS/auth/registration work. Pre-auth sockets count toward the cap.
- Draining or shutdown rejects/ends connections quickly with IRC `ERROR`; there is no graceful drain for IRC clients.
- Auth failure limiting is IP-scoped and intentionally adds delay before returning auth errors.

Production posture:
- Keep IRC disabled unless explicitly enabled.
- Prefer TLS-only in production; plaintext is for local/dev use.
- Keep connection caps conservative because each registered IRC client owns a long-lived task and event subscriptions.

---

## 5. Auth, Identity, And Tokens

IRC clients authenticate with normal IRC `PASS`, but the value is a late.sh IRC token.

Token model:
- Users start with no token, so they cannot connect over IRC until they mint one.
- A user has at most one IRC token.
- Tokens are generated as `late-irc-` plus 32 characters of a 32-symbol alphabet.
- Only the SHA-256 hash is persisted.
- Successful IRC auth updates `irc_tokens.last_used`; mint/reset clears `last_used` and updates `created`/`updated`.
- Plaintext token is shown once in Settings -> Account; it cannot be recovered later.
- Resetting/re-minting replaces the token and disconnects existing IRC sessions for that user.
- Revoking deletes the token and disconnects existing IRC sessions for that user.

Registration rules:
- Clients must send PASS, NICK, and USER before registration completes.
- The requested IRC nick is ignored except as a registration signal.
- The registered nick is locked to the late.sh username projected for IRC; `.` is displayed as `^`. IRC `NICK` changes are refused.
- Auth rejects bad tokens, deleted users, user server bans, and active IP server
  bans. IP bans are checked only when the listener has a verified direct or
  trusted-PROXY client IP.

Do not add alternate IRC-only identities. IRC should remain another view of the same late.sh account.

---

## 6. Channels, DMs, And Messages

Room/channel projection lives in `proj.rs`.

Exposed IRC channels:
- `lounge` and `language` rooms.
- `topic` rooms with public visibility as `#slug`.
- `topic` rooms with private visibility as `##slug`, but only for members.

Not exposed as normal IRC channels:
- DMs.
- Game-room chat.
- Any room without a slug.

Behavior:
- `#lounge` is force-joined on IRC session start. If join fails because of room-level restrictions, the IRC session stays up and receives the refusal.
- The JOIN burst is JOIN, then the topic (`replies::topic`: 332 with `chat_rooms.topic`, 331 when unset), then NAMES. A `TOPIC #room` query answers the same way. `TOPIC #room :text` still refuses with 482: a private room's topic answers to its owner and a public one to the mods, and that authority lives in the chat service, not in the IRC layer.
- Joining a public channel calls the normal room membership path.
- Joining a private channel requires existing membership; IRC presents private rooms as invite-only.
- Single-hash names address public rooms only; double-hash names address private rooms only. JOIN never creates a room or falls back between namespaces. Channel lookup is ASCII case-insensitive.
- PART detaches the IRC view for normal rooms but does not leave late.sh room membership.
- PART on `#lounge` is refused and the JOIN/NAMES burst is resent.
- `/LIST` returns IRC-visible channels plus member counts.
- LIST keeps same-slug public and private rooms as separate entries. Private rooms remain hidden from non-members (including a 403 on JOIN); `MODE ##room` reports `+inst`.
- `/NAMES`, `/WHO`, `/WHOIS`, `ISON`, and related compatibility commands should use shared username/presence sources and avoid per-row DB work where possible.

Message send:
- `PRIVMSG #channel ...` uses `ChatService::send_message_task`.
- `PRIVMSG nick ...` resolves the late.sh username and uses/creates the normal DM room.
- NOTICE uses the same send path as PRIVMSG but suppresses error replies. CTCP ACTION maps onto the chat `/me` action body both ways: inbound ACTIONs are stored as action messages, and stored actions go out as CTCP ACTION (`proj::IrcBody::Action`, one ACTION per split line) so clients draw `* nick waves` without the nick repeated in the text. CTCP VERSION and PING get minimal NOTICE replies, and other CTCP messages are dropped.
- IRC line length limits require splitting long late.sh messages into multiple IRC `PRIVMSG` lines.
- Self-echo suppression applies only to the exact body sent by the same IRC connection; other clients/TUI sessions should still receive normal bouncer-like echoes.

Message receive:
- Registered IRC sessions subscribe to the shared chat event broadcast.
- Events for joined rooms are projected as IRC channel `PRIVMSG`.
- DM events targeted at the user are projected as direct IRC `PRIVMSG`.
- Edited messages are projected with an `[edit]` prefix.
- IRC sessions load the user's ignored-user set at registration, update it from `ChatEvent::IgnoreListUpdated`, and suppress ignored authors in channel projections; DMs are not filtered by this IRC-side ignore check.

History:
- CAP advertises `batch` and `draft/chathistory`, alongside `message-tags`, `server-time`, `echo-message`, and `away-notify`. ISUPPORT advertises `CHATHISTORY=300` and `MSGREFTYPES=msgid,timestamp`.
- Negotiating `draft/chathistory` enables `LATEST`, `BEFORE`, `AFTER`, `AROUND`, `BETWEEN`, and `TARGETS`. Positive limits are capped at 300 stored messages/targets. Other capabilities are independent: batch framing, timestamps, and IDs/reply tags follow their respective negotiated caps.
- Registration sends `RPL_LOGGEDIN` (900) after ISUPPORT, identifying the token-authenticated late.sh account; its `time` tag follows `server-time`. Halloy uses this login notification to begin `TARGETS` discovery for missed DMs.
- Channel requests require this IRC connection's JOIN; the model rechecks room kind, private membership, and active bans for pages, anchors, and target discovery. DMs require the existing participant pair and viewer membership. Reads create no rooms/memberships and update no read markers.
- `TARGETS` returns joined channels and existing DMs whose latest visible message is strictly inside the requested timestamp interval, selected in the requested direction. Message pages always read oldest first, ordered by `(created, id)`; UUID anchors are scoped to the visible conversation. Timestamp selectors exclude their entire server-time millisecond. `AROUND` includes the anchor, aims for half older rows, and fills from either side.
- `batch` responses use `chathistory <canonical channel or peer nick>` or `draft/chathistory-targets`; successful empty reads still produce an empty batch. Results are loaded before starting a batch. `draft/chathistory-end` is emitted for tag-aware clients only when lookahead proves the requested range exhausted. Parse/access/read failures use `FAIL CHATHISTORY`; history requests share the expensive-command rate limiter. Every request counts once in `late_ssh_irc_history_requests_total` (`request`: explicit or join_replay; `outcome`: served, rate_limited, invalid_request, invalid_target, invalid_reference, failed), recorded in `conn.rs` where the request is answered.
- A fresh channel JOIN (including initial #lounge) replays 25 messages after topic/NAMES only for clients with `batch` + `server-time` and without `draft/chathistory`. Duplicate JOIN and lounge PART-refusal bursts do not replay. Each joined channel retains at most 25 replayed IDs to suppress queued creation events already sent in its join batch; edits remain live.
- Replay uses original creation times and UUIDs, current usernames and stored bodies, including system activity. Channel ignores are refreshed before querying and applied before limiting; DMs are unfiltered. Deleted messages are absent; historical reaction/state events are not reconstructed. Long messages use the same UTF-8 splitting as live delivery, with msgid/reply tags only on their first line.

---

## 7. Moderation

IRC moderation commands are adapters over existing late.sh moderation, not independent IRC state.

Mappings:
- IRC `KICK #room nick :reason` maps to the normal room kick command path.
- IRC `KILL nick :reason` maps to server kick and requires admin privilege.
- IRC mode `+b nick!*@*` maps to room ban.
- IRC mode `-b nick!*@*` maps to room unban.
- Ban-list queries read active room bans and render IRC ban-list numerics.

Invariants:
- Re-check permissions before executing moderation commands. Do not trust permissions cached when the IRC session registered.
- Use the `ChatService` moderation adapters so audit logs, notifications, session effects, voice revocation, and DB state stay shared with TUI moderation. Server KILL uses `run_mod_command`.
- Channel KICK and MODE ±b use `ChatService::run_room_mod_command` with the joined room ID. Never resolve these actions by slug: a public room and a private room may share one.
- Server kick/ban and account deletion must disconnect live IRC sessions through `IrcRegistry`.
- Room moderation events should be projected to IRC clients in affected joined channels.
- Moderator grant/revoke events are projected as IRC channel `+o`/`-o` across joined channels, and the target session updates its cached staff flags.

---

## 8. Registry And Presence

`IrcRegistry` is process-local runtime state:
- Tracks registered IRC connections by `user_id`.
- Enforces `max_conns_per_user`.
- Sends `IrcControl::Disconnect` to live sessions for token revoke/reset, account deletion, server kick/ban, and shutdown.
- Reports IRC online users for presence projection.

Presence projection:
- IRC presence combines SSH/TUI active users and registered IRC users.
- Each IRC session keeps a previous online set and periodically diffs it.
- Departures render as IRC `QUIT`.
- Arrivals render as `JOIN` only for channels shared with the current IRC session.
- Avoid per-arrival/per-room DB loops. Batch membership lookups for arrivals against joined rooms.

Away (`app/common/away.rs`, shared with the TUI):
- Each IRC connection is an `ActiveSession` on the roster with its own `away` flag. It is away on `AWAY :msg` (until a bare `AWAY`), or after `AWAY_AFTER` (30 min) without a PRIVMSG or NOTICE from it; PINGs and client polls do not count. A user reads as away only when every session, TUI or IRC, is.
- `Session::note_spoke` (PRIVMSG, NOTICE, bare `AWAY`) also reports five minutes of Late Time (`app/leaderboard/CONTEXT.md`); staying connected reports none.
- `Session::sync_away` writes the flag to the roster on a change: at once on `AWAY` and on every PRIVMSG/NOTICE, and on the presence poll for the idle threshold.
- `WHO` flags an away user `G` instead of `H`; `WHOIS` and a PRIVMSG to an away user's DM answer `RPL_AWAY` (301). The away message is the glyph `💤`: late.sh away carries no text.
- The `away-notify` capability sends `AWAY` (with the glyph) and bare `AWAY` for users sharing a joined channel whose flag moved since the last poll, one batched membership lookup per poll, and right after the JOIN of an arrival who is already away. Latency is the presence poll (30s).

`IrcRegistry` is not durable and does not need to be. On process restart, IRC clients reconnect and re-register with their token.

---

## 9. Performance Notes

The hot path is fanout: every connected IRC client receives the shared chat/moderation broadcasts and decides whether to project the event.

Expected cost:
- Message event handling is `O(number of IRC connections)`.
- Each connection should do cheap in-memory filtering first.
- DB work inside fanout must be avoided or batched because one chat message can wake every IRC session.

Current performance guardrails:
- Global socket cap before TLS/auth/registration.
- Per-user registered connection cap.
- IP auth-failure limiter. It uses the verified client IP when available and
  falls back to the transport IP only for rate limiting; that fallback is never
  persisted or used for ban matching.
- Post-registration expensive commands are rate-limited per IRC connection over a 10-second window; NOTICE is rate-limited but does not generate rate-limit error replies.
- `/LIST` uses one query for IRC-visible rooms plus member counts.
- Presence arrivals batch `chat_room_members` lookups for all new online users against the session's joined rooms.
- Targeted non-DM private-room events are negative-cached per session to avoid repeated room-kind lookups.
- Pure projection helpers live in `proj.rs` and should stay allocation/DB-light.

When adding features, ask whether the work happens once per user action or once per IRC connection. Per-connection work needs much stricter DB and allocation discipline.

---

## 10. Testing And Verification

Follow the root test policy.

Unit tests:
- Pure helpers in `proj.rs`, `registry.rs`, and reply formatting can use inline `#[cfg(test)]` tests.
- Unit tests must not touch DB, services, sockets, or async process orchestration.

Integration tests:
- Registration/auth, DB-backed channel membership, message delivery through `ChatService`, moderation mapping, and listener behavior belong in the adjacent `serve_test.rs` (real IRC client over TCP, via `crate::test_helpers`).
- PROXY regressions cover a banned shared transport IP with a different
  projected client IP, `PROXY UNKNOWN`, and the no-header rollout transition.
- Use shared DB helpers for any DB-backed test.
- History regressions live beside `history.rs` and the core `irc_history.rs`, with capability/replay/DM/private-access TCP coverage in `serve_test.rs`.
- Manual Halloy fixtures: `make seed-irc-history USERNAME=<local TUI username>` seeds numbered public/private channel and DM history, including more than one 300-message page. Reconnect and join `#history-lab` / `##history-lab`; fixture peers are `history_ada` / `history^lin`. Inserts are historical only and do not broadcast live events.

Agents run targeted tests with `make test ARGS="-p late-ssh --lib -E 'test(ircd)'"`; `make check` stays with the human owner.

---

## 11. Gotchas

- IRC clients vary heavily in CAP negotiation behavior. Unknown/unsupported CAP requests should fail cleanly without blocking registration forever.
- Many clients support self-signed TLS bypass, but production should still prefer valid cert chains where possible.
- Do not expose game-room chat as IRC channels unless product semantics are revisited; game rooms have separate active-room/runtime behavior.
- Do not make IRC nick changes mutate late.sh usernames.
- Do not let token reset/revoke close the Settings dialog while the one-time plaintext token is still pending display.
- Do not add hidden IRC-only moderation state. Everything should map to existing room/server moderation rows and commands.
- Keep shutdown behavior fast-disconnect; IRC clients are expected to reconnect.
- Never pass a trusted proxy's transport address into IRC auth or active-session
  state when the client address is unavailable.

---

## 12. Not built

IRCv3 left on the table, best fit first:

- Deletes as `message-redaction`: deletes are not projected today. Needs permission-aware redaction and a rule for clients that never saw the original.
- `account-tag` and `extended-join`: the nick is already the username, so these only make identity explicit for bots and bridges.
- `MONITOR` / `extended-monitor`: online/offline watch for DM-heavy clients; JOIN/QUIT already covers shared channels.
- `+typing`: needs a transient typing event the TUI does not have. Opt-in, never persisted.
- Vendor tags (`late.sh/...`) for late.sh-only flair (badges, bonsai, flags) and polls. Polls stay plain text until then; `batch` groups lines, it does not carry poll semantics.
- Edits stay `[edit]` until one edit mechanism settles across clients. Pins stay off IRC: they are global, not room state.
- `read-marker` (syncing `last_read_at`) and `SASL PLAIN` (the token through `AUTHENTICATE`) are possible but low value next to PASS.
