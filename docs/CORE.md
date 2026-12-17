# The core interface

**Status: signed off** by the user at the second steer of 2026-12-17, its six questions as proposed (their resolutions at the end). Item 172's stage 1 (`LeanAndMean/scramjet#29`; [design](DESIGN.md#a-desktop-interface-on-one-core-interface-steer-of-2026-12-17)). Written against scramjet-rs 2.515.0 (2026-12-17). Sources: `drive.rs`'s `Front`, ACP's `Front` (`acp/session.rs`), the full screen's session-to-screen channel (`screen.rs`, `screen/link.rs`, `record.rs`), Flightdeck's "Needs Scramjet" list (`~/repos/flightdeck/docs/TASKS.md`, read 2026-12-17), and Codex's app-server (`codex-rs/app-server-client/src/lib.rs` and `app-server-protocol/src/protocol/common.rs` on `main`, fetched 2026-12-17). The questions for the user are at the end.

The core is Scramjet without a screen: sessions, turns, next steps, the built-ins' effects, settings, sign-in. The core interface is the one way a front end reaches it: **commands** in (each answered), **events** out, and **requests** out (each answered by the front end, its answer counting as the user's). The full screen, line mode, the desktop and ACP are its clients. RPC mode's decisions ([RPC.md](RPC.md#the-user-decisions-it-rests-on)) stand: approvals and questions asked of the front end, the autopilot countdown in the core, built-ins typed as prompt text refused over a protocol, no credentials out.

## 1. Where things are today

| Part | Where it is | What it becomes |
|---|---|---|
| A turn and what happens between turns: pauses, next steps, chains, autopilot, fresh sessions, `/resume`, `/fork`, `/tree` moves | `drive.rs`: `Session` and `run_turn`, `next_step`, `offer`, `take_step`, `resume`, `fork`, `navigated`, driven through `Front` (`drive.rs:606`), which `Interactive` (`interactive.rs:768`) and ACP's `Acp` (`acp/session.rs:854`) implement | The core, unchanged in substance; `Front` becomes internal to it, with one implementation that turns its calls into the interface's events and requests |
| What a turn shows | `AgentUi` (`src/agent/ui.rs:62`), implemented by the full screen's `Link` (`screen/link.rs:544`), which sends it to the screen thread as `record::Event`s (`record.rs:15`); by line mode's `Terminal`; by ACP's `Updates` | One `AgentUi` in the core, which emits the interface's turn events (section 4). `record::Event` is already nearly that list |
| What the session tells the screen between turns | `ToScreen` (`screen.rs:114`): `Clear`, `Turn`, `Ended`, `Ready`, `SetText`, `Prepend`, `Reloaded`, `Moved`, `Models`, `Footer`, `Switched`, … | Session events (section 4). The theme file watch stays in the screen |
| What the user gives during a turn | The screen's `Queue` (`screen.rs:261`): steering and follow-ups, Shift+Tab's level, Ctrl+P's steps, `!` commands, built-ins typed meanwhile; ACP's `Turn.messages`, a second queue | The core owns one queue per session (Codex's `thread/queue/*` likewise); front ends send it commands |
| Built-ins | `slash.rs:155`: each runs on the session thread and opens its picker there (`Handle::pick`, `pick_or_act`, `ask`, …) | An action (a command) and, where it has one, a picker drawn by each front end from a query's data (section 3). RPC mode's stage 1 left this split |
| Dialogs the agent asks | `AgentUi::approve`, `choose`, `confirm`, `reply`, `permit`, `approve_publication`; `Front::offer` | Requests (section 5) |

So the full screen is already split along the line this interface draws: a session thread that owns the agent, and a screen thread that draws from messages and sends back input. What it lacks is a boundary with a name and a type, with nothing of the terminal in it: today the session thread opens pickers, words its messages in the screen's styles and hands the screen terminal settings.

## 2. Shape

- **Typed messages.** Three Rust enums, `Command`, `Event` and `Request`, each with `serde` derives, plus the answer types. In process they travel as values over `std::sync::mpsc` channels; over stdio as JSON. No async runtime in the interface: the core already runs on threads, and a request waits on its answer channel while polling the session's cancel flag, as ACP's `offer` does today.
- **Sessions by id.** Every command, event and request names its session. A core process holds any number of sessions, each with its own thread, as `scramjet acp` does; the full screen uses one at a time. Settings, logins, child slots and providers' cooldowns are shared between them, as now.
- **Commands are answered.** Each command gets a result or an error with the words the full screen says today ("a turn is running", "no message numbered 4"). A command that changes the session during a turn waits for the turn's next pause (as `Builtin::interrupts` and ACP's config options do), or is refused where the full screen refuses it.
- **Queries are commands that change nothing.** Their results are data, not words: `/status` returns its fields, and each front end words them (the full screen as today). Where the full screen's wording is itself the product (an error, a notice), the core sends the words.
- **Times as times.** Events carry wall-clock times in milliseconds and durations, not `Instant`s, so that they cross a process.
- **Nothing secret out**, as [RPC.md](RPC.md#10-nothing-secret-in-the-output) section 10: credentials only come in (an API key typed in a front end, a pasted sign-in code).

## 3. Commands

Grouped by what they touch. A name in parentheses is the built-in or key it serves today.

**Connection:** `hello {client, version, interface}` → `{version, interface, display, authMethods}`: the core's version, the interface version it speaks (section 6), the display settings front ends follow (`look`, `bottom`, `banner`, `hideThinkingBlock`, `copyMarkdown`, `markdown.toolDisplay`, the layout and selection settings `Reloaded` carries today), and the sign-ins `/login` offers.

**Sessions:**
- `open {project, how: new | resume(id) | continue | import(path), name?}` → `{session, opening}`, `opening` being what the banner shows (`banner::Opening`: model, project, session file, context files, sets, packages, skills, Claude Code's commands, counts) and the problems start says (`Session::problems_told`, Claude Code's "files here but not read" note among them), followed by the resumed branch as replayed turn events. Launch options (`--model`, `--sandbox`, `--ask`, `--tools`, …) are the process's, as for `scramjet acp`; ACP's session profile stays ACP's.
- `close {session}`.
- `sessions {project? | all, cursor?}` → `/resume`'s rows: title, named, updated, item count, outcome, summary, chain parent, forked from, holder (a live terminal's pid and state), and each session's prompts' text for the list's filter.
- `delete_session {id}` (Ctrl+D in `/resume`), `rename {name}` (`/rename`), `new_session {name?}` (`/clear`), `branch {name?}` (`/branch`), `export {path?}` (`/export`), `import {path}` (`/import`).
- `fork_points` → the prompts `/fork` lists; `fork {index}` → the prompt to edit, then the reopened list as a request (section 5) when there was one.
- `tree {filter?}` → `/tree`'s entries (with labels and their times, and `treeFilterMode` as the default filter); `navigate {entry, summarize?}`; `set_label {entry, label?}`.
- `chain` → the chain's earlier sessions (`record::Earlier`: heading, summary), and `earlier {session}` → one's conversation as turn events, for the full screen's blocks that open apart.

**A turn:**
- `prompt {text, images, queue?}`: between turns it starts a turn; during one it goes into the queue (`steering` or `followUp`, `steeringMode` deciding the default), and `queued` (section 4) says so. Images go as data, not paths, so that a window on Windows can send one to a core in WSL. A prompt starting with a command set's `/name` runs it; a built-in's name is the front end's to parse (section 3, Built-ins).
- `cancel` (Escape): as today, the request and tools stop, a pending request is answered as cancelled, and a prompt cancelled before any reply comes back as a `draft` (section 4), out of the conversation.
- `unqueue` → the queued prompts, taken out of the queue (Alt+Up's restoring, which Flightdeck lacks).
- `bash {command, include}` (`!`, `!!`), `abort_bash`.
- `hold` → the turn pauses at its next pause point (`AgentUi::pause` today), `paused` follows; `go_on` resumes it. This is how a built-in typed during a turn runs its picker while the turn waits, as the full screen does now. `hold` also stops a next-step list's countdown (ACP's `hold`).

**The session's settings:**
- `models` → `/model`'s list, grouped by provider, with each model's measured output rate; `set_model {model}`; `cycle_model {steps}` (Ctrl+P, Shift+Ctrl+P, within the scope).
- `levels` → the current model's levels; `set_effort {level}`; `cycle_effort` (Shift+Tab).
- `scope` → `/scoped-models`' patterns and models; `set_scope {patterns}`.
- `set_autopilot {on}` (`/autopilot`).
- `sandbox` → `/sandbox`'s screen as data (ACP's `sandbox` result: mode, network, reach, lists, grants, what subagents take and from where); `change_sandbox {change}`: `drive::SandboxChange` as it is (`/add-dir` is its `Add`).
- `mcp` → servers and their states (commands without arguments that may hold a key); `change_mcp {reconnect | enable | disable, server?}`.
- `compact {focus?}`, `reload`.
- `goal {condition | clear}`, `loop {interval, prompt | stop}`: `/goal` and `/loop` move into the core from `Interactive`, so every client has them (Flightdeck lacks both).
- `settings` → `/settings`' rows as data: each key, its kind (switch, choice, number, text, list), value, choices, scope (user or project) and help text; `set {key, value, scope}`. The core applies a change at once (as `/settings` does through `Session::reload`) and says what followed (`display_changed`, `commands_changed`, …). The rows are already data apart from the menu that draws them (`settings/rows.rs`: `Row`, its headings, labels, descriptions, values and steps); the interface carries them. Rows that only the terminal has (its keys, the theme editor) are the full screen's.

**Queries** (answered at once, also during a turn, unless said): `status` (`/status`'s fields: session, messages and tokens over the conversation), `context` (`/context`'s sizes), `usage {details}` (`/usage`'s summary, with its costliest sessions and older rows), `hooks` (`/hooks`), `system_prompt` (at the turn's next pause), `changelog` (the core's, which over stdio may be another version than the window's), `files {query, quoted}` (`@` completion), `live_sessions`, and `watch {session}` / `unwatch` (a session a terminal holds, read-only, as ACP's).

**Sign-in:** `auth` → `/login`'s rows, signed in or not, and the API-key providers with where each key comes from; `sign_in {method}`, whose pages come as requests (section 5) and which answers when the sign-in ends; `sign_out {method? | key(provider)}` (`/logout`, a saved key's too); `set_api_key {provider, key}`.

**Built-ins.** A front end parses what is typed. `/model gpt-6` becomes `set_model`; `/model` alone opens the front end's picker over `models`; `/resume 3` resolves the third row of `sessions` in the front end. `slash.rs`'s `Builtin::parse` and `completion.rs`'s names stay the full screen's, and line mode's. The built-ins with nothing to do with the core stay the front end's: `/copy` (the clipboard), `/hotkeys`, `/keybindings`, `/theme` and the theme editor, `/exit`, and drawing a report view.

## 4. Events

**A turn's events**, one per `AgentUi` call, as `record::Event` keeps them now: `waiting {purpose}`, `progress {text | reasoning delta}`, `retrying {error, attempt, retries, delay}`, `cooling {delay}`, `assistant {text}`, `tool_call {id, name, summary, compact, input}`, `tool_running {since}`, `tool_output {text}`, `subagents {children}`, `tool_result {id, name, output, detail, failed, at}`, `parallel {count}` and `of_call {index}` (calls of one reply that run together, `running_calls` and `of_call` today), `images {urls}`, `command_started`, `command_result`, `stopped {error?}`, `compacted`, `compaction_failed`, `user_prompt`, `command_prompt {typed, sent}`, `compaction_summary`, `branch_summary`, `question {text}`, `notice {text}`, `next_step {record}`, `usage {tokens, context, rate}`, `worked {duration}`, and `entry {line, times}` (an entry's line in the session file, which `/tree`, `/fork` and ACP's `entryId` name). `ToolDetail`, `CompactRead`, `Children`, `Compaction` and `UserCommand` keep their fields; their types move beside the interface's, with `serde` derives.

**The session's events:**
- `turn_started {effort_cycle}`, `turn_ended {finished}`, `idle` (the core waits for the user: today's `Ready`; the core then runs the `Notification` hooks, which the screen runs today), `paused` (after `hold`).
- `state {model, provider, effort, context, window, tokens, rate, sandbox, autopilot, auto_compact, compacting, looping, name}`: the footer's `footer::Shown` as data, sent whenever a part changes. A reopened session's window before its context is known is a `window` with `context` null (Flightdeck lacks it), and `compacting` says compaction runs by itself now (the footer's `auto`).
- `queued {prompt, queue}` and `taken {prompts}`: the queue as the agent takes from it.
- `draft {text, how: replace | prepend}`: a text step chosen to edit, a prompt `/fork` or `/tree` went back to, a prompt taken back (`SetText`, `Prepend`).
- `said {text, kind: info | note | warning | error | success, page?}`: the session's own messages (`Front::say`, `note`, `Link::say_styled`, `say_page`), with a kind in place of the full screen's `Style`.
- `session_changed {session, change: new | kept | loaded | moved, message}` (`Front::session_changed`), then the new session's `opening` and its replayed branch.
- `models_changed {notes}` (logins' lists read again: `Relisted`), `commands_changed` (the command sets' commands and skills, as `/` completes them and ACP's `available_commands_update` lists them), `display_changed {display}`, `project_moved {project}` (`Moved`: where `@` completes and `!` runs, whose branch the footer shows), `context_files {paths}`.

What the full screen keeps to itself: the theme in use and its file's watch, key maps, the clipboard, markdown rendering, the layout of what it draws.

## 5. Requests

Each waits for its answer, with no timeout, until answered, the turn is cancelled, the session closed or the client gone; an answer that does not fit is a denial and is said in a notice. One open at a time per session; parallel calls' approvals are asked in order.

| Request | From | Answer |
|---|---|---|
| `approve {call, kind, title, options}` | `AgentUi::approve` and `permit`: `--ask`, a `request_permissions` grant, project agents' consent; `kind` names which, `options` carry the full screen's rows and their notes | The option chosen, or none (denied) |
| `publish {preview}` | `approve_publication`: repository, title, body | Approved or not |
| `ask {question, form: select(options, recommended) | confirm}` | `reply`, `choose`, `confirm`: the agent's questions and a status report's abandon question; a freetext question ends the turn and is a `question` event | An option, a typed answer, or cancelled |
| `next_steps {kind: next_step | suggestion, steps, recommended, deadline?, model, effort}` | `Front::offer`, `reopen` | `Picked`: the step, its model, effort, fresh session and whether to edit it first, or dismissed. The core runs the countdown and withdraws the request at its deadline, as ACP does |
| `open_page {url, message, code?}` | A sign-in's page: ChatGPT's, a device code, a package's login program | Done (the front end waits until the core withdraws it when the sign-in ends) or cancelled |
| `ask_text {title, initial, optional, secret}` | A sign-in's paste fallback, a key typed | The text, or cancelled |

A front end that cannot choose (line mode piped, a client that offered none) says so in `hello`; the core then asks a select or confirm question as freetext and prints next steps as today (`Front::chooses`, `AgentUi::offers_choices`).

## 6. Transports

- **In process:** the full screen, line mode and ACP. The core's session thread and the front end's thread exchange the enums over channels; nothing is serialized. This is today's arrangement (`Link`, `ToScreen`, `Queue`) with a type in the middle.
- **Stdio:** `scramjet core` (hidden from `--help` until the desktop ships) speaks the interface on stdin and stdout, one JSON-RPC 2.0 message per line, with ACP's framing code (`acp.rs`: U+2028 escaped, `\r` stripped, batches refused): commands are requests from the client, events are notifications, requests are requests from the core. Diagnostics go to stderr. At EOF every turn is cancelled and the session files are written, as for `scramjet acp`.
- **The desktop always uses stdio**, to a `scramjet` it starts: on Linux and macOS `scramjet core` beside it, on Windows `scramjet.exe core` for a Windows project or `wsl.exe -d DISTRO --cd PROJECT -- scramjet core` for a WSL one. So the desktop never links the core, a WSL project keeps its Linux tools, paths and settings, and one code path serves every platform. Paths cross as the core's own; the desktop turns a WSL path into `\\wsl.localhost\DISTRO\…` only where it opens a file on Windows. Sign-in pages open in the desktop's browser, which on Windows is the user's.
- **Versions.** `hello` carries the interface version, an integer. The core speaks its own; a client with another one is refused with both programs' versions and which to update (`scramjet update self` in WSL, the desktop's own update on Windows). A desktop and a core of one release always match; additions within a version are allowed only where an older client can ignore them, which no event or request is (a front end handles every one, section 8).
- **Bounds.** Progress comes as deltas, as today; over stdio the core coalesces those a front end has not read yet, so a slow window holds no growing backlog. Final events and requests are never dropped. ACP keeps its 8 MB catch-up hold.

## 7. ACP on it

ACP's `Connection` stays as it is on the outside: the same methods, updates, requests, extensions and errors ([RPC.md](RPC.md)), checked by its tests and ACP's TCK (CONFORMANT since 2.230.0) with no change. Inside, its `Acp` front and `Updates` become a client of the interface: each ACP method sends commands, each event becomes the `session/update` or extension notification RPC.md's tables give it, each request becomes `session/request_permission`, `elicitation/create` or `next_step`. What ACP has that the interface lacks moves into the core with it, where it is not ACP's own: the session profile, the catch-up sequence numbers and hold, terminals shown as Zed and JetBrains want them. What the interface has that ACP lacks (Flightdeck's list, section 9) becomes ACP extensions only when a client asks, as now.

## 8. How the full screen moves onto it

Stage 2 of the design: in pieces, each committed working with no change of behavior, each checked by the full test suite, the PTY journeys (`tests/agent_editor_pty.py`) and the scripted screens (`scripts/screens/*.json`, 90 of them, compared before and after).

1. **The types.** `Command`, `Event`, `Request` in `src/agent_cli/core/`, `record::Event` becoming the turn events (`Instant`s to times, `Style` to kinds). The full screen's `ToScreen::Event` carries them; nothing else changes.
2. **One `AgentUi`.** The core's emits events; the full screen's `Link`, line mode's `Terminal` and ACP's `Updates` read them instead of implementing `AgentUi`. Line mode prints them through `record::replay`, as the full screen redraws.
3. **Requests.** `Link::approve`, `choose`, `reply`, `pick_timed` and `Interactive::offer` become requests the screen thread answers; its dialogs stay as they are.
4. **The queue.** The core's queue replaces the screen's `Queue` and ACP's `Turn.messages`; the screen sends `prompt`, `cycle_effort`, `cycle_model`, `bash`, `hold`.
5. **The built-ins, one or a few per commit**, those with no picker first (`/rename`, `/clear`, `/compact`, `/export`, `/import`, `/branch`, `/autopilot`, `/reload`, `/status`, `/context`, `/hooks`, `/system-prompt`, `/release-notes`), then those with one (`/model`, `/effort`, `/scoped-models`, `/fork`, `/tree`, `/resume`, `/mcp`, `/sandbox`, `/usage`, `/login`, `/logout`, `/settings`), then `/goal` and `/loop`: each picker moves to the screen thread, over its query's data, and calls its action.
6. **The session loop.** What is left of `Interactive` (prompts read, turns run, the banner, `--resume`'s start) moves into the core, and the full screen is the screen thread, its pickers and its built-ins' parsing.

At the end, no module of the full screen or line mode names `scramjet::agent` or `drive` but through the interface: a check in `scripts/` fails the build if one does (Codex did it with a crate, `codex-rs/tui` no longer depending on `codex-core`; a crate of its own for the full screen can follow if the check proves leaky). The desktop then needs no more of the core than the full screen does. Stage 3 is ACP's move (section 7), possibly started during stage 2's step 2 where it shares the work.

Size, for the steer: the session side is about 8,000 lines (`interactive.rs`, `slash.rs`, `sessions.rs`, `login.rs`, `settings_menu.rs`, `sandbox_menu.rs`, `tree.rs`, `scope.rs`), the screen side's link about 700; ACP's front and updates about 2,200.

## 9. What the interface must carry: the acceptance list

Everything the full screen does today, as sections 3–5 list it. Flightdeck's "Needs Scramjet" items are where its rebuild found ACP short of the full screen, so they are the checks that the interface is complete, each with where it is above: queued prompts taken back (`unqueue`); a label's time and `treeFilterMode` (`tree`); a reopened session's window before its context is known, and the footer's `auto` (`state`); `/status`'s counts and tokens over the conversation, `/context`'s sizes (`status`, `context`); the session list's prompts' text (`sessions`); a model's output rate in `/model` (`models`); MCP servers' arguments without secrets (`mcp`); `/usage`'s costliest sessions and older rows (`usage`); `/logout` of a saved key (`sign_out`); where subagents' lists come from (`sandbox`); the start's "Claude Code's files are here but not read" (`opening`); `/goal` and `/loop` (moved into the core). Driving a session a terminal holds stays out (section 11).

## 10. Parity between the full screen and the desktop

Both front ends drive the same core, so the core's behavior cannot drift between them; what can drift is a front end that does not show, ask or reach something. Four checks, each failing on its own when a feature lands in one front end only:

1. **Every event and request handled.** Each front end matches `Event` and `Request` with no wildcard arm (`clippy::wildcard_enum_match_arm` denied in those modules), so a new one breaks the build of every front end until each handles it.
2. **Every action reachable.** An `Action` list in the core names every command a user can give. Each front end has an exhaustive `fn reach(Action) -> Reach`: a built-in's name, a key, a menu entry, or `Elsewhere(why)` for one it leaves to the other (the clipboard's `/copy` is the terminal's own). A test runs each front end's map, and `--help-all` and the desktop's command palette list from it. A new action fails the build until both front ends say how it is reached.
3. **Journeys on the interface.** A journey is a scripted provider (`serve` in `src/agent/tests.rs`), commands, and answers to the requests it expects; a test client runs it on the core and keeps the trace of events and requests. The full screen's PTY journeys and the desktop's own tests (stage 4 decides how, `gpui`'s test context or the interface's recording) each record the commands their keys sent: the same journey must send the same commands and get the same trace in both, and leave the same session file but for times and ids.
4. **The session file between them.** #29's first test runs as a journey in both directions: a session started in one front end, a question answered, a tool's output looked at, resumed in the other, which shows the same conversation.

Looks are not compared: the issue asks for the same behavior, not the same pixels.

## 11. Not in this proposal

- Detaching from a running session and attaching again (Claude Code's `--bg` and `claude attach`): a later decision of the user's ([design](DESIGN.md#a-desktop-interface-on-one-core-interface-steer-of-2026-12-17)). The interface keeps it open: sessions are named by id, the core can hold several, and the stdio transport could serve a socket.
- A listening port, HTTP or WebSocket ([RPC.md](RPC.md#12-not-in-this-proposal)).
- `-p` (print mode): it stays as it is.
- IDE features (#29's longer term), and the desktop's own design: stage 4, from #29's first test.
- A shared, terminal-free crate of what both front ends compute from the interface's data (`/resume`'s rows, `/tree`'s lines, the settings' rows' wording): made at stage 4 by moving code that both then need, not before.

## Questions for the sign-off

Resolved at the second steer of 2026-12-17: yes to all six. On 4, what must match is the interface version, which changes only when the interface does, not the release; a desktop refused by an older core offers to run `scramjet update self` there (in WSL). On 5, the same-trace journeys (section 10's third check) are the target, how the desktop's side records its commands decided at stage 4. On 6, the full screen moves first; ACP after it, but where stage 2's step 2 shares the work.

1. **The interface as this document lists it**, Scramjet's own typed commands, events and requests, with ACP an adapter on it.
2. **The desktop always over stdio** (section 6), never linking the core, also on Linux, against linking the core in process where it can: one code path and a desktop that never has the core's dependencies, for a process boundary nobody sees.
3. **The settings as rows the core describes** (section 3), drawn by each front end, against the full screen's menu staying its own and the desktop building one.
4. **Versions that must match** (section 6), against a looser compatibility between a Windows desktop and an older WSL `scramjet`.
5. **The parity checks** (section 10), the action map's `Elsewhere` exceptions among them, and the boundary check at stage 2's end (section 8).
6. **The order** (section 8), and whether ACP's move waits for the full screen's or starts beside it.
