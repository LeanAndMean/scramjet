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

Built; moved to [DECISIONS.md](DECISIONS.md#copy-paste-and-keys-2026-11-04) on 2026-11-27 for room: clipboard built in with nothing to install, nothing that alarms endpoint security, no OS-level input monitoring, copy-on-select on macOS, key remapping (`/hotkeys`), selection keys as in an editor, effort levels as they are.

### Packages, providers and MCP (2026-11-04)

Built; moved to [DECISIONS.md](DECISIONS.md#packages-providers-and-mcp-2026-11-04) on 2026-11-27 for room: packages as the extension model, their code only in separate executables, their programs from their releases; no code for the company's proxy in the public core; one provider boundary, Copilot and ChatGPT first; model lists from the providers; no Claude subscription login; Copilot's `X-Initiator`; requests name Scramjet; `/model` lists only providers in use; MCP in the core with progressive disclosure.

### Usage (2026-11-06)

Built; moved to [DECISIONS.md](DECISIONS.md#usage-2026-11-06) on 2026-11-27 for room: `/usage` shows what is used and left, at a glance (the approved sketch), the rest behind a details key.

### Session chains (2026-11-05)

Built; moved to [DECISIONS.md](DECISIONS.md#session-chains-2026-11-05) on 2026-11-27 for room: fresh-session next steps save `parentSession`, `/resume` shows chains flat, threaded or folded, earlier sessions shown above for display only.

### A sandbox for the main agent (2026-11-06)

Built; moved out on 2026-11-27 for room, now in [SANDBOX.md](SANDBOX.md#a-sandbox-for-the-main-agent-2026-11-06): `--sandbox read-only|workspace-write` with network a setting of its own; MCP servers start outside it; protected paths and Unix sockets as Codex's (`.claude` no longer protected since the [scope reset](#scope-reset-steer-of-2026-11-27)), but for `.git`, writable since 2.439.0 except its hooks and configuration, as in Claude Code's sandbox (user decision, 2026-11-27; kept at the third steer of 2026-11-27 with what it leaves open in `SECURITY.md`, and no check after each command, which would catch three of its four routes).

### Hand-offs and going back (2026-11-07)

Built; moved to [DECISIONS.md](DECISIONS.md#hand-offs-and-going-back-2026-11-07) on 2026-11-27 for room: `Waiting for you` whenever the turn is with the user; going back reopens the choice that was offered there.

### RPC mode and off-device front ends (2026-11-09)

User decisions of 2026-11-09 to 2026-11-16, moved to [RPC.md](RPC.md#the-user-decisions-it-rests-on) on 2026-11-17 for room: RPC mode speaks ACP; approvals, questions and sign-in go over it, credentials never out; one core for the full screen and RPC mode; no listening port, server or daemon in the terminal binary; the dashboard (Flightdeck) in a repository of its own, local until the user asks, terminal-like, its overview showing running and waiting sessions first.

### Command sets' home and Scramjet's sunset (2026-11-09)

Built; moved to [DECISIONS.md](DECISIONS.md#command-sets-home-and-scramjets-sunset-2026-11-09) on 2026-11-27 for room: set files named `commands/<command>.md` and `agents/<agent>.md`; Mach 12 in its own repository; the `scramjet` set, its skill and the lint in this repository.

### Releases, updates and going public (2026-11-09)

Built; moved to [DECISIONS.md](DECISIONS.md#releases-updates-and-going-public-2026-11-09) on 2026-11-27 for room: releases for testing on every platform, only for a version the user asks for, public as alphas; `update` and `update self` as Scramjet's; "what's new" and `/changelog`.

### Scramjet 2 and a clean history (2026-11-10)

Built; moved to [DECISIONS.md](DECISIONS.md#scramjet-2-and-a-clean-history-2026-11-10) on 2026-11-27 for room: scramjet-rs becomes Scramjet 2 in a new public `LeanAndMean/scramjet`; versions 2.x.y; v2 owns its layout and formats (`scramjet`, `~/.config/scramjet`, `.scramjet/`); upgrading from Scramjet 1; the changelog; a history with nothing of the company in it.

### Leaving alpha (steer of 2026-11-25)

User decisions:

- **The next release, or the one after, leaves alpha,** once the user has signed off the new functionality; the user says which. Second steer of 2026-11-25: the next is one more alpha, for the user to try; the stable one follows their sign-off. Second steer of 2026-11-27: the next release, carrying the scope reset and what followed it, is again an alpha. Steer of 2026-11-30: the user signed it off; the release after item 127 (`LeanAndMean/scramjet#11`) is the stable one, made once the loop is confident in that fix. Released as v2.449.0 on 2026-11-30. Features nobody here can try for real (the API-key providers: no keys) ship saying so, and alpha users' tries show whether they work. The platform gate is met: macOS is used by several people (their reports led to fixes, such as the private package's releases building for macOS), the Raspberry Pi 5 has run the last several releases for one to two weeks, and three people use Windows daily. npm's packages are dropped as a requirement: the one-line installers and `scramjet update` serve every platform without npm's `sudo` and configuration trouble.
- **No freeze and no stabilisation stage:** features and designs keep evolving, through items the user agrees at a steer ([scope](#scope-reset-steer-of-2026-11-27)). What stable promises instead: a change to a setting, key id, file format or command-set format keeps reading the old form, or converts it, rather than refusing it, so that an update never breaks a user's files. Files carry no format version (third steer of 2026-12-02): formats grow by added keys, as Claude Code's and Codex's do; a version key comes only with the first change that cannot be additive, its absence meaning the form before it. Which looks and bottoms stay changes later on those terms, as the command tools' names do ([below](#command-tools-by-intent-handoff-and-get_command-third-steer-of-2026-11-27)).
- **One stream:** no alphas after the stable release, and no alpha or canary channel; releases are normal GitHub releases and `update self` takes the newest.
- **The product is Scramjet,** version 2, not branded "Scramjet 2": the README, guides, `--help`, the program's messages and release titles say Scramjet, naming Scramjet 1 only where telling them apart matters (upgrading, running both).
- **What the stable release needs, built ahead of other work:** a README aimed at new users (what it is and why, screenshots from `scripts/screens.py`, a short section per feature linking to its guide, saying up front that tool calls run without asking and without a sandbox by default and how to change that, a truthful status, written for someone who never used Scramjet 1); a getting-started guide (install, connecting a model by each path, a first task, steering, queueing, Escape and undo, resuming and branching, installing Mach 12 and running a workflow); a concepts page (commands, sets, agents, skills, next steps and their policies, autopilot, delegation) with a first command set as a tutorial; built-in API-key providers (Anthropic, OpenAI, OpenRouter, Google Gemini: the key entered in `/login`, the models from the provider's own list, so that a key needs no hand-written `models.json`; the first run's message says so); `SECURITY.md` (how to report, what the sandbox guarantees and what it does not) and a privacy note (what leaves the machine, checked in the code, and where data is kept and how to delete it); uninstalling and troubleshooting; the compatibility promise above; `release.yml` publishing a normal release titled without "(alpha)" from the stable tag, and "alpha" gone from the README and guides.
- **After it, as ordinary work:** the reference guides in short sections, tables and examples, with a settings reference; a short `--help` with the full one behind it.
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

- **Other harnesses' files, recognized but off by default:** a toggle each in `/settings`, its row saying what was found: Claude Code's skills, its commands (whose `!` lines run when typed), its instructions (`~/.claude/CLAUDE.md`, rules, `.claude/CLAUDE.md`, `@` imports), its agents, its enabled plugins, and its memory of the project (`~/.claude/projects/<project>/memory/MEMORY.md`, read only). Each command, skill and agent shows by its source's name. The first start that finds any says once where to turn them on; no import command. A project's `CLAUDE.md`, `CLAUDE.local.md`, `AGENTS.md` and `.agents/skills` load as before. The sandbox no longer keeps `.claude` read-only. Other harnesses' files when someone asks.
- **Memory:** today the agent reads past sessions (the prior-session fallback, and the `reading-past-sessions` skill describing Scramjet's and other harnesses' session formats). No memory the agent writes until a design is clearly worth its complexity. Other harnesses' memories are read through their toggle; the agent never changes them on its own, and when the user asks it to, only the sandbox's settings limit it.
- **Subagent worktrees** (`isolation: worktree`, item 77) stay as built (second steer of 2026-11-27).
- Built and moved to [DECISIONS.md](DECISIONS.md#scope-reset-removed-and-kept-steer-of-2026-11-27) for room: copying a selection as markdown (2.432.0), going back without a question (2.431.0), Escape before any reply (2.431.0).

### Command tools by intent: `handoff` and `get_command` (third steer of 2026-11-27)

Built (2.440.0–2.442.1); moved to [DECISIONS.md](DECISIONS.md#command-tools-by-intent-handoff-and-get_command-third-steer-of-2026-11-27) on 2026-11-28 for room: `handoff` ends the agent's part (status, summary, next steps), `get_command` prints a command's instructions for the running one; the old names stay accepted until agents use the new ones reliably.

### Quoting, editor keys and GPUs in the sandbox (second steer of 2026-11-28)

Agreed (user decisions):

- **Quote a selection into the prompt:** with text selected in the conversation, Ctrl+Q copies it (as a right click does, markdown included) and inserts it into the prompt at the cursor, each line prefixed `> ` (blank lines `>`, so a multi-line selection stays one CommonMark quote with its lists and code fences), then a blank line, with the cursor placed to reply; the selection clears. Without a selection it does nothing. Remappable as any action.
- **Ctrl+Z undoes and Ctrl+Y redoes on every platform**, as Windows editors do: suspend loses its default key on Linux, WSL and macOS (still remappable; Claude Code, Codex and Pi suspend on Ctrl+Z) (yank, first moved to Alt+Y, was dropped at the third steer of 2026-12-01: undo covers it). Ctrl+_ / Ctrl+Shift+-, Ctrl+- and Ctrl+/, and Ctrl+6 stay as further keys, named in no hint (Ctrl+- and Ctrl+/ arrive as themselves only under key reporting, and Ctrl+- not where the terminal zooms; steer of 2026-12-02). Ctrl+Shift+Z is not offered: without the kitty keyboard protocol it reaches the program as Ctrl+Z.
- **The sandbox reaches the GPUs:** its own `/dev` binds in whichever GPU devices exist, in both modes, with no setting; the sandbox contains files and the network, and the security notes say GPUs are reachable.
- **`scramjet update` with no installed packages** says how many command sets load from local directories and that it leaves them alone, rather than only the install hint.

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

**The dispatch tool and its file contract** (proposed at the second steer of 2026-11-23; deferred at the steer of 2026-11-24, above; nothing of it built). One agent hands batches of tasks to a runner outside the process, which runs them where and how it likes (ACP sessions on HPC nodes, a queue, anything), and reads their results from files, so it neither holds the children nor spends its context on them. Scramjet documents the contract (a user guide page, once built), so that any runner can serve it:

- **Where:** the user's settings name two directories, `"dispatch": {"inbox": "/gpfs/runner/inbox", "out": "/gpfs/runner/out"}`, which a session profile (`docs/RPC.md`, section 3) may also give; without them the tool is not offered. Plain files, so that they work across machines on a shared filesystem, where change notification does not.
- **Submitting:** a batch named NAME (letters, digits, `-` and `_`) is `<inbox>/NAME.jsonl`, one JSON object a line, each a task: Scramjet requires nothing of a line but that it is an object, and suggests `id` and `prompt`, with `profile` in a session profile's shape for a runner that drives `scramjet acp`. It is written under a name starting with `.` and renamed into place, so the runner never reads half a batch; an optional `<inbox>/NAME.why` (the agent's reason, plain text) is in place before it. The runner ignores names starting with `.`.
- **Status:** `<out>/NAME/status.json`, `{"state", "summary", "updatedAt", "counts"?}`, `state` one of `running`, `done`, `failed`, `refused` (the runner will not run it, with why) or `stopped` (stopped on the runner's side), `counts` `{total, done, failed}` while it runs. The runner writes it, also by a renamed temporary file, before it takes the batch out of the inbox, so a submitted batch is always in one place or the other. A NAME never runs twice at once: a batch whose NAME is queued or running is `refused`.
- **Results:** `<out>/NAME/results.jsonl`, a line a task (`id`, `state`, `summary`, and what the runner adds), and `<out>/NAME/log`, the runner's own words. No cancel in this first contract.

The tool, `dispatch`, offered to the main agent only (subagents stay read-only):

- `{tasks, name?, why?}` submits: `tasks` is a list of objects, or `file`, a JSONL file in the project the agent wrote, for batches too large to pass as arguments (tens of thousands of tasks are a script's output, not a model's). Every line is checked before anything is written; an empty batch, or a NAME already queued or with a status that is not finished, is refused without writing. Without `name`, NAME is the session's id and the call's, so it is known from the call alone.
- It then waits on the status: read every second, its `summary` and `counts` shown as the call's output so far, with no time limit (a batch may take hours). Escape stops the wait, never the batch: the result says it still runs and how to wait again. When the status is finished, the result is its `state` and `summary`, with the paths of `results.jsonl` and the log, which `read` and `grep` may read (the `out` directory is opened to them, read-only, as what Scramjet gives the agent to read is). Their contents stay out of the context until the agent reads them.
- `{wait: NAME}` only waits, and never writes to the inbox. A session that ended mid-call answers that call on its resume, as every interrupted call is answered (`answer_interrupted_calls`), but naming its batch and the `wait` to call, since the batch may be running: the agent waits again, and nothing is submitted twice. A NAME found in neither place was never taken by the runner, which the result says, leaving it to the agent to submit again.

**How it would be checked:** a small scripted runner in the tests (takes a batch, writes `running`, then results and `done`; refuses a NAME running) for submitting, waiting, Escape and a resume mid-wait; the rename order checked by a runner that lists the inbox in a loop and must never see a partial file.

**Open if it is built** (the recommendations of 2026-11-24, not decided): the names `dispatch`, `inbox` and `out` (whatever the runner already calls them); every NAME used once (no results overwritten while read, a resumed wait never mistaking a new run for its own); `file` in the first version, since tens of thousands of tasks cannot be a model's tool-call arguments.

### The sandbox screen (steer of 2026-11-24)

Built; moved out on 2026-11-27 for room, now in [SANDBOX.md](SANDBOX.md#the-sandbox-screen-steer-of-2026-11-24): `/sandbox` (`/permissions`) is the one place for the main agent's and subagents' sandbox, in plain questions; each choice means what it says, commands included; changes apply at once and are remembered per project, with a key to save them as the default; `/settings`' headings stand out.

### The draft and its undo (second steer of 2026-11-24)

Built; moved to [DECISIONS.md](DECISIONS.md#the-draft-and-its-undo-second-steer-of-2026-11-24) on 2026-11-27 for room: the unsent prompt is saved with its session; undo has a default key in Windows Terminal, Ctrl+Z on native Windows, several steps and redo.

### What the context holds, shown (2026-11-17)

Built; moved to [DECISIONS.md](DECISIONS.md#what-the-context-holds-shown-2026-11-17) on 2026-11-27 for room: `/context` as Claude Code's; `/system-prompt` shows the instructions as last sent; the README as a front page with the guides under `docs/guide/`.

### Selecting by page, /settings' headings and /resume (2026-11-18)

Built; moved to [DECISIONS.md](DECISIONS.md#selecting-by-page-settings-headings-and-resume-2026-11-18) on 2026-11-27 for room: Shift+PgUp/PgDn move a selection's end a page; `/settings` as one filterable list under headings; `/resume` opens fast; WSL interop stays open with the stores hidden.

### /clear (2026-11-19)

Built; moved to [DECISIONS.md](DECISIONS.md#clear-2026-11-19) on 2026-11-27 for room: `/clear` lands on the launch screen.

### Keys that work in every terminal (third steer of 2026-12-01)

Item 137 is redesigned. 2.458.0 hides, per terminal, the default keys that terminal keeps, which rests on recognizing the terminal from its variables (missed over ssh, in conhost, and when a terminal's settings were changed) and still leaves actions with no key that arrives. Instead:

- Every action has at least one default key that every supported terminal delivers, and hints name it; other keys stay as conveniences.
- Scramjet asks the terminal for full key reporting (the kitty protocol, falling back to xterm's modifyOtherKeys), as Scramjet 1 does, so modified keys such as Shift+Enter and Ctrl+Shift+P are told apart where the terminal supports it.
- A per-terminal table stays only where no single key can serve (image paste: Ctrl+V on a Mac, Alt+V in Windows Terminal), and for `/hotkeys`' note of why a key is kept. Keys the user set in `keybindings.json` are never hidden.
- Yank (`tui.editor.yank`, `tui.editor.yankPop`, Alt+Y) is dropped: undo and redo cover it (user).

Investigate first, change no default key before the user signs off: the user approves the exact key changes at a steer before they are built (user). Signed off at the fourth steer of 2026-12-01: the proposal in `docs/TASKS.md` (item 137), with Ctrl+S, and Tab during a turn when it completes nothing, queuing a follow-up, and Ctrl+L, the model list, counting as previous model's universal key.

### Transparent without overwhelming (fifth steer of 2026-12-01)

The user's principle for what the interface shows: be as transparent as possible about what the harness is doing, without overwhelming the user. What is shown, and when, follows what is useful to the user then, and a state that is nearly always the same shows only as its exception (a mark when auto-compaction is off, none while it is on). The footer is the example: the project's directory tells several Scramjets running side by side apart at a glance (the first message would not, and is long); the context's fill changes how the user drafts and acts, above all near the limit; the model and effort change with the work, so they always show; tokens per second is the one exception, short and useful for diagnosing and comparing providers. Taking any of them away harms the experience. The launch banner's lists of the context files (`CLAUDE.md`, `AGENTS.md`), command sets and skills by name build an understanding of what the harness loaded: a design does not trade that function for form (counts in place of names, cards that pass for the harness's own blocks). New interface is judged against this.

The launch banner (same steer): `header` stays the default with all it shows, and gains a trail under its name (since 2026-12-02; [THEMES.md](THEMES.md)).

### Publishing by the user's choice, for any set (second steer of 2026-12-02)

The user found no way to let Darkstar's commands create issues and comments without asking: `/settings` → Publishing listed a command only when its `allowed-tools` names the publication tool, as Scramjet 1 does, and Darkstar's name none. A set's designer cannot anticipate every use: the user decides what a command may do, and `allowed-tools` never limits which tools a command gets (`/settings` → Tools does). Agreed (item 139):

1. The user's publication setting applies to any top-level command, whether or not its `allowed-tools` names the tool; a set's `autonomy-defaults.yaml` may still suggest one.
2. `/settings` → Publishing lists every loaded set, with a row per publication tool (issues, pull requests, issue comments, pull request comments) covering all its commands (ask first, publish without asking, or as the set suggests), and each command's own setting within it, overriding the set's.
3. Each choice is for this project (the project's `.scramjet/autonomy.yaml`) or all projects, as Next steps' are. Publications without asking still go only to the project's own repository.

Third steer of 2026-12-02 (item 140): `allowed-tools` limits nothing in Scramjet 2, and narrow lists only make agents reach for `gh`, which no prompt guards, instead of the publication tools, which ask. A set's `autonomy-defaults.yaml` may suggest a publication setting for any of its own top-level commands, whatever their `allowed-tools`; `allowed-tools` is Claude Code's list of tools that run without asking. The order of 139 (the project's file first, and in each a command's own setting before its set's) is kept: the user tried 2.466.0's Publishing on 2026-12-03 and found it good.

### Packages from an archive file (third steer of 2026-12-03)

Users without access to a private package's GitHub repository (the private provider package's case) get its release from elsewhere, such as a file share. Until now Scramjet installed only from git or a local folder, so the package had its program install itself. Agreed (item 141):

1. `scramjet install FILE` takes a package archive (`.tar.gz` or `.zip`, holding the package's `models.json` and its programs), unpacks it into Scramjet's data folder, and installs it; `scramjet install URL` does the same for a public `https://` URL (a private repository's release assets need a token, so they are not this route). `scramjet remove` deletes what was unpacked.
2. Installing a newer archive of an installed package replaces it. A package of the same name installed from git (or another source) is replaced too, rather than refused with "remove it first".
3. Updating is installing the newer file; `scramjet update` downloads again only a package installed from a URL.
4. The private package ships such an archive per platform and its README says `scramjet install FILE`; its own `install` command can then go (that repository's loop owns it).

Item 142, after the release that holds 141: a model that reasons but takes no effort setting (the proxy's Ergo) gets a form of its own in Scramjet, where today `reasoning: true` with no levels means "any level" (`src/agent/providers.rs`), and the catalog reader handles an empty effort list (`src/agent/catalog.rs`).

### Old tool names, the model list's order and others' files (steer of 2026-12-04)

Agreed:

1. **Item 143, the old tool names go.** `report_scramjet_command_status`, `suggest_scramjet_next_steps` and `delegate`, which item 120 kept accepted beside `handoff` and `get_command`, are no longer offered or accepted as tools: from 2026-11-30 to 2026-12-04 about 340 sessions in 9 projects (Opus, Sonnet, GPT-6.2-astra, Ergo) called the new names, and only two processes started before 2.440.0 the old ones. What reads them where they are history stays: the lint's warning on command files naming them, and the prior-session hint for journals written with them. `delegate-only: true` in a command's frontmatter is a key, not the tool, and stays read.
2. **Item 144, `/model`'s all-models list sorted** (`LeanAndMean/scramjet#20`): within each provider the model IDs are listed A to Z, ignoring case; the current model's provider stays first and the other providers keep their order; the scoped list and Ctrl+P keep theirs. Written by the loop, not taken from the issue's diff.
3. **Item 145, another user's files narrowed** (b000687, 0.99.0): a file or directory another user owns is still left out above the project and where the project's directory is writable by others (`/tmp`), but within a project the user chose it loads, so a colleague's shared project keeps its `CLAUDE.md`, commands and agents. The loop decides the details, each a `Choice:`.
4. Kept: 63cb8f6's question before a write a symlink leads out of the project (only under `--ask`, making that check say what it does) and 19a1967's project agents' approval the model cannot skip (it serves the user's default). A project's `autonomy.yaml` may loosen the user's edges, as in Scramjet 1: it is the repository's own workflow; not built.

### The looks kept, and the defaults made clear (fourth steer of 2026-12-04)

Agreed, after the user tried 2.476.0's build and found the looks after their models (2.472.0–2.476.0) bland and little changed:

1. **Items 83 and 86 settled:** every look, bottom and banner stays, under its name today, for now: nothing dropped or renamed (the names are neutral by the trademark research, [THEMES.md](THEMES.md)). The five after their models stay as the pass left them: no color given back, no calls folded as their models' main views fold them.
2. **No other look in Flightdeck for the time being:** its page keeps drawing `tinted` (and `panels`), any other look as `tinted`, as it does since its steer of 2026-11-30.
3. **Item 146, the defaults made clear:** a user who tries other looks should not lose track of the recommended one. Where the look, bottom and banner are chosen (`/settings`' rows and their descriptions, which list the choices naming none the default today, `src/agent_cli/settings.rs`), and the theme where it has one, the default is marked as the one recommended, so the user can go back to it; the guides say it too. The loop decides the details, each a `Choice:`.

### Polishing the interface (fifth steer of 2026-12-04)

The user asked which parts of the interface could still be improved; of the loop's list (screens of `tinted` with `bar` in a scripted session), they agreed to these, in the order the loop sees best:

1. **Item 147, the approval as a dialog:** under `--ask`, a call that needs approval opens the select dialog a question uses (`Allow bash: seq 1 30 | sed …`, then allow once, allow all until exit, deny), y, n and a still answering it; once answered, the call's card shows only a quiet outcome ("allowed all until exit"), where today the raw `Allow? [y/N, a = allow all until exit]` prompt and its answer are printed inside the card, off its fill. A card waiting on the approval no longer shows empty while the question is elsewhere.
2. **Item 148, errors that say where they came from, without hiding anything.** The user's rules (from fighting a model over it in Scramjet 1): an error that hides too much is useless, as the user cannot tell what went wrong, whether it is the provider or Scramjet, whether it was retried or whether the errors differed, nor report it where it belongs; one that shows a wall of detail hides the problem. Scramjet 2's errors are about right today and are said at each occurrence: keep that. (b) The error line names the provider and model that answered. (a) Where the body is a provider's standard error shape (`{"error":{"message":…,"type":…}}`, Anthropic's, OpenAI's), the message and its type show in place of the JSON (`HTTP 503 Service Unavailable: The service is busy. (overloaded_error)`); a field not recognized stays, as JSON, a body of any other shape shows raw as now, and nothing is ever replaced by "unknown". A copy, and Ctrl+O, still give the whole original body, for the user to paste into a report.
3. **Item 149, subagent cards** brought up to the default look's polish and easier to understand (they render as Scramjet 1's tool did, `src/agent_cli/children.rs`, naming the agent three times, the task and the model twice, `[Effort:medium]`, `(user)`, `⏳`, `(running...)`, `R12k`): one heading, the agent's name as its title and its model and effort at the right, muted, with the running time as other calls have it; the task once, under it; the child's calls drawn as the look draws calls (glyph, name, arguments), indented, the latest few, then its reply; usage in words (`3 turns · 3.3k in · 930 out · 12k cached`, and the cost where known); parallel tasks a row each (glyph, name, short task, time or state) while they run, expanding to the full form; a chain's steps numbered; a failure in the error color under the task, "Before it failed:" for what came before. Reworked at the sixth steer (item 152, below): the rows while parallel tasks run hid their calls.
4. **Item 150, the working animation:** a new setting, in `/settings`, of several animations for the status row's spinner, for ideation: `braille` (today's, the default), `contrail` (a short `━━▶` in the banner's trail gradient, moving or pulsing), `pulse` (a dot fading between muted and accent), `shimmer` (a highlight sweeping across the status text, near Codex's), `scan` (a small bar sweeping back and forth) and `still` (a static mark, for no motion). Not Claude Code's or Gemini CLI's animations. The user sees each run while choosing, before leaving `/settings`. The loop decides the details, each a `Choice:`. Changed at the sixth steer (item 153, below): contrail, pulse, scan and still go, six others come.
5. **Item 151, an Appearance submenu:** Theme, Look, Bottom, Banner and the animation on a page of their own in `/settings`, which shows the theme editor's sample session (`sample()`, `src/agent_cli/theme_editor.rs`) in the conversation's place and redraws it, with the bottom, as the selection moves (built as a value changes, Enter or ←→; kept at the sixth steer), so a user with no session on screen sees each in context; the defaults marked (146). The settings' names (`theme`, `look`, `bottom`, `banner`) stay.
6. With 146: `/settings`' hint row says `Enter or ←→ change`, not `Enter change · ←→ change`.

Kept or dropped: a code block's fences stay shown, with the language after the opening one (every language alike, as Scramjet 1's; the user likes seeing the language); the status row's text (it says `(Esc to interrupt)` while working, the hint giving way to `Esc to go back` while scrolled); the startup banner's listing (a matter of style, not polish); the `bar` footer's right-aligned second row (its designed wrap below about 140 columns); body text's contrast (users make their own themes).

### Subagent cards that show their calls, and six animations (sixth steer of 2026-12-04)

After trying 2.482.0's cards on scripted chain and parallel calls, agreed in this order:

1. **Item 152, subagent cards that show what the children do.** The user watches a subagent's tool calls as they happen, to interrupt one doing something they don't like; thinking and texts other than the final reply matter less (Ctrl+O shows them). 2.481.0 hid a running parallel call's calls behind a row per task, listed a chain's steps only once each started, and set children apart only by a small row at the body's indent, where Scramjet 1's `─── name` rule delimited them better. Now:
   - Each child among several has a heading in the card's own form, inset one column, a smaller version of the card's heading rather than a nested card (nested boxes and fills crowd the card): ` ─ ✓ 1. scout ──── gpt-6-luna · medium · 2.1s`, its glyph, a chain's step number, the agent, then muted at the right its model, effort and time; under it the task at two columns, the calls at four, then the reply once the child ended.
   - While children run, each shows its task's first line and its latest calls live (three each among several, five for one subagent), the running call with its own time, in place of 2.481.0's rows per task; thinking and texts between calls only under Ctrl+O.
   - Every chain step and every parallel task is listed from the call's start, from its arguments, a step not yet started marked `·` and `waiting`, its details filled in as it runs.
   - The loop decides the details, each a `Choice:` (such as the rule ending one column in from the right too, and the form in looks whose call heading is not a rule: classic's `● name(…)`, outline, panels).
2. **Item 153, the animations:** `contrail` (tacky), `pulse` (too subtle), `scan` (tacky) and `still` go; `shimmer` stays without its static accent mark, its subtle color shift kept; `braille` stays the default until there is something better. Six more, each in the status row's room (its mark's cell and the space after it, or the text's own cells), implying motion with foreground and background colors, braille dots or ANSI attributes:
   - `orbit` (the user's idea): laps of a racetrack. A braille dot with a short tail turns up through the mark's cell and runs into the text as a highlight with a bright head and a tail fading behind it (showing its direction, where shimmer's is even), through what the agent does; it turns down through a braille cell in the space after it and runs back to the start, the return lap possibly glinting in the text's color rather than the accent.
   - `drop`: a dot falls down the mark's braille cell (`⠁⠂⠄⡀`), splashes (`⣀`), and a ripple of brightness spreads out through the text, fading with distance, then rests.
   - `tide`: a faint accent tint fills the background behind what the agent does from the left, its edge blended, then drains; the text does not move. It needs exact colors; a palette theme draws braille.
   - `trace`: a small heartbeat line in two braille cells scrolling, its newest column bright, older ones fading, as if drawn as one watches.
   - `sand`: grains fall one at a time down the mark's braille cell and pile up (`⡀ ⣀ ⣄ ⣤ … ⣿`); full, it empties from the top and the text glows once.
   - `typing`: a reverse-video caret walks through what the agent does, each letter lit in the accent as it passes and fading back; at the end it blinks twice and goes back to the start. Reverse video works in every terminal.
   While a request waits to be retried, each moves in the warning color alone. The loop decides the details, each a `Choice:`.

### The animations' room, and a running subagent's time (steer of 2026-12-05)

After trying 2.484.0's animations, agreed in this order:

1. **Item 154, the animations' room:** every animation keeps the text where braille's is, after the mark's cell and its space: shimmer, tide and typing leave those two cells blank rather than starting the text at the row's first column. `orbit`'s left turn takes one cell, the space just before the text, mirroring its right turn in the space just after it (the first column blank), where it climbed through two. `shimmer` is too subtle: make it plainly visible (a wider highlight, more of it at the accent); the loop decides how, each a `Choice:`. The removed names (`contrail`, `pulse`, `scan`, `still`) are no longer read as braille: only the user had tried them and their settings name `braille`, so an old name is an unknown value like any other.
2. **Item 155, a running subagent's time:** a running child's heading shows its time live, refreshed with the running call's clock, rather than only once it ended.

Kept: a running child's latest text stays under Ctrl+O until it ends. A child's text reaches the parent only per completed response, so a text shown while it runs is one between calls, never a reply in progress; streaming a child's reply as it comes is not agreed.

### Orbit the default animation (steer of 2026-12-07)

**Item 157:** `orbit` becomes the default working animation and the one `/settings` recommends, in place of `braille` (which stayed the default "until there is something better", item 153). It draws with every theme, palette ones included. A setting that names an animation keeps it; the user's own already names `orbit`. `braille` stays, under its name.

### Other tools' workflows as command sets (steer of 2026-12-07)

The user's claim to demonstrate: a command set, with commands and next steps as a directed graph, reproduces the workflows other tools program, because an agent can do much of what they make deterministic in code. Agreed: build it with **today's features only** and see what holds; where a shortcoming shows, record it and recommend `/darkstar:steer`, which decides what addressing it looks like. No harness feature is built for it unasked.

- **First: GSD** (item 156). Adapt the current GSD Core (`open-gsd/gsd-core`, the v1 line; the original `gsd-build/get-shit-done` is archived) as a distilled set: its core loop (new project, discuss, plan, execute, verify with gap closure, progress and next, pause and resume) first, then its autonomous mode as `chain` edges under autopilot. Not its 72 commands, 65 agent files, 43k-line Node CLI or two dozen hooks. The prompts are written anew by the model the main agent runs, informed by the originals and crediting them (MIT); nothing is copied wholesale.
- **Where it lives:** a new repository under `~/repos/`, developed as Mach 12 is, with a `CLAUDE.md` of its own; no remote or push without the user's ask. Its name and publishing are the user's (decided at the second steer of 2026-12-09, below).
- **What the survey of 2026-12-07 found** (the 11 repositories cloned shallow into `/tmp` and loaded with `--plugin-dir` into 2.484.0, no model; deleted after). Loaded as they are: Superpowers (15 skills), GSD Core (all 72 commands, as `/gsd-core:gsd:…`), Compound Engineering (39), BMAD (about 30), OpenSpec (13, needing its CLI), mattpocock/skills (about 40), Ralph (2). Loaded empty: Spec Kit (its command templates have `handoffs:`, the twin of `next`, and its YAML workflows are gates between commands), gstack, Archon (a YAML graph engine), CCPM. Loading is not working: none was run with a model, and GSD's `Agent`, `AskUserQuestion` and `Skill()` calls and `@~/.claude/…` paths mean nothing here. GSD's hooks are mostly advisory (a workflow guard "advises, not blocks"), so command text can stand in for them.
- **What today's features give:** `closed` and `forced` next steps are checked in code (`status.rs`'s `allowed`: a step outside the candidates is rejected); `chain` edges run without the list, and a self-edge works (Darkstar's `develop → develop`); `get_command` brings a helper command's instructions in (`user-invocable: false`); `subagent` runs in parallel, with `isolation: worktree` and `sandbox.subagents` `workspace-write` for writers; `-p` has `--max-turns` and `--max-budget-usd`.
- **What it does not give, found in the code and expected to show:** (1) `fresh_session` is chosen by the agent at each hand-off, and `next` candidates carry only a name and a hint, so GSD's clean context per unit is requested in the command's text, not enforced; (2) nothing in the harness ends a loop on a check or caps its iterations (`/goal` asks the model, `/loop` is time-based), and no chain-depth limit was found, so a loop's exit is the agent omitting its next steps; (3) a set has no variable for its own directory (`${CLAUDE_PLUGIN_ROOT}` is for Claude plugin commands), so bundled workflow text goes in helper commands and templates or scripts are scaffolded into the project by a setup command, as GSD's, Spec Kit's and OpenSpec's installers do; (4) hooks are not read (they come with item 161, steer of 2026-12-10). The demonstration claims the same workflows, not the same guarantees, until the user agrees otherwise. What addressing (1) to (3) could look like is not agreed: a declared `fresh` on a next-step candidate, an iteration cap or an exit check per edge, a set-root variable.
- **What GSD's tries showed, and the answer (second steer of 2026-12-07):** the text held fresh sessions, and no loop failed to end; what broke was a model leaving `recommended_next_step` out of a lone step under autopilot (claude-haiku-5-5 only), a deliberate stop printing the same warning, and a planner searching `/` for a template the set does not ship. These are fixed in the set, not the harness, since changing the harness for them would say such workflows need it: a helper command got just before each hand-off holds the continue-or-stop decision, a stop hands off with no next steps and names in its summary what resolves it, and the set's shapes live in its helper commands (or a setup command scaffolds them). (1) to (3) and `-p` chaining stay unbuilt; a harness change comes back to a steer only if the set's fix fails when tried.
- **Writing subagents are the set's requirement, not something it works around** (steer of 2026-12-08): the user turns on `sandbox.subagents.mode: workspace-write` when using GSD, as the set's README says. `execute-phase` checks first and, when executors cannot write, stops and names the setting rather than running the plans in the main session (which loses the clean context per plan without a word); the verifier writes its own `NN-VERIFICATION.md`, as in GSD. The read-only default stays the harness's (Execution and authority): a set does not grant its agents writing.
- **Archon's `build-feature` graph held** (third steer of 2026-12-08): plan, a test-decided loop in fresh sessions, the iteration limit's stop, a person's approval or rejection, and the push all held under `/autopilot on` with no harness change (`3df728f` in `~/repos/workflows`). The exit check held because the text makes the test command's exit status the only thing that decides; nothing enforces it, so the claim stays the same workflows, not the same guarantees. The plan had to write the request's tests first, since a loop ending on the first pass ends with steps left otherwise.
- **Next: the survey's other candidates, as many as the loop judges will work** (third steer of 2026-12-08, the user: "attempt to build the ones that you think will work, and let's find out whether you can"): Superpowers' chain (prose hops made `next` edges), Spec Kit's workflows, Compound Engineering, OpenSpec, BMAD, in that order unless one looks unlikely to work, each as a set beside `gsd/` and `archon/`, on today's features, tried as GSD and Archon were. One judged not to work is skipped with its reason recorded; what a try shows the harness lacks comes back to a steer as before. Taskmaster (an MCP server) needs no port.
- **The sets' names** (steer of 2026-12-09): what these sets are to demonstrate, when the user publishes them, is that a new workflow can be built and tried as a command set without writing a harness for it; that is this demonstration's aim, not a design goal of the harness. So the sets keep their originals' names and command names (`gsd`, `archon`, `superpowers`, `speckit`, `ce`, `opsx`), which show which workflow each reproduces, and each says it is an unofficial Scramjet adaptation, crediting the original's license and author and saying it is not affiliated with or endorsed by them (Spec Kit credited as GitHub's, never with GitHub's name or logo as the set's). `agile` keeps its own name: BMad's trademark notice forbids its name. Accepted: no trademark registry was searched (the six originals have no trademark file; MIT grants no trademark rights), and `superpowers`' plugin name clashes with the original's in Claude Code when both are installed. The sets are demonstrations to make that point, not maintained long term: their choices are the loop's, accepted as tried and checked (the user, same steer).
- **Published as `LeanAndMean/scramjet-workflows`** (second steer of 2026-12-09): public, one repository holding all seven sets, installed together with `scramjet install git:github.com/LeanAndMean/scramjet-workflows`, tagged `v0.1.0` with no GitHub release; its README says the sets are demonstrations, not maintained long term. What addressing the gaps (1) to (3) and `-p` chaining could look like is deferred to a later steer.

### More harnesses' sessions, and orbit first (third steer of 2026-12-09)

1. **Item 158, more harnesses' sessions:** the built-in `reading-past-sessions` skill (item 57) also covers GitHub Copilot (its chat in VS Code, and Copilot CLI), Cursor (its IDE and the `cursor-agent` CLI) and Gemini CLI, so a user coming from them can have the agent read their history (asked by the user while announcing `scramjet-workflows`). VS Code's Copilot chat is checked against this machine's files, key names and line types only, no content, as Claude Code's and Codex's were: on Windows `%APPDATA%\Code\User\workspaceStorage\<hash>\chatSessions\` (`.json`, and `.jsonl` in newer versions), each workspace's `workspace.json` naming its folder; a WSL workspace's chats are on the Windows side (`~/.vscode-server` holds none). Copilot CLI (installed here, no sessions yet), Cursor and Gemini CLI (installed on neither side) come from their fetched documentation, dated, said to be unverified, telling the agent to look at a file first, as OpenCode's, Cline's and Posit Assistant's are. No installs, sign-ins or live requests for it. The always-sent directive and `docs/guide/command-sets.md`, which name the harnesses, follow.
2. **Item 159, orbit first:** the animations are listed with the default first, as the looks, bottoms and banners are: `orbit`, then the rest in their order (`braille`, `shimmer`, `drop`, `tide`, `trace`, `sand`, `typing`), in `/settings`, its cycle and the guides. A setting names its animation, so none changes. This replaces 2.487.0's choice to keep braille first, which had no reason but the smaller change.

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
