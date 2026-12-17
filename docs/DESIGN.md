# Design direction

Established 2026-10-08 from the founding discussion. This file owns product direction and essential invariants; source and executable evidence own implemented behavior. Proposed mechanisms below remain revisable as demonstrations produce evidence.

## Agreed scope

- Build an independent Rust product under Apache-2.0, not a Rust port of the Pi package structure.
- Make Ubuntu Linux, macOS, and WSL Ubuntu first-class. Native Windows is in daily use (a colleague and soon others; user, 2026-11-09), so its fixes come first; macOS follows, then the scale work. The Raspberry Pi 5 (64-bit Linux on aarch64) is supported too (user decision, 2026-11-09).
- Improve current usage first: independent project tabs, a main agent, and efficient parallel subagents.
- Preserve valuable Scramjet outcomes: coding tools, reusable commands/agents/skills, project instructions, command composition and continuation, graduated autonomy, informed approval, model selection, and useful session continuity.
- Keep the retained alternate-screen experience: browse unfinished output, edit while browsing, expand tool/agent details, and copy selected text without disrupting live work.
- Investigate approximately 8,000 simultaneous LLM requests from one node. Queued tasks, open requests, engine-scheduled requests, and completed-request throughput are separate measurements.
- Actively manage provider concurrency and rate limits. On-prem vLLM behind a reverse proxy is a first-class deployment scenario, not the only provider type.
- Extensions are packages of data and separate executables ([packages](#packages-providers-and-mcp-2026-11-04)). No Python, TypeScript, Pi extension API, or Pi ecosystem compatibility is required.
- PromptSwarm is a reference for scale ambition, not a workflow model to port or a runtime dependency.

## Current direction (2026-11-03)

Make scramjet-rs a rock-solid daily driver with Scramjet's features, its retained full-screen UI included, on a small, well-organized codebase. Build beyond Scramjet (admission and bounds for many children, children that write, capacity) only after that (user decision, 2026-11-03); the scale part is now cheap, isolated ACP sessions ([design](#scale-through-acp-sessions-and-an-external-runner-steer-of-2026-11-23), steer of 2026-11-23; its dispatch backend deferred at the steer of 2026-11-24). Platforms come before that scale work: native Windows, in daily use since 2026-11-09, then macOS in Terminal.app and in xterm (Homebrew's, under XQuartz). That scale work stays lower priority, but every design keeps it in mind, so that nothing built now corners it (user, 2026-11-06). The first order (demos removed, test-only models' code reviewed, then Scramjet's features, usability first) is done; [the task list](TASKS.md) holds today's.

Approvals (user decision, 2026-10-30, replacing the same day's read-only command list): tool calls run without approval questions by default, as in Scramjet. `--ask` opts in to questions (every shell command, writes and edits outside the project, `a` to allow all until exit) for when the user wants to watch. Approval questions and command allowlists are not containment: the shell can do anything, and a question shows a command, not what it does. Recoverability comes from Git and clones or worktrees; real confinement needs an OS sandbox (Landlock or bubblewrap on Linux, Seatbelt on macOS), planned with parallel subagents and unattended runs, and offered for the main agent too ([sandbox](#a-sandbox-for-the-main-agent-2026-11-06)).

Approval checks serve the user's choices (user decision, 2026-11-09). Publication approval and command autonomy let the user choose what runs without asking; they are not a defence against a malicious repository, command set or agent, which could go around them. The harness is not made harder to use for safety it cannot guarantee: a project's command set may auto-approve its own publications, as in Scramjet. Where an OS sandbox gives a real guarantee, that guarantee holds and comes first.

Scramjet (`~/repos/scramjet`) and the company's local proxy are the working reference for protocol and tool behavior. A limit or check needs a concrete basis: a documented contract, a user decision, a real safety risk, or an observed failure. "No document guarantees X" is not a reason to reject X. When a self-imposed rule blocks the real system, compare with Scramjet and loosen or remove it. Where Scramjet's behavior comes from its history rather than its design (command files registered as Pi prompt templates, `/scramjet settings` apart from `/settings`), do better (user decision, 2026-11-03).

Familiar names (user decision, 2026-11-04). The UI should be no less familiar than Claude Code's or Codex's. Where they and Pi/Scramjet name or bind the same action differently, the name their users know is the one listed and documented, and the other names a user would type stay accepted without being listed, so that typing one never sends it to the model as a prompt. `/clear` is listed, with `/new` and `/reset` accepted (both Claude Code and Codex understand `/new`). By the user's choice, `/settings` stays listed over Claude Code's `/config`, which is accepted.

On the local proxy's route, the proxy keeps authentication: scramjet-rs talks to it as to OpenAI and Anthropic endpoints, as Scramjet does through its `models.json`, and never changes the proxy's state. scramjet-rs's own logins ([providers](#packages-providers-and-mcp-2026-11-04)) store only their own credentials, in its own file; it never reads other tools' credential stores. Missing usage is recorded as unknown, not zero, and local cancellation is not proof that remote generation or billing stopped.

### Agreed product shape (2026-11-03)

Built; moved out on 2026-11-28 for room, now in [DECISIONS.md](DECISIONS.md#agreed-product-shape-2026-11-03): `scramjet` itself is the agent, the retained full screen its interface, harness commands acting at once during a turn; command sets their own concept, installed by reference, a helper marked `user-invocable: false`; one settings file and one `/settings`; command autonomy understandable at a glance; what is installed explorable; credential stores hidden by a setting (`never` by default), subagents' always; all seven tools on, `grep` and `find` built in; three shells on native Windows; a row to type an answer of one's own; project agents approved per project; the command lifecycle (`completed`, a confirmed `abandoned`, status checks).

### Look and themes (2026-11-04)

User decisions of 2026-11-04 and 2026-11-06 on the scrollbar, the editor's box, themes, a distinct look (`panels` and the `header` banner by default; `tinted` and the `bar` bottom since the second steer of 2026-11-20) and the theme editor, and of 2026-11-19 on developing every look to panels' level, with new ones, and designs for the bottom of the screen: [THEMES.md](THEMES.md).

### Copy, paste and keys (2026-11-04)

Built; moved out on 2026-11-27 for room, now in [INTERFACE.md](INTERFACE.md#copy-paste-and-keys-2026-11-04): clipboard built in with nothing to install, nothing that alarms endpoint security, no OS-level input monitoring, copy-on-select on macOS, key remapping (`/hotkeys`), selection keys as in an editor, effort levels as they are.

### Packages, providers and MCP (2026-11-04)

Built; moved to [DECISIONS.md](DECISIONS.md#packages-providers-and-mcp-2026-11-04) on 2026-11-27 for room: packages as the extension model, their code only in separate executables, their programs from their releases; no code for the company's proxy in the public core; one provider boundary, Copilot and ChatGPT first; model lists from the providers; no Claude subscription login; Copilot's `X-Initiator`; requests name Scramjet; `/model` lists only providers in use; MCP in the core with progressive disclosure.

### Usage (2026-11-06)

Built; moved out on 2026-11-27 for room, now in [INTERFACE.md](INTERFACE.md#usage-2026-11-06): `/usage` shows what is used and left, at a glance (the approved sketch), the rest behind a details key.

### Session chains (2026-11-05)

Built; moved out on 2026-11-27 for room, now in [INTERFACE.md](INTERFACE.md#session-chains-2026-11-05): fresh-session next steps save `parentSession`, `/resume` shows chains flat, threaded or folded, earlier sessions shown above for display only.

### A sandbox for the main agent (2026-11-06)

Built; moved out on 2026-11-27 for room, now in [SANDBOX.md](SANDBOX.md#a-sandbox-for-the-main-agent-2026-11-06): `--sandbox read-only|workspace-write` with network a setting of its own; MCP servers start outside it; protected paths and Unix sockets as Codex's (`.claude` no longer protected since the [scope reset](#scope-reset-steer-of-2026-11-27)), but for `.git`, writable since 2.439.0 except its hooks and configuration, as in Claude Code's sandbox (user decision, 2026-11-27; kept at the third steer of 2026-11-27 with what it leaves open in `SECURITY.md`, and no check after each command, which would catch three of its four routes).

### Hand-offs and going back (2026-11-07)

Built; moved out on 2026-11-27 for room, now in [COMMAND-SETS.md](COMMAND-SETS.md#hand-offs-and-going-back-2026-11-07): `Waiting for you` whenever the turn is with the user; going back reopens the choice that was offered there.

### RPC mode and off-device front ends (2026-11-09)

User decisions of 2026-11-09 to 2026-11-16, moved to [RPC.md](RPC.md#the-user-decisions-it-rests-on) on 2026-11-17 for room: RPC mode speaks ACP; approvals, questions and sign-in go over it, credentials never out; one core for the full screen and RPC mode; no listening port, server or daemon in the terminal binary; the dashboard (Flightdeck) in a repository of its own, local until the user asks, terminal-like, its overview showing running and waiting sessions first.

### Command sets' home and Scramjet's sunset (2026-11-09)

Built; moved out on 2026-11-27 for room, now in [COMMAND-SETS.md](COMMAND-SETS.md#command-sets-home-and-scramjets-sunset-2026-11-09): set files named `commands/<command>.md` and `agents/<agent>.md`; Mach 12 in its own repository; the `scramjet` set, its skill and the lint in this repository.

### Releases, updates and going public (2026-11-09)

Built; moved to [DECISIONS.md](DECISIONS.md#releases-updates-and-going-public-2026-11-09) on 2026-11-27 for room: releases for testing on every platform, only for a version the user asks for, public as alphas; `update` and `update self` as Scramjet's; "what's new" and `/changelog`.

### Scramjet 2 and a clean history (2026-11-10)

Built; moved to [DECISIONS.md](DECISIONS.md#scramjet-2-and-a-clean-history-2026-11-10) on 2026-11-27 for room: scramjet-rs becomes Scramjet 2 in a new public `LeanAndMean/scramjet`; versions 2.x.y; v2 owns its layout and formats (`scramjet`, `~/.config/scramjet`, `.scramjet/`); upgrading from Scramjet 1; the changelog; a history with nothing of the company in it.

### Leaving alpha (steer of 2026-11-25)

User decisions. Built and moved to [DECISIONS.md](DECISIONS.md#leaving-alpha-the-stable-release-steer-of-2026-11-25) on 2026-12-10 for room: the stable release (v2.449.0, 2026-11-30), what it needed (the README for new users, the guides, the API-key providers, `SECURITY.md` and the privacy note) and the reference guides and short `--help` after it.

- **No freeze and no stabilisation stage:** features and designs keep evolving, through items the user agrees at a steer ([scope](#scope-reset-steer-of-2026-11-27)). What stable promises instead: a change to a setting, key id, file format or command-set format keeps reading the old form, or converts it, rather than refusing it, so that an update never breaks a user's files. Files carry no format version (third steer of 2026-12-02): formats grow by added keys, as Claude Code's and Codex's do; a version key comes only with the first change that cannot be additive, its absence meaning the form before it. Which looks and bottoms stay changes later on those terms, as the command tools' names do ([below](#command-tools-by-intent-handoff-and-get_command-third-steer-of-2026-11-27)).
- **One stream:** no alphas after the stable release, and no alpha or canary channel; releases are normal GitHub releases and `update self` takes the newest.
- **The product is Scramjet,** version 2, not branded "Scramjet 2": the README, guides, `--help`, the program's messages and release titles say Scramjet, naming Scramjet 1 only where telling them apart matters (upgrading, running both).
- **Not now:** issue templates, a contributor guide or outside contributions, Discussions, a homepage or social preview.

### Scope reset (steer of 2026-11-27)

On 2026-11-25 and 26 the loop, its queue waiting on the user, built about 70 features no steer had asked for (2.350.0–2.418.0), most taken from Claude Code and Codex. The user went through each. Their principles, for what comes next:

- **Scope comes from the user.** A new user-facing feature is built only from an item agreed at a steer ([CLAUDE.md](../CLAUDE.md)). What other harnesses have is evidence for a steer, not a backlog; "no freeze" ([above](#leaving-alpha-steer-of-2026-11-25)) means agreed features keep coming.
- **No friction for security that cannot be guaranteed.** The OS sandbox contains; permission rules (allow, ask and deny lists, command patterns) do not: a capable model gets past them, they are opaque and hard to audit, and they keep stopping the agent for trivial things. `--ask` stays opt-in, as it is.
- **What the agent can do through bash needs no feature of its own:** a subagent in the background (`scramjet -p` through bash; native ones let the main agent move on before they finish, as when one posted a PR review before half its reviewers were done), a command in the background, a session in a new worktree, reading a web page (`curl`), a diff (`!git diff`).
- **Nothing frontier models no longer need:** todo tools (Claude Code withdrew them on newer models, which keep track without a checklist while the tools take context), plan mode, commands that only wrap a prompt (`/init`, `/review`, `/security-review`: asking does the same), creation wizards (asking the agent is faster).
- **Few slash commands.** One few would use, or one that a `/settings` row already does, goes.
- **Names show their source.** The `/` list shows a set's or a plugin's command as `/SET:COMMAND` and a skill as `/skill:NAME`; typing the bare name filters to it, and Tab takes it. Nothing runs by a bare name that hides where it comes from, which would erode trust in what is chosen (2.399.0's skills as `/NAME` go). Scramjet's built-ins, and the built-in set's `/bug` (2026-11-17; confirmed at the second steer of 2026-11-27), keep their names.
- **No unbounded copies of the user's files.** A feature that saves the content of files the agent changes (as `/rewind` kept a copy of each file it replaced, never removed, however large) can fill the disk; it needs a bound and a cleanup, or it does not ship. Sessions, logs and the other records Scramjet exists to keep are not meant here.

What was removed and what was kept is built (2.419.0–2.430.0); its lists moved to [DECISIONS.md](DECISIONS.md#scope-reset-removed-and-kept-steer-of-2026-11-27) on 2026-11-27 for room. `/loop` and `/goal` stay; the user has not tried them yet (second steer of 2026-11-27).

Agreed designs:

- **Other harnesses' files, recognized but off by default** (built; moved to [DECISIONS.md](DECISIONS.md#scope-reset-removed-and-kept-steer-of-2026-11-27) on 2026-12-10 for room): a toggle each in `/settings`, the first start that finds any saying once where to turn them on.
- **Memory:** today the agent reads past sessions (the prior-session fallback, and the `reading-past-sessions` skill describing Scramjet's and other harnesses' session formats). No memory the agent writes until a design is clearly worth its complexity. Other harnesses' memories are read through their toggle; the agent never changes them on its own, and when the user asks it to, only the sandbox's settings limit it.
- **Subagent worktrees** (`isolation: worktree`, item 77) stay as built (second steer of 2026-11-27).
- Built and moved to [DECISIONS.md](DECISIONS.md#scope-reset-removed-and-kept-steer-of-2026-11-27) for room: copying a selection as markdown (2.432.0), going back without a question (2.431.0), Escape before any reply (2.431.0).

### Command tools by intent: `handoff` and `get_command` (third steer of 2026-11-27)

Built (2.440.0–2.442.1); moved out on 2026-11-28 for room, now in [COMMAND-SETS.md](COMMAND-SETS.md#command-tools-by-intent-handoff-and-get_command-third-steer-of-2026-11-27): `handoff` ends the agent's part (status, summary, next steps), `get_command` prints a command's instructions for the running one; the old names stay accepted until agents use the new ones reliably.

### Quoting, editor keys and GPUs in the sandbox (second steer of 2026-11-28)

Built; moved to [INTERFACE.md](INTERFACE.md#quoting-editor-keys-and-gpus-in-the-sandbox-second-steer-of-2026-11-28) on 2026-12-10 for room: Ctrl+Q quotes a selection into the prompt; Ctrl+Z undoes and Ctrl+Y redoes on every platform; the sandbox reaches the GPUs; `scramjet update` with no packages says what it leaves alone.

### Ahead of RPC mode (2026-11-11)

User decisions of the second steer of 2026-11-11, all built, moved to [DECISIONS.md](DECISIONS.md#ahead-of-rpc-mode-2026-11-11) on 2026-11-17 for room: the progress indicator, other harnesses' sessions readable, write access granted while working, new command-set repositories, the linter's gaps, local models in `/login`, provider-only packages under `[Providers]`.

### Local models' scope (2026-11-12)

Built; moved to [DECISIONS.md](DECISIONS.md#local-models-scope-2026-11-12) on 2026-11-27 for room: no catering to one model's quirks; Qwen 3.8 27B the reference local model; models are untrusted and new ones tried only with the user's approval, sandboxed; what stayed of 2.168–2.191 and what went.

### Providers from a model catalog (2026-11-16)

Built; moved to [DECISIONS.md](DECISIONS.md#providers-from-a-model-catalog-2026-11-16) on 2026-11-27 for room: providers and models from a catalog URL in models.dev's shape, kept in Scramjet's settings; a package stays independent of a proxy it also reaches; no more of Claude Code's and Codex's keys adopted; installing Scramjet from a proxy's setup.

### Agents, the sandbox's reach and model changes (2026-11-17)

Built; moved to [DECISIONS.md](DECISIONS.md#agents-the-sandboxs-reach-and-model-changes-2026-11-17) on 2026-11-27 for room: model changes the agent did not make marked as Codex and Claude Code do; the harness's tools can be turned off; built-in `explore` and `general-purpose` agents; `/bug`; a sandbox policy ([below](#a-sandbox-policy-signed-off-2026-11-23)); subagents that write at moderate priority.

### A sandbox policy (signed off 2026-11-23)

Built; moved out on 2026-11-27 for room, now in [SANDBOX.md](SANDBOX.md#a-sandbox-policy-signed-off-2026-11-23): `sandbox` as an object in Claude Code's shape (`filesystem.allowWrite`, `denyRead`, `allowRead`) with Codex's modes; subagents set apart (`sandbox.subagents`), read-only by default; the project-only reach (`blockReadsOutsideWorkingDirectories`), honored by the file tools always; network on or off; processes hidden on macOS as Codex's.

### Scale through ACP sessions and an external runner (steer of 2026-11-23)

The user runs large swarms over `scramjet acp` from a proprietary repository of their own: an external runner drives many processes of 16–64 sessions each, one task per session with its own sandbox and access, against self-hosted vLLM models on HPC nodes, with partly trusted open-weights models. That work is the scale work, done from elsewhere. Its measurements (in `LeanAndMean/scramjet#3`, `#5` and the findings relayed at this steer) show in-process sessions are cheap (about 220 KB idle, 5 ms of agent CPU a turn) but one big process loses per-task sandboxing, cannot span machines or job lifetimes, cannot keep the key from a sandboxed main agent, and makes each command's fork dearer. So the scale work here is now (user decision, 2026-11-23):

- **Cheap, isolated, configurable ACP sessions.** What a session costs per command and per request (no fork of the agent per command, directives only where they apply, `!command` keys cached), what it can reach (file tools refusing the agent's own `/proc`, a sandbox root from an allowlist, a launcher setting for a site's bubblewrap wrapper, an isolation flag), what a client sets per session (a profile in `session/new`), and what it leaves to the client (overload: with retries off, no shared Retry-After wait either; the client's own adaptive concurrency is the overload control).
- **A dispatch backend** (deferred at the steer of 2026-11-24, below). Children handed to an external runner through a file contract (a batch written atomically into an inbox, `status.json` and `results.jsonl` in an output directory, a batch's name never run twice), so one agent can drive tens of thousands of tasks without holding them.

Dropped: admission inside one process for thousands of children and S5's target of about 8,000 requests in flight in one process. Overload control lives with the client. What stays: the invariants under [Resource bounds and admission](#resource-bounds-and-admission) for what one process does hold (bounded buffers, every attempt cancellable, uncertain effects never re-run), the 8 children per process, and the shared Retry-After wait while retries are on. The session profile is signed off (steer of 2026-11-24; `docs/RPC.md` section 3). The dispatch tool below is deferred (steer of 2026-11-24): a frontier model driving cheap on-prem workers drives the runner's own command line through `bash` (the batch written with `write`, then the runner's submit and wait, with a long `timeout`), which needs nothing of Scramjet and leaves the runner owning its contract; a few cheap subagents are agent files whose `model:` names their model (built, `src/agent/subagent.rs`), so which endpoints and models are eligible stays in the runner or in those files, and Scramjet opens no routing or budget design of its own. The tool is built only when driving the runner that way shows a concrete failure (a batch submitted twice after a resume, a wait that cannot last, progress missed), and then only after the swarm runner's agent has reviewed the contract (the user relays it). If built, it also gets a cap on a batch's tasks in the settings (a runner may point at a paid API) and says that results come from partly trusted models and are untrusted data.

**The dispatch tool's file contract** (proposed at the second steer of 2026-11-23; deferred at the steer of 2026-11-24, above; nothing of it built): an inbox of batches written atomically, a status and results per batch in an output directory, a NAME never run twice; the `dispatch` tool that submits and waits, how it would be checked and what is open if it is built, moved to [ISSUES.md](ISSUES.md#the-dispatch-tool-deferred-steer-of-2026-11-24) on 2026-12-10 for room.

### The sandbox screen (steer of 2026-11-24)

Built; moved out on 2026-11-27 for room, now in [SANDBOX.md](SANDBOX.md#the-sandbox-screen-steer-of-2026-11-24): `/sandbox` (`/permissions`) is the one place for the main agent's and subagents' sandbox, in plain questions; each choice means what it says, commands included; changes apply at once and are remembered per project, with a key to save them as the default; `/settings`' headings stand out.

### The draft and its undo (second steer of 2026-11-24)

Built; moved out on 2026-11-27 for room, now in [INTERFACE.md](INTERFACE.md#the-draft-and-its-undo-second-steer-of-2026-11-24): the unsent prompt is saved with its session; undo has a default key in Windows Terminal, Ctrl+Z on native Windows, several steps and redo.

### What the context holds, shown (2026-11-17)

Built; moved out on 2026-11-27 for room, now in [INTERFACE.md](INTERFACE.md#what-the-context-holds-shown-2026-11-17): `/context` as Claude Code's; `/system-prompt` shows the instructions as last sent; the README as a front page with the guides under `docs/guide/`.

### Selecting by page, /settings' headings and /resume (2026-11-18)

Built; moved out on 2026-11-27 for room, now in [INTERFACE.md](INTERFACE.md#selecting-by-page-settings-headings-and-resume-2026-11-18): Shift+PgUp/PgDn move a selection's end a page; `/settings` as one filterable list under headings; `/resume` opens fast; WSL interop stays open with the stores hidden.

### /clear (2026-11-19)

Built; moved out on 2026-11-27 for room, now in [INTERFACE.md](INTERFACE.md#clear-2026-11-19): `/clear` lands on the launch screen.

### Keys that work in every terminal (third steer of 2026-12-01)

Built; moved to [INTERFACE.md](INTERFACE.md#keys-that-work-in-every-terminal-third-steer-of-2026-12-01) on 2026-12-10 for room: every action has a default key that every supported terminal delivers, and hints name it; full key reporting asked for (the kitty protocol, then modifyOtherKeys); a per-terminal table only where no key serves; yank dropped; default keys change only once the user signs off the exact change at a steer.

### Transparent without overwhelming (fifth steer of 2026-12-01)

The user's principle, its full text moved to [INTERFACE.md](INTERFACE.md#transparent-without-overwhelming-fifth-steer-of-2026-12-01) on 2026-12-10 for room: be as transparent as possible about what the harness is doing, without overwhelming the user; a state that is nearly always the same shows only as its exception; the footer's directory, context fill, model and effort, and the launch banner's lists by name, stay, a design never trading their function for form. New interface is judged against it.

### Publishing by the user's choice, for any set (second steer of 2026-12-02)

Built; moved to [COMMAND-SETS.md](COMMAND-SETS.md#publishing-by-the-users-choice-for-any-set-second-steer-of-2026-12-02) on 2026-12-10 for room: the user's publication setting applies to any top-level command, per set and per command, for this project or all; a set's `autonomy-defaults.yaml` may suggest one; `allowed-tools` limits nothing (items 139, 140).

### Packages from an archive file (third steer of 2026-12-03)

Built; moved to [DECISIONS.md](DECISIONS.md#packages-from-an-archive-file-third-steer-of-2026-12-03) on 2026-12-10 for room: `scramjet install FILE` (or a public `https://` URL) installs a package archive, replacing an installed package of the same name; `update` downloads again only a URL's (item 141); a model that reasons with no effort setting has a form of its own (item 142).

### Old tool names, the model list's order and others' files (steer of 2026-12-04)

Built; moved to [COMMAND-SETS.md](COMMAND-SETS.md#old-tool-names-the-model-lists-order-and-others-files-steer-of-2026-12-04) on 2026-12-10 for room: the old command tools' names are no longer offered or accepted, history still read (item 143); `/model`'s all-models list sorted A to Z within each provider (144); another user's files load within a project the user chose (145); a project's `autonomy.yaml` may loosen the user's edges, not built.

### The looks kept, and the defaults made clear (fourth steer of 2026-12-04)

Built; moved to [INTERFACE.md](INTERFACE.md#the-looks-kept-and-the-defaults-made-clear-fourth-steer-of-2026-12-04) on 2026-12-10 for room: every look, bottom and banner stays under its name (items 83 and 86); Flightdeck draws no other look for now; the default is marked as recommended wherever one is chosen (146).

### Polishing the interface (fifth steer of 2026-12-04)

Built; moved to [INTERFACE.md](INTERFACE.md#polishing-the-interface-fifth-steer-of-2026-12-04) on 2026-12-10 for room: `--ask`'s approval as a select dialog (147); errors naming the provider and model, a standard error body shown as its message and type, nothing hidden (148); subagent cards (149, reworked by 152); a working-animation setting (150, changed by 153); an Appearance page previewing a sample session (151).

### Subagent cards that show their calls, and six animations (sixth steer of 2026-12-04)

Built; moved to [INTERFACE.md](INTERFACE.md#subagent-cards-that-show-their-calls-and-six-animations-sixth-steer-of-2026-12-04) on 2026-12-10 for room: each child among several under a small heading of the card's form, its task and latest calls live, every chain step and parallel task listed from the start (152); the animations' set changed, shimmer kept, orbit, drop, tide, trace, sand and typing added (153).

### The animations' room, and a running subagent's time (steer of 2026-12-05)

Built; moved to [INTERFACE.md](INTERFACE.md#the-animations-room-and-a-running-subagents-time-steer-of-2026-12-05) on 2026-12-10 for room: every animation keeps the text where braille's is, shimmer made plainly visible, removed names read as unknown values (154); a running child's time shown live (155); a child's reply is not streamed.

### Orbit the default animation (steer of 2026-12-07)

Built; moved to [INTERFACE.md](INTERFACE.md#orbit-the-default-animation-steer-of-2026-12-07) on 2026-12-10 for room: `orbit` the default animation and the one `/settings` recommends (item 157); `braille` stays under its name.

### Other tools' workflows as command sets (steer of 2026-12-07)

Built; moved to [COMMAND-SETS.md](COMMAND-SETS.md#other-tools-workflows-as-command-sets-steer-of-2026-12-07) on 2026-12-10 for room: the claim that a command set reproduces the workflows other tools program, built with today's features only as seven sets in the public `LeanAndMean/scramjet-workflows` (`v0.1.0`; demonstrations under their originals' names, not maintained long term; item 156). The same workflows, not the same guarantees. Writing subagents are the sets' requirement; the read-only default stays. Of the harness gaps found, (3) a set-root variable is agreed (item 163, [below](#a-sets-own-directory-third-steer-of-2026-12-10)); (1) a declared fresh session, (2) a loop's cap or exit check, and `-p` chaining are not built, and come back only if a set's own fix fails when tried.

### More harnesses' sessions, and orbit first (third steer of 2026-12-09)

Built; moved to [COMMAND-SETS.md](COMMAND-SETS.md#more-harnesses-sessions-and-orbit-first-third-steer-of-2026-12-09) on 2026-12-10 for room: the `reading-past-sessions` skill also covers GitHub Copilot, Cursor and Gemini CLI, those not checked here said to be unverified (item 158); the animations listed with orbit, the default, first (159).

### Refactoring, hooks and the review backlog (steer of 2026-12-10)

The user asked what next steps would be useful. Agreed, in this order:

1. **Item 160, a refactoring pass,** in the order below. Its commits change no behavior and keep the version, but for (e)'s fixes. A read-only survey (2026-12-10) found the one core for the full screen and ACP mostly real (`drive.rs`'s `Front`, `run_turn`), about a third of `src/` inline tests, and little copied code; the parts:
   - **(a)** Inline test modules move into sibling `tests.rs` files, as `agent.rs`, `mcp.rs` and `local.rs` already have them: 10 of the 17 files over 2,000 lines then fall under it (`calls.rs` 3,245 → 974, `turn.rs` 2,494 → 658), so each session reads less.
   - **(d)** `acp.rs` split into its three parts (the connection, the per-session front end, the updates) under `acp/`; `tools.rs`'s process running (shells, `run_process`, what is left running) into a module of its own; the functions nothing calls removed (`Providers::local_servers`, `os::executable`), and those only tests call kept as test hooks or removed, the loop's call.
   - **(e)** Subagents run on the main agent's loop. `run_child` (`src/agent/subagent.rs`) is a second loop: it builds its requests by hand, runs a reply's calls one at a time and has no compaction, so features have been written twice (37 of the 47 commits that changed `subagent.rs` since 2026-11-10 also changed `turn.rs`, `calls.rs` or `request.rs`). Its requests, replies and calls go through the code the main turn uses. What children are given stays as it is: their tools, read-only by default, writers in worktrees, no MCP. What the shared loop does comes with it (the user): a child that fills its window compacts and goes on rather than failing, and its calls run together as the main agent's do; these are fixes (patch versions, in the changelog). `/darkstar:review` checks it after, since it touches how children's calls are sandboxed. Hooks (161) then run in subagents from one place.
   - **(b)** The front ends' shared core finished in `drive.rs`: one way to set the effort and to remember the model, honoring `remembers` (7 sites set the effort today, only ACP's and `drive.rs`'s checking it, and `scope.rs` saves the model directly; latent, as the full screen always remembers); one runner for `!` commands during a turn (`screen.rs`'s `shell`, `acp.rs`'s `bash`); fork, branch and `/tree` moves returning results each front end shows its own way (their messages already differ); reload's problem list shared.
   - **(c)** Each settings key declared once in `settings.rs`, where today each is written in about ten places (its row, group, label, description, field, default, `apply`, `shown`, `cycle`, `KEYS`); its menu rows, package management and MCP parsing moved out of it.
   - Not done: splitting the crate (a real one-line change rebuilds it in about 6 s), restructuring `sandbox.rs` (only its tests move), and the large but cohesive files (`select.rs`, `providers.rs`, `terminal.rs`, `args.rs`).
2. **Item 161, hooks, as Claude Code's.** The user has seen hooks used in ways that are not safety theater, such as running a linter after edits and writes, so Scramjet supports them; a user's hooks should carry over from Claude Code, and from Codex where it agrees. This brings back what the scope reset took out (2.423.0), with 2.377.0–2.384.0 as the map, brought up to Claude Code 2.1.336 (its reference: `https://code.claude.com/docs/en/hooks`) and checked against Codex 0.174.0 (`https://developers.openai.com/codex/hooks`), whose hooks follow Claude Code's events and fields:
   - **Shape:** Claude Code's `hooks` object as it is (`{"PostToolUse": [{"matcher": "Edit|Write", "hooks": [{"type": "command", "command": …, "timeout": …}]}]}`), its matchers; the event's JSON on stdin with Claude Code's fields; exit 0, exit 2 blocking with stderr for the model, other exits as notices; its JSON output (`decision`, `permissionDecision` and `updatedInput`, `additionalContext`, `systemMessage`, `continue`, `suppressOutput`); `CLAUDE_PROJECT_DIR`. Matching hooks run together, each distinct command once, as the user and outside the agent's sandbox, as MCP servers start outside it.
   - **Tools:** Claude Code's names (`Bash`, `Read`, `Write`, `Edit`, `Grep`, `Glob`, `LS`, `Agent` and `Task`, `mcp__SERVER__TOOL`) and Codex's `apply_patch` match Scramjet's tools, as Scramjet's own names do; `tool_input` carries Claude Code's fields (`file_path` and the rest) beside Scramjet's, so a hook reading `.tool_input.file_path` works unchanged (Codex keeps its own input there).
   - **Events:** the 13 that 2.377.0–2.383.0 ran (`PreToolUse`, `PostToolUse`, `PostToolUseFailure`, `UserPromptSubmit`, `Stop`, `StopFailure`, `SessionStart`, `SessionEnd`, `PreCompact`, `PostCompact`, `SubagentStart`, `SubagentStop`, `Notification`), and `PermissionRequest` (under `--ask`) and `Interrupt`, which Claude Code and Codex share. Claude Code's other events, and handler types other than `command` (`http`, `mcp_tool`, `prompt`, `agent`), are named in one warning and skipped, so a whole Claude Code settings file loads.
   - **Where they are read:** the settings' `hooks`, for every project; a project's `.scramjet/hooks.json` (`{"hooks": …}`, the shape of Codex's `.codex/hooks.json`); a command set's or a Claude Code plugin's `hooks/hooks.json`, with `${CLAUDE_PLUGIN_ROOT}` its directory; Claude Code's own settings files (`~/.claude/settings.json`, `.claude/settings.json`, `.claude/settings.local.json`) once a new toggle under `/settings` → Claude Code's files turns them on, off by default as the others are. Codex's files are not read: their hooks are copied.
   - **Trust:** a project's own hooks (its `.scramjet/hooks.json`, and Claude Code's project settings once on) run only once the user approves them for that project, and are asked about again when they change, as project agents are approved (Codex trusts each hook by its hash, Claude Code by its workspace trust). The user's own hooks, and those of installed sets and enabled plugins, run without asking. `--bare` runs none, as Claude Code's.
   - **`/hooks`**, as both name it, lists the hooks by event with their source and what is wrong with them, and is where a project's hooks are approved.
   - Subagents' tool calls run the tool hooks, as Claude Code's do (after 160 (e)); ACP sessions run hooks as the full screen does. The loop decides the details, each a `Choice:`.
3. **Item 162, retiring superseded choices** (the user: "go through and retire the ones that are superseded or are no longer relevant"). The loop goes through the `Choice:` trailers no `Reviewed:` trailer covers and retires each whose choice is gone from the product (removed, or replaced by a later change to the same thing), was decided by a later steer, or concerns a state that no longer exists (the alpha releases, migrations finished, tests or documents since rewritten), with `Reviewed: <commit> <choice, in a few words> — retired: <what superseded it>` trailers in docs-only commits, so the user can check any of them. Every choice whose effect is still in the product waits for the user, however small; the next steer gets them as a digest grouped by area, the most consequential first.

### A set's own directory (third steer of 2026-12-10)

Built (2.509.0). Item 163, after 162: native sets' commands and agents get `${CLAUDE_PLUGIN_ROOT}` as their set's directory, as Claude Code plugins' commands do and 161's `hooks/hooks.json` will, so a set ships scripts its commands call. Written with forward slashes (`C:/…`; plugins' too), checked on the Windows build; a script's portability is the set's. Not built from the same talk: per-set consent for writing subagents, a command's own `sandbox:`, a declared fresh session, loop caps, `-p` chaining, a skills hook; each comes back only if a run shows the need.

### MCP sign-in, and Scramjet on a shared cluster (fourth steer of 2026-12-10)

Item 164, after 160 and before 161 (the user: MCP OAuth into the objectives): HTTP servers sign in by the MCP authorization spec, as Claude Code's and Codex's do, written on Scramjet's own HTTP code rather than rmcp's `auth` (a second HTTP stack, no paste). With it, from a cluster whose modulefile installs Scramjet: servers from an environment variable, a server with an unset `${VAR}` skipped rather than stopping the start, a managed install's update hint, and options before a subcommand never sent as a prompt. Not built: `headersHelper`, a provider's base URL from the environment (until a run shows the need). The detail is in [TASKS.md](TASKS.md#current-focus).

### Sign-in pages over SSH, the sandbox on diskless machines, and site packages (steer of 2026-12-14)

Item 165 (`LeanAndMean/scramjet#25`): in a remote session (`clipboard::remote()`), the login dialogs (the package's, ChatGPT's browser login, the full screen's `/mcp login`, and the device code's) copy through the terminal with OSC 52, run no `xdg-open` and do not say a browser opened, and show the page as an OSC 8 hyperlink. Item 166 (`LeanAndMean/scramjet#26`): where `/` is the initial ramfs (`rootfs`), bwrap's `pivot_root` fails; the warning names `sandbox.launcher`, the configuration guide gives a launcher recipe, and Scramjet does the launcher's work itself (a private user and mount namespace, `/` bind-mounted and moved over itself, capabilities dropped, then bwrap), so diskless machines need none. 166's built-in path is process isolation: reviewed with `/darkstar:review`, and tried on the remote server. Item 167 (`LeanAndMean/scramjet#28`), after them: a site offers packages through `SCRAMJET_PACKAGES` (directories, as `SCRAMJET_MCP_CONFIG` offers servers), read as installed packages with their programs in place, the user's own of a name winning, left alone by `update` and `remove`, marked as the site's, and turned off by name in `disabledPackages`; no system settings layer.

### Cut, a chain's earlier sessions apart, Ctrl+Q on Windows, and copying the other form (steer of 2026-12-16)

The user's asks. Item 168: Ctrl+X cuts the text selected in the prompt's editor (copied, then deleted; one undo step); without a selection there it does nothing new, and `/resume`'s and `/models`' own Ctrl+X stay theirs. Item 169, a chain's earlier sessions apart from Ctrl+O (the user: the summary's "Ctrl+O to expand" opened every earlier session as well): (a) Ctrl+O shows the current session's hidden lines only (tool output, compact reads, a command's text), no longer the earlier sessions; (b) an earlier session's summary is always shown whole; (c) a click on an earlier session's heading opens or closes that session's conversation, and Alt+O opens or closes all of them, the heading's hint saying "(click or Alt+O to show its conversation)". Ctrl+R stays free (Claude Code's prompt-history search). Item 170: Ctrl+Q does not quote on the user's Windows (`scramjet.exe` 2.486.0, which has it since 2.445.0): find why and fix it. Not reproduced (2026-12-17; [TERMINALS.md](TERMINALS.md#windows-terminal)): it quotes in Windows Terminal 1.25 with 2.486.0; the report came from a colleague's PC, perhaps on an older version, and the user re-raises it as an issue if it holds. Item 171, copying the other form without `/settings`: with a selection, Alt+C copies it in the form `copyMarkdown` does not choose (the text shown while it is on, the markdown while it is off), and a copy from a reply notes which form went ("Copied as markdown", "Copied as shown"). Rejected: Ctrl+Shift+C (Windows Terminal, GNOME Terminal, kitty and Konsole keep it as their own copy, and without key reporting it arrives as Ctrl+C) and a second Ctrl+C (the selection goes after a copy, and Ctrl+C without one clears the prompt). Where Alt does not arrive (Apple's Terminal without "Use Option as Meta key"), `/hotkeys` says so, and a click still opens a session.

### A desktop interface on one core interface (steer of 2026-12-17)

Item 172, `LeanAndMean/scramjet#29` (the user's issue of 2026-12-17): a keyboard-first, GPU-drawn desktop interface. The full screen's parity is its floor, WSL is first-class (a WSL project keeps its Linux tools, paths and configuration), and the full screen stays first-class with no desktop dependencies for terminal and SSH users. The user's decisions:

- **One repository, one core interface, two first-class interfaces** (not a separate repository over ACP, as Flightdeck is: most of Flightdeck's parity work was rebuilding the full screen's behavior in another language, its commits naming "as the full screen" 275 times). A typed interface to the core, commands in and events and requests out, with an in-process transport and a stdio one (for a native Windows window driving `wsl.exe … scramjet`, or `ssh`). The full screen and line mode become its clients, as Codex's TUI became a client of its app-server (in-process by default; `codex-rs/tui` no longer depends on `codex-core`, read on 2026-12-17). ACP becomes an adapter on it for third-party clients; RPC mode's decisions ([RPC.md](RPC.md#the-user-decisions-it-rests-on)) stand.
- **The desktop is a program of its own** in a Cargo workspace beside `scramjet`, so the terminal program never links its GUI crates. Framework: the official `gpui` (Apache-2.0, its own repository since 0.3.0 of 2026-12-09) first, GPUI-CE as the fallback; nothing GPL from Zed (its `ui` and `editor` crates).
- **Stages:** (1) a proposal for the interface in `docs/` ([CORE.md](CORE.md), written 2026-12-17) (its messages, the built-ins' actions apart from their pickers, the transports, how parity is checked across both interfaces), signed off by the user at the second steer of 2026-12-17, all six of its questions as proposed; (2) the full screen and line mode moved onto it in pieces with no change of behavior, each checked by the PTY journeys and the scripted screens; (3) ACP as an adapter on it; (4) the desktop program, from #29's first test (a session in a WSL project, a question answered, tool output looked at, resumed in the full screen). How the window reaches a WSL core (WSLg, which has only software Vulkan here without a system package, or Windows' own window over the stdio transport) is decided from stage 4's evidence.
- **Not now:** detaching from a running session and attaching again (Claude Code's `--bg` and `claude attach`), which needs the core to outlive its window: a later decision of the user's, which reverses RPC mode's "no daemon with the full screen as a client"; the interface keeps it open. IDE features (#29's longer term) wait for an issue of their own.

## Essential responsibilities and invariants

### Execution and authority

The runtime owns sessions, request admission, tool execution, cancellation, command continuation, approval, and provenance. Commands own their intended outcomes and eligible continuation edges. The TUI presents state and returns user intent; provider adapters and extensions cannot silently redefine authority.

The runtime must operate without a TUI or optional plugins. Do not introduce a centralized workflow DAG, control-flow DSL, mandatory daemon, or general persistent job engine to run a normal session. Internal lifecycle representations are allowed; command-owned relationships must not acquire a second workflow authority.

Isolate each agent's context, route, working directory, capabilities, and cancellation. Do not change process-global cwd, environment, or credentials to switch agents. Failed/incomplete model responses must not execute partial tool calls. Correlate results with actual invocations and reject stale results after session replacement.

Default specialist children to genuinely read-only capabilities. An unrestricted shell is not read-only. Parallel writers need explicit workspace ownership or separate worktrees; conversation isolation does not prevent file conflicts. Readers of a changing checkout are not automatically consistent snapshots. Tool allowlists are not an OS sandbox.

### Boundary robustness

Accept valid opaque data and legal protocol representations within explicit aggregate byte, storage and work budgets. Provider identifiers are data, not paths, tool capabilities or assumed short names. Preserve required values exactly; reject ambiguity rather than silently repairing contradictions. Execution approval, provenance, complete-response authority and uncertain-effect no-retry rules remain strict.

Separate documented protocol constraints, user/safety policy, client resource budgets and unverified hypotheses. Samples do not establish maxima. Capacities must preserve the selected useful consumer and account for framing/serialization overhead; saving trivial bytes is not a reason to reject valid data through unsupported field-size assumptions. Refuse actual budget exhaustion as a resource limitation, unsupported execution semantics as unsupported, and malformed or incomplete protocol as such. Fixtures and review must challenge—not canonize—representation assumptions.

### Resource bounds and admission

Bound live agent state, queued work, bytes in event/output buffers, request serialization, tool processes, storage backlog, and presentation caches. A request-count semaphore alone cannot establish bounded memory. Do not recursively embed descendant transcripts in parent results.

Admission covers every model attempt, including retries and compaction. Separate agent existence, provider-request slots, tool-process slots, and downstream inference execution. Parents awaiting children must not monopolize permits needed by those children. Preserve interactive responsiveness and fairness under bulk work.

Separate transport-sharing identity from quota-pool identity: multiple routes/models/tabs can consume one provider quota. Scope credentials safely, capture them per request, and coordinate refresh without exposing secrets in logs or cache keys.

Enforce applicable request/token rate limits, concurrency ceilings, and provider cooldowns. Token accounting may require estimation before dispatch and reconciliation from actual usage; unsupported or unknown provider limits are not unlimited verified capacity. Keep backend context/output constraints separate from rate and admission policy.

Adaptive control chooses concurrency inside hard safety ceilings. Useful observations include throughput, latency/TTFT, error classes, and optional vLLM running/waiting counts, queue time, KV-cache usage, and preemptions. Seek enough outstanding work for useful batching, not the largest waiting queue. Use damped changes and bounded experimentation; do not pick universal queue-depth or KV-cache thresholds now.

A 429 with applicable rate-limit evidence differs from a proxy 502/504 or client timeout. Timeout is pressure evidence, not proof of rate limiting. Respect valid Retry-After signals; avoid synchronized retry storms. Telemetry is deployment/version-qualified and may be stale or unavailable; correct client-only operation must not depend on it. Proxy queues and replica topology can make backend metrics differ from client experience.

State quota scope honestly. Per-process admission does not enforce aggregate limits across tabs. Exact shared enforcement may later require an optional local coordinator; ordinary use must remain standalone.

Cancellation must remove queued work and settle owned local operations. Local cancellation does not prove remote generation or billing stopped. Track uncertain remote demand/usage separately from local transport slots; do not present uncertainty as settled zero. Bound unresolved remote exposure so replacement attempts cannot accumulate indefinitely after local slots are released. At that bound, pause additional dispatch pending reconciliation or an explicit recovery policy; do not invent a universal remote-completion timeout.

### Durable history, context, and presentation

Keep three responsibilities distinct: durable material execution history, active model context, and disposable presentation caches. Share immutable content where safe; spill large outputs to artifacts with bounded excerpts and load child detail on demand. Memory bounds must not silently falsify model limits or discard required context.

Define truthful acknowledgement boundaries for execution and persistence. Critical authorizations/transitions cannot be treated as committed before their required records are durable. Persist referenced artifacts before durable references. Handle storage pressure explicitly rather than growing unlimited queues.

A full disk must not stop the harness (user objective, 2026-11-06; lower priority). An agent can fill the disk by accident. It must then still be able to start, reach providers and run tools, so that the user can ask it to diagnose the problem and free space rather than having to intervene by hand. History it cannot save is held in memory within a bound, the user is told it is not saved, and it is written once space frees. A failed write never leaves a session file unreadable. The records the invariants above require before an effect stay strict.

Recovery reconstructs supported session facts, not automatic re-execution of external effects. Bind approval to exact payload, target, and current invocation. A dispatched write may have happened even if its result is lost: retain uncertainty and reconcile rather than blindly retry. Known usage includes failed work; unknown usage stays unknown.

### Native interaction

Use structured text/layout information with stable identities, grapheme/display-column mapping, and explicit hard-break versus soft-wrap semantics. Selection copies the last displayed selection, not a mutable future range or hidden source. Preserve reading anchors without tying every repaint to total history size.

UI progress may be coalesced, but material execution events and final results must not silently disappear. One terminal owner presents runtime state through bounded projections; children never acquire the terminal. At high agent counts show summaries and load details on demand rather than painting every token from every agent.

Presentation stays easy to change (user decision, 2026-11-02). The look (glyphs, colors, emphasis, spacing), much of it matched to Scramjet so far, is a starting point, not a commitment, and so is any later design language or theme. Display code says what it shows (a prompt, a reply, reasoning, a pending or failed tool, a diff line, a status, a warning); one place decides how each looks, shared by the printed output (`-p`, piped input) and the full-screen UI, so restyling or adding themes changes that place rather than every renderer. Choosing a look does not hold up other work.

Preserve focus/input precedence, multiline paste without submission, Unicode editing, current approval presentation, and safe external-editor/suspend/exit restoration. Libraries do not guarantee those behaviors. Native clipboard/input journeys are required for supported platform claims; headless cells and successful clipboard API calls are insufficient.

The editor checks spelling as Scramjet's does (user request, 2026-11-06): misspelled words are marked in the theme's `spellcheckError` color with a curly underline where the terminal supports it. Code-like tokens are left alone: identifiers in camelCase or snake_case, paths, URLs, slash commands and short abbreviations. Checking never delays typing; the editor works normally until the dictionary has loaded. Beyond Scramjet's, it knows common developer words, takes the user's own from `words.txt` beside the settings and can be turned off (`spellCheck`).

## Proposed starting architecture

One Rust process per project tab, with lightweight async agent contexts sharing immutable resources and compatible HTTP infrastructure. One headless-capable runtime; a separately scheduled TUI consumes bounded state projections. Blocking work runs outside async workers with its own limits.

A supervised worker-process pool can follow a demonstrated crash-containment need (in-process supervision does not contain an OOM or abort); process separation is not a sandbox.

Session storage is simple and local, with rebuildable indexes; no shared database on a cluster filesystem as a coordination strategy.

Use internal Rust contracts for tools, provider transport, typed events, and structured interaction requests. Installable extensions are packages whose code runs as separate executables over versioned JSON ([packages](#packages-providers-and-mcp-2026-11-04)); do not promise a stable Rust dynamic-library ABI or unrestricted mutable hooks. WASI is a later option only if sandboxed distribution earns its cost.

Select and pin only the libraries the current slice needs; verify the licenses and notices of every enabled feature and transitive dependency.

## Open decisions, resolved when needed

- Providers beyond the first (GitHub Copilot and OpenAI Codex, 2026-11-04) and corporate proxy/TLS needs: resolve when needed; do not implement every inherited provider.
- Exact command and session-import contracts: choose representative valuable behavior, not broad compatibility by appearance.
- Storage representation, first-party crate boundaries, adaptive algorithm, and the package executables' protocol: choose from demonstrated consumers (the private provider package, MCP) and constraints.
- Cross-tab quota sharing and remote workers: establish need before adding coordination infrastructure.
- Target host/workload envelope and acceptance thresholds: record before a capacity claim, not from speculative benchmark targets.

## Reference evidence and limits

`~/repos/scramjet` is a read-only behavioral reference, not a dependency. What shaped the scale work: one full CLI subprocess per child, eight tasks and four launches per call rather than a global admission; streaming updates carrying growing message snapshots, serialized again each time. vLLM's optimization, tool-calling and metrics pages (2026-10-08) give no universal optimal client concurrency.

No benchmark or live load test has run; do not import performance claims from other projects. `~/repos/pi_agent_rust` must not be copied or ported ([CLAUDE.md](../CLAUDE.md)).
