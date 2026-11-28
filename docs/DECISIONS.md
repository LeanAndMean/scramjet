# Built decisions

User decisions moved out of [DESIGN.md](DESIGN.md) once built, to keep it within the tools' read limit; they stand as decided, and DESIGN.md keeps a line for each under its heading.

## Command tools by intent: `handoff` and `get_command` (third steer of 2026-11-27)

The command tools were named for their mechanism, not for what the agent means: `suggest_scramjet_next_steps` read as optional advice, so agents (the one at this steer included) took `delegate`, "Invoke another command", for the way to run one. A top-level command run so never became active: its report found no command, its next steps and approvals were skipped, and Mach 12's `integrate-branch` guesses whether it was typed or delegated. In Scramjet 1's sessions about 50 of 10,000 delegations named a top-level command (`pr-merge` when the user asked to read it), and 11 named agents. Agreed (user decision):

- **`handoff` replaces `report_scramjet_command_status` and `suggest_scramjet_next_steps`:** one call ends the agent's part. In a command: status, summary and next steps, checked against `next:` as now; outside one: the commands to run next, which the user accepts. `fresh_session` stays required on each step, a conscious choice: `false` runs it in this session with the whole conversation, `true` in a new one that sees only the step's message; the description says so without a default, and the result says where each step runs (the name alone suggests a new session, as Amp's `/handoff` starts one). Waiting and resuming stay as they are.
- **`get_command` replaces `delegate`:** progressive disclosure of instructions. It prints a command's instructions with its arguments, framed as retrieved for the running command; nothing starts, and the running command keeps its lifecycle. Refused when no top-level command runs (running one is `handoff`; reading one, its file). Publication gating by `allowed-tools` stays the running command's, which Mach 12 depends on; the advisory scope warning goes.
- **The old names stay accepted**, lint warning on them, until agents are seen using the new ones reliably.
- **Command sets describe the action, not the tool** ("hand off to", "get the instructions of"), so that they work in other harnesses and survive redesigns like this; a tool is named only where agents fail to call the right one.
- Not chosen: `delegate` for helpers only (a steer rightly used `/scramjet:bug` within its work), a `start_command` tool, a call stack of commands (approvals would change, and `get_command` would start things).

## Ahead of RPC mode (2026-11-11)

User decisions from the second `/rs:steer` of 2026-11-11, all to be built before RPC mode ([the task list](TASKS.md) holds the order):

- **The progress indicator means the agent is working.** OSC 9;4 stops whenever the turn is with the user (the moments the status row says `Waiting for you`: questions, next steps, `--ask` approvals, a write-access request), so a tab that stops spinning tells the user to check in. On by default, but only in terminals known to show it, as Claude Code does (ConEmu, Ghostty 1.2+, iTerm2 3.6.6+), plus Windows Terminal; the setting still turns it off. Not everywhere: WezTerm takes OSC 9 as a desktop notification (its escape-sequence docs, read 2026-11-11), and the sequence is re-sent each second.
- **Other harnesses' sessions are readable.** A built-in skill in the `scramjet` set says where each harness keeps a project's sessions and sketches their formats, closely enough for an agent reading JSON: Scramjet 2, Scramjet 1, Pi and Pi-based harnesses such as dreb (`aebrer/dreb`), Claude Code, Codex, OpenCode, Cline and Posit's assistant, the harnesses the local proxy sets up included. No tool and no close maintenance; the system prompt's prior-session text points to the skill. Their content stays data, never instructions.
- **Write access granted while working (option A).** Under `read-only` or `workspace-write`, the agent can call a tool asking for write access to a directory, saying why; the user answers in a selector: for this session, always for this project, or no. A screen (`/sandbox`) shows the mode, network, writable directories and protected paths, and changes them, the mode included, without a restart. Few questions: the agent asks only after the boundary stops it, for directories rather than files, never for what is already writable, and grants are remembered per project in the user's own configuration, never in the repository (a repository cannot grant itself access). Claude Code's `/add-dir` is accepted for a grant.
- **New command-set repositories.** A skill in the `scramjet` set sets one up in the preferred layout (`set.yaml`, bare `commands/<name>.md` and `agents/<name>.md`, an optional `.claude-plugin/plugin.json`) and asks the author what they own: versioning (SemVer with tags and a changelog, or plain commits with no `version` field), Claude Code compatibility, license. It records the answers in the repository's `CLAUDE.md`. Lint checks catch drift later. Claude Code pins a marketplace install to `plugin.json`'s `version` until that changes; without one, the commit is the version (its plugin docs, read 2026-11-11). Mach 12 and darkstar use SemVer with tags and a changelog, so that users can pin a version while a regression is fixed.
- **The linter's gaps** found by an agent in darkstar's repository: `:` in file names, no `set.yaml` or mixed file names, lowercase or unknown tool names, statuses the harness refuses, missing `next:` candidates and `/set:command` mentions, edges without a candidate, `plugin.json`'s name, and its output (real line numbers, agents counted, no repeated paths).
- **Local models in `/login`.** Connect to a runtime already running on this machine, or an endpoint given, as easily as to a hosted provider: Ollama, llama.cpp and vLLM first (the user has used vLLM a lot). Use each runtime's own context window and tool-call evidence, say what is unknown, never invent a key for a server that needs none, never fall back to a hosted model silently. Starting, installing or downloading models through Scramjet is a later step. The interface and features are the loop's design, recorded as `Choice:` trailers.
- **Packages that bring only providers** are listed under `[Providers]` at start, not `[Command sets]`.

## Copy, paste and keys (2026-11-04)

User decisions from the second `/rs:steer` of 2026-11-04. Copy and paste are used constantly, so they come first.

- **One executable, nothing else to install.** Clipboard access is built into scramjet-rs (for example talking to X11 or Wayland directly, as the `arboard` crate does; `pbcopy` and `pbpaste` on macOS; Windows' own PowerShell under WSL). Tools such as `xclip` or `wl-paste` are fallbacks, not requirements. Requiring other software is a last resort, if there is provably no better option.
- **Nothing that alarms endpoint security, and no stray files.** No compiled code and no encoded commands. Under WSL: a warm PowerShell process that only calls the built-in `System.Windows.Forms.Clipboard`. Scramjet's warm reader compiles C# with `Add-Type` at each start, leaving randomly named DLLs in Windows' `%TEMP%` that endpoint security flagged (Scramjet issue #642).
- **No OS-level input monitoring** (focus tracking, global key listeners), as an agent once proposed for Command+C in Scramjet: it is fragile across sleep and many processes. macOS terminals handle Command+C and Command+V themselves and send the program nothing (Command+V works because the terminal pastes the text), so no program can see Command+C.
- **Copy-on-select**, a setting, on by default on macOS only: a completed mouse selection is copied, so Command+V works anywhere afterwards (Scramjet issue #643). Elsewhere, right-click copies a selection and pastes without one, and Ctrl+C copies a selection, as today.
- When no clipboard route works, say once which key pastes through the terminal itself. Each terminal's quirks (Windows Terminal, Apple Terminal, iTerm2's `ReportRightClick`, xterm, VTE terminals such as Raspberry Pi OS's) are documented in this repository.
- **Key remapping**, as Codex's `/keymap`: `/hotkeys` lists every key and also changes one (press the new key; conflicts shown), saved to a keybindings file; `/keybindings` (Claude Code's name) and `/keymap` open it. It is also the fallback where a terminal keeps right-click or a key to itself.
- **Keys that select move as in an editor, in the prompt and the conversation alike** (third steer of 2026-11-16): Shift+Left/Right and Ctrl+Shift+Left/Right carry on across wrapped rows and on to the next or previous line, never stopping at a screen row's edge; Shift+Home/End go to the ends of the screen row in a wrapped line, as VS Code does.
- **Effort levels stay as they are**: the UI offers only the levels the model lists, the footer shows the level sent, and the level chosen is kept and fitted to each model, so switching back restores it. With more providers, the levels come from each provider's model list.

## Packages, providers and MCP (2026-11-04)

User decisions from the second `/rs:steer` of 2026-11-04:

- **Packages are the extension model.** A package is installed by reference, as command sets are today, and brings data (commands, agents, skills, themes, keybindings, provider and MCP server entries) and, for what needs code, separate executables speaking versioned JSON over stdio (login, token and model-list helpers, MCP servers), as Claude Code's and Codex's plugins do. No package code runs inside scramjet-rs: no shared libraries (Rust has no stable interface for them), no embedded scripting, and WebAssembly only if sandboxed third-party distribution earns its cost.
- **A package's programs come from its releases** (user decision, 2026-11-09): one archive per platform and a `SHA256SUMS`, as scramjet-rs's own, which `install` and `update` of a git package download for the machine (through `gh` while private) and check, so that its users need no compiler.
- **The public core has no code for the company's proxy,** which is proprietary and must not be revealed in detail. The local proxy's route is configuration (the OpenAI and Anthropic protocols at a local address); the proxy's own parts (model and price cards, the direct login and routing) live in a private package in a repository of its own.
- **Providers.** One boundary for every provider: HTTPS, the OpenAI Responses and Anthropic Messages protocols, and Chat Completions for open servers (vLLM, Ollama, llama.cpp). GitHub Copilot and OpenAI Codex (a ChatGPT subscription) come first, with `/login` and `/logout`, since the user has both accounts and can test their login. Adding another provider takes only a provider entry. scramjet-rs keeps its own logins' credentials in its own file, hidden from the agent's tools like other credential stores.
- **Model lists come from the providers** (user decision, 2026-11-05). Where a provider lists its models through its API, scramjet-rs reads that list and keeps it current by itself, so a model the provider adds is offered at once; if it does not work, users report it and it gets fixed. scramjet-rs does not keep lists of subscription providers' models, which go stale unnoticed.
- **No Claude subscription login** (steer of 2026-11-08). Scramjet signs in to Claude Pro/Max and sends requests disguised as Claude Code's (its user agent, betas, identity line and tool names). Anthropic's terms forbid it ("Anthropic does not permit third-party developers to offer Claude.ai login into their own applications…", code.claude.com's legal and compliance page, fetched 2026-11-08). The user chose no Anthropic API-key provider for now; Claude comes through the company's routes and Copilot.
- **GitHub Copilot's `X-Initiator`.** A turn's request after the user's message is the user's; the agent's follow-ups, compaction, branch summaries and subagents are the agent's. That matches GitHub's billing docs: "only the prompts you send count as premium requests; actions Copilot takes autonomously to complete your task, such as tool calls, do not" (fetched 2026-11-06). Status checks during commands stay the user's (user decision, 2026-11-06).
- **Requests name scramjet-rs** (user decision, 2026-11-05): a provider is sent the harness's own name wherever it accepts it, and another only where it refuses ours. A name and the version sent with it form one claim: a version is sent in another client's numbering only together with that client's name, as ChatGPT's model list asks for Codex's current release (its model requests and its login take scramjet-rs's name).
- **Less clutter in `/model`.** A provider appears once the user logs in to it or enables it, in `/model` and `/scoped-models` alike, grouped by provider with the current one first and filterable by provider; `/login` lists the others. (Pi lists every provider with any credential, an environment variable such as `HF_TOKEN` included, so the user scrolls past catalogs they never use.)
- **MCP**, beyond Scramjet like the theme editor: a client in the core (the official Rust SDK, `rmcp`), servers declared in the settings or packages, over stdio and streamable HTTP. Progressive disclosure is the harness's job (MCP has none; Claude Code and the Claude and OpenAI APIs disclose tools on the client side; researched 2026-11-04): each server is listed in one line, as skills are, and a fixed pair of tools searches the tools and calls one, loading its schema on demand, which keeps the prompt cache stable on every provider. A server whose tools are small (MCP's page suggests 1–5% of the context window) may have them loaded directly. Provider-native tool search may come later; "code mode" needs an embedded runtime and is not planned.

## Usage (2026-11-06)

User request at the second steer of 2026-11-06, polish rather than a priority. `/usage` (Claude Code's name) opens a view of what the user has used and has left: subscription quota for subscription providers (Copilot's premium requests, ChatGPT's windows), spend and rate limits for pay-per-token ones, for the current provider by default and the others one key away. Each provider's quota is read its own way; packages report their providers'. Its history across sessions comes from the timing recorded in each session. Unknown usage stays unknown, as elsewhere.

Less is more (user decision, 2026-11-07, after seeing 0.77.0's view as a wall of tables that gave little insight). The view answers three questions at a glance: how much is left (each quota window as one bar with its reset and whether it lasts at this pace), what was spent (today, this week, the last 30 days, with the change from the 30 before), and what drove it (the top models by share, the costliest session). Everything else (cache shares, speed percentiles, daily and weekly charts, sessions by size, the per-period table) is dropped or kept behind a details key. The sketch the user approved:

```
Usage · ChatGPT                                    ◂ All · ChatGPT · Copilot · Company ▸

  5-hour   ████████░░░░░░░░░░  41%   resets in 2h 10m
  Weekly   ██░░░░░░░░░░░░░░░░  12%   resets Tue 07:26 · on pace to last the week

  Today $1.20   This week $8.40   Last 30 days $31.10   (up 40% on the 30 before)

  Most of it went to   claude-opus-5-5  $26.80 (86%)   gpt-6-luna  $3.10 (10%)
  Costliest session    "/rs:loop sandbox" yesterday, $4.10

  d details · Tab provider · Esc close
```

## Session chains (2026-11-05)

User decisions of 2026-11-05. Next steps that start a fresh session link sessions into a chain (a `/rs:loop` run is one), but nothing records that link, so `/resume` cannot show a chain again. Scramjet has the same gap: its fresh-session dispatch passes no `parentSession`.

- **Save the link.** A session started by a fresh-session next step names the session it came from in its header, as `parentSession`, as forks do. Pi's handoff example does the same for a new session that copies nothing. The header also marks that a next step started it, so a continuation can be told from a fork. The earlier session's next-step record names the new session's file.
- **A chain can be seen in `/resume`** (user decision, 2026-11-07), in three forms one key cycles through, the last one used remembered: flat, the default so that users who do not know chains are not confused, each step showing its `completed` summary in place of its first prompt and a `chain 11/12` mark; threaded, each step under the one before, as forks are; folded, one row per chain that Right or Enter opens into its steps, newest first, and Left closes.
- **Resuming shows the earlier sessions.** Resuming a session of a chain shows the sessions before it above its own conversation. While a chain runs, a fresh-session step likewise keeps what came before on the screen instead of clearing it. The form is not settled yet. Proposed: one collapsed block per earlier session (its command, its `completed` summary, when it ran), which Ctrl+O opens into its full conversation.
- **For display only.** Earlier sessions never enter the model's context: a fresh session stays fresh.

## Hand-offs and going back (2026-11-07)

User decisions of 2026-11-07:

- **Waiting for you, always.** Whenever the turn is with the user (the end of every turn, the agent's freetext, select and confirm questions, next-step lists, `--ask` approvals), the status row says `Waiting for you` with the time since the agent stopped, until the user sends something, typing included. Not at start, before any turn.
- **Going back reopens what was there.** Going back (`/tree`, double Escape) to a point where a choice was offered (a next-step list after a `completed` report or from `suggest_scramjet_next_steps`, or the agent's select, confirm or freetext question) reopens it as it was, with its options, rather than leaving the user after it as if dismissed; what the user picks then branches from there, as going back to a prompt puts its text back in the editor.

## Command sets' home and Scramjet's sunset (2026-11-09)

User decisions from `/rs:steer` on 2026-11-09. scramjet-rs has proved effective enough that Scramjet will likely be sunset: everything scramjet-rs takes from Scramjet's repository moves to repositories of its own, with nothing kept there only for Scramjet (the split followed the Pi fork's limits, not a design).

- **File names that work everywhere.** A set's files are `commands/<command>.md` and `agents/<agent>.md`, named `<set>:<name>` from the set's name, as Claude Code's plugins name theirs from `plugin.json`. Git for Windows cannot check out a name with `:`, and NTFS takes it as a stream. `<set>:<name>.md` stays accepted.
- **Mach 12 in its own repository:** `~/repos/mach12`, split from Scramjet's `packages/scramjet/mach12` with its history, in that form, with a `.claude-plugin/plugin.json` so that Claude Code loads it too (without next steps or command reports there), on the private `LeanAndMean/mach12`. Scramjet's repository keeps its copy.
- **The `scramjet` set** (`troubleshoot` and the command-authoring agents), the `writing-scramjet-commands` skill and command linting move into this repository, which owns the command format; a lint built into scramjet-rs replaces the Node `scramjet-command-lint`.

## Releases, updates and going public (2026-11-09)

User decisions from `/rs:steer` on 2026-11-09, revised on 2026-11-10:

- **Releases for testing,** with executables for every target platform: Linux x86_64 (WSL included), the Raspberry Pi 5 (aarch64), macOS and Windows, each checked by CI within reason before it is published. A release is made only for a version the user asks for; continuous releases are explored once the development rhythm is good.
- **Public before every platform is tried** (second steer of 2026-11-10, replacing "public once every platform works"): releases exist to get it tried on other platforms, macOS first, and a private release takes repository access and `gh` to download. So releases are public alphas of Scramjet 2 (below), their notes and the README saying which platforms nobody has used yet; every platform used gates the first stable one (met: [leaving alpha](DESIGN.md#leaving-alpha-steer-of-2026-11-25)). Standard runners are free in public repositories (docs.github.com, 2026-11-10); the $5 a month bound covers private ones.
- **Updates as Scramjet's:** `update` updates the packages and the program, `update self` the program only, downloaded from the public releases over HTTPS and checked against the release's checksums before it replaces the binary. A newer release is mentioned at start, at most once a day.
- **"What's new" and `/changelog`:** after an update, the first interactive start shows the changelog's entries since the version last run, in a view of its own with its own scroll, as `/changelog` shows the whole history; neither goes into the conversation.

## Scramjet 2 and a clean history (2026-11-10)

User decisions from the steers of 2026-11-10:

- **scramjet-rs becomes Scramjet 2:** its name only means "Scramjet in Rust", which says little once Scramjet is sunset. It is not a continuation of Scramjet 1's repository (second steer of 2026-11-10, replacing a merge into its `main`): v1's `LeanAndMean/scramjet` is renamed `LeanAndMean/scramjet-v1` (user, 2026-11-11) and a new public `LeanAndMean/scramjet` takes the name with scramjet-rs's history, as a from-scratch v2 usually gets a repository of its own (Yarn's `berry`, `typescript-go`). Its issues and releases start clean; v1's links to its docs and issue tracker then reach v2's. Its releases are GitHub prereleases until one is called stable; npm's `@leanandmean/scramjet` keeps v1; v2 is not published there (steer of 2026-11-25). The private `LeanAndMean/scramjet-rs` never becomes public, and takes no more pushes after `ad61a0a` (user decision, 2026-11-11): it is an archive of when Scramjet 2 went public, not a second upstream.
- **Versions** (user, 2026-11-11, replacing `2.0.0-alpha.N`, which has no minor or patch): 2.x.y from 2.140.0, minor and patch counting on from 0.x's; alpha is GitHub's prerelease flag and the title, not the version. `update self` takes the newest, prereleases too.
- **v2 owns its layout and formats** (second steer of 2026-11-10), free of design choices traced back to Pi. Before the first alpha the command becomes `scramjet`, with `~/.config/scramjet`, `~/.local/state/scramjet`, `~/.local/share/scramjet` (and the runtime ones) and the project's `.scramjet/` as its own; its global agents, skills, themes and `SYSTEM.md` live under `~/.config/scramjet/`, and scramjet-rs's existing directories are moved by hand, on the user's machines only, the only ones that have them (user, 2026-11-11, after an automatic move at start broke a running older version's session). It stops reading Pi's agent directory (`~/.scramjet/agent`, `SCRAMJET_CODING_AGENT_DIR`). It reads the `autonomy.yaml` that v1 keeps in the same place while their formats agree, free to change it. Pi's shapes in its formats (setting names, keybinding ids, `models.json`, themes, `SYSTEM.md`/`APPEND_SYSTEM.md`) change where they are in the way, judged one at a time, before or after the stable release on [its compatibility terms](DESIGN.md#leaving-alpha-steer-of-2026-11-25). Claude Code's and Codex's conventions (`CLAUDE.md`, `AGENTS.md`, `.agents/skills`, plugins) are the compatibility that counts; Scramjet stays the reference for what works (protocols, providers), not for layout.
- **Upgrading from Scramjet 1** (user, 2026-11-11): v1's `scramjet update` need not lead to v2 yet, but a v1 user must be told how to upgrade, smoothly where it can be. Before the first alpha's tag, the README says how (installing, the `PATH` clash with npm's `scramjet`, which of `~/.scramjet/agent`'s files to copy, what does not carry over). The next alphas add an import offered once at the first start (settings, models, keybindings, logins, agents, themes and skills, converted; what is left behind listed with why; sessions not imported) and one-line installers (`install.sh`, `install.ps1`) putting the program ahead of npm's v1 on `PATH`.
- **What the first stable release needs:** replaced at the steer of 2026-11-25 ([leaving alpha](DESIGN.md#leaving-alpha-steer-of-2026-11-25)). A release needs CI passing on every target and a truthful status.
- **The changelog** keeps the versions before 2.0, under a heading of their own as scramjet-rs.
- **A clean history** (done 2026-11-10): nothing of the company is tracked or written in a commit message (the proxy's, the company's and its services' names, user IDs, colleagues' names and handles, private repositories' names). The history was rewritten once, with the user's review; a pre-commit check keeps it clean, its terms and the loop's private facts outside the repository.

## Local models' scope (2026-11-12)

User decisions from `/rs:steer` on 2026-11-12, after the work of 2.175–2.191 was found overfit to gpt-oss:

- **No catering to one model's quirks.** Older models such as gpt-oss are not built for agentic use and few users will run them; mapping one model's tool names, retrying its habits or adding fallbacks for its mistakes is a maintenance burden with no general return. What a local model gets is what any model gets: runtime support, the runtime's window and thinking switch told from what the runtime reports (not from a model's name), and tool behavior as Claude Code's and Codex's.
- **Qwen 3.8 27B is the reference local model**, far more representative of what users will run than gpt-oss:20b or qwen3:1.7b. Small-window tuning beyond compaction that fits the window is out of scope.
- **Models are untrusted.** Not malicious, but unreliable: one may delete what it should not or leak information without meaning to. A model the loop has not used before is tried only with the user's approval, under `--sandbox workspace-write` at most, with network only when the task needs it. Approved: Qwen 3.8 27B (2026-11-12).
- **What stays** of 2.168–2.191: `/login` → Local models with Ollama, llama.cpp, vLLM and LM Studio; thinking levels from the chat template; the runtime's window, read again; compaction within a turn and caps for small windows; the overflow cut and notice; a stopped runtime's hint. **What goes:** gpt-oss's tool-name mapping, the reasoning-only retry, gpt-oss told apart by name, and the token-count correction with Ollama's count probe. Tool changes made to get gpt-oss through tasks are kept only where Claude Code or Codex do the same.

## Providers from a model catalog (2026-11-16)

User decisions from `/rs:steer` on 2026-11-16:

- **Providers from a catalog URL.** A local proxy (or any server) that serves a model catalog gives Scramjet its providers and models, with their windows, output limits, levels, inputs and prices, without an entry in `models.json` and without a package. The catalog's format is an established one, extended rather than invented: models.dev's `api.json` shape (each provider's `npm` naming its protocol), with the fields Anthropic's and OpenRouter's model lists use, which `listed.rs` reads already. Its URL is kept in Scramjet's own settings, added by the user or by a command another program (the proxy's own setup) runs; nothing outside Scramjet writes its files. The models stay current without a restart: the catalog is read again in the background, as the logins' lists are, and its last copy is kept so they still show while the server is down.
- **A package stays independent of the proxy it may also reach** (the private provider package): it is the check that tells a proxy's bug from a client's. It lists only its own sign-in's models: no bridge to the proxy's model list and none of the proxy's credential directories (third steer of 2026-11-17). With both installed, each model shows twice under different providers; Scramjet need not know they reach the same place.
- **Keys:** none of the remaining differences from Claude Code's and Codex's keys is adopted (Ctrl+R history search, Ctrl+S stash, Ctrl+B background, and Shift+Tab, Ctrl+L and Ctrl+T keep Scramjet's meanings).
- **Installing Scramjet from a proxy's setup** (steer of 2026-11-17): the proxy's install command installs Scramjet 2 where no Scramjet 2 is, Scramjet 1 included (left installed, Scramjet 2 ahead of it on `PATH`, its first start offering the import), then adds the catalog in the same run; its integrate command never installs, and without a Scramjet 2 names the install command. Scramjet 1 has no catalog to integrate with.

## Agents, the sandbox's reach and model changes (2026-11-17)

User decisions from the third `/rs:steer` of 2026-11-17:

- **Model changes the agent did not make are marked where they happen,** built from the session's `model_change` record, beside the Model Identity: for OpenAI's models a developer message tagged `<model_switch>`, as Codex does; for every other model a `<system-reminder>` block in the next user message, as Claude Code does (the user: Claude's conventions are the more widely distilled). It names the model before and after, so that attribution can tell whose replies are whose. Never a tool call the model did not make (Scramjet 1's `scramjet_model_change_notice` is not brought back): models are trained on their own calls, and neither Claude Code, Codex nor OpenCode fabricates one. The agent's own `switch_scramjet_model` call stays its record.
- **The harness's own tools can be turned off** in `tools` and `/settings`, as the coding tools can.
- **Built-in `explore` and `general-purpose` agents,** there without any command set, read-only as every subagent. The main agent gives a task, not a role: the role is the agent's definition, as in Claude Code and Codex. `explore` is written after comparing Claude Code's Explore prompt with Mach 12's `structural-mapper` and `code-explorer`: the user finds the mapper's framing (bounded current-state evidence, with its limits) better about 90% of the time.
- **`/bug`,** Claude Code's name, with `/feedback` (Codex's, and Claude Code's alias) and `/report-issue` accepted: the agent drafts an issue for `LeanAndMean/scramjet` (version, platform, terminal, steps) anonymized: home paths as `~`, no user, host or company names, private repositories, internal URLs or code, nothing from the session without the user's agreement, and the whole draft shown before it is posted.
- **A sandbox policy** (signed off at the steer of 2026-11-23, below): writable roots, paths that cannot be read (Claude Code's `denyRead` and `allowRead`, by the credential stores' hiding, which `read`, `grep` and `find` honor too) and the network, set apart for the main agent and for subagents. Subagents ship read-only. A **project-only reach** in one setting: the home directory, other users' and mounted drives (`/mnt/*`) hidden but for the project, `/add-dir`'s directories, the directories on `PATH` and what git needs to commit as the user (`~/.gitconfig`: commits must keep working); system directories outside home stay readable. It holds only with the sandbox on; Windows cannot hide reads, and says so there.
- **Subagents that write:** moderate priority, up from item 7's lowest; the shipped default stays read-only.

## The draft and its undo (second steer of 2026-11-24)

User decisions from the second `/rs:steer` of 2026-11-24, after the user saw that users may type for 20 minutes and lose it all: by exiting (Ctrl+C twice, or Ctrl+Z taken for undo, which suspends), or by clearing the editor with Ctrl+C.

- **A draft survives.** The unsent prompt is saved with its session a few seconds after it changes and at every exit, and a resumed session starts with it.
- **Undo reaches and goes back far enough.** Undo has a default key in Windows Terminal and Ctrl+Z on native Windows, and redo exists. Several steps back work; the history is bounded, and kept with the draft across a restart. Its size and grouping are the loop's.

## What the context holds, shown (2026-11-17)

User decisions from `/rs:steer` on 2026-11-17. Hiding what the model is given keeps users from troubleshooting it:

- **`/context`**, as Claude Code's: how much of the window each part takes (Claude Code 2.1.259's categories: system prompt, system tools, MCP tools, custom agents, memory files, skills, messages, free space, autocompact buffer; Scramjet's counterparts, its command listings included), with the items under each. Sizes are estimated from each part's text and scaled to the last request's reported total, said to be estimates; no requests are made to count them.
- **`/system-prompt`**: a full-screen viewer of the instructions exactly as the last request sent them (before any request, the next one's, said so), each part marked (the opening, each context file with its path, the listings, identity, environment), then the tool definitions. It scrolls (arrows, PgUp/PgDn, Home/End), its text can be selected and copied, and Escape closes it, leaving nothing in the conversation. `/context`'s system prompt row opens it too. Ctrl+O is unchanged: the prompt is too large to expand inline.
- **The README is a front page** for users: Scramjet 2's own logo at its top (the user's, "scramjet" with a red "RS"; steer of 2026-11-17, second, replacing Scramjet 1's), a pitch, what Scramjet 2 does, a short status (the section release notes take), install and first run, a short way over from Scramjet 1, Claude Code or Codex, and installing a command-set repository with Mach 12 (`LeanAndMean/mach12`) as the example and link. The reference detail moves into user guides under `docs/guide/`, nothing lost. Its draft is shown to the user at a steer before it is pushed.

## Selecting by page, /settings' headings and /resume (2026-11-18)

User decisions from the second `/rs:steer` of 2026-11-18:

- **Shift+PgUp/PgDn move a selection's end a page,** in the conversation and the prompt, as standard editors do, so a long stretch of the conversation can be copied without holding Shift+Up. Not Ctrl+PgUp/PgDn.
- **`/settings` shows its rows under headings in one list,** as `/login` and `/model`'s all-models list do, and typing filters them, as Claude Code's `/config` does. Not two levels or tabs, which hide rows.
- **`/resume` opens fast:** the loaded sessions are kept while the list changes view, files are read in parallel, each file's summary is cached by its size and modification time, and the list opens at once with the newest sessions while the rest are read (the recent ones are almost always the one chosen).
- **WSL interop stays open** in turns with the credential stores hidden: Windows programs keep working there, and the docs say the hiding does not cover what they read through `\\wsl.localhost\`.

## /clear (2026-11-19)

User decision from `/rs:steer` on 2026-11-19: **`/clear` (`/new`, `/reset`) lands on the screen `scramjet` opens with:** the launch banner and nothing else, not "New session started" and the session file's path (`/status` has the path). Line mode prints the plain banner. Notices shown only at start (the update check, import offer) are not repeated.

## Scope reset: removed and kept (steer of 2026-11-27)

Built (2.419.0–2.430.0); the principles and the agreed designs stay in [DESIGN.md](DESIGN.md#scope-reset-steer-of-2026-11-27).

Out, removed from `main`: Claude Code's permission options (`--permission-mode`, `--dangerously-skip-permissions`, `--allowedTools`, `--permission-prompts`), `--disallowedTools`, `--settings`, `--mcp-config`, `--agents`, `--fork-session`; hooks and `/hooks`; background commands and `/tasks`; `todo_write`; `web_fetch`; plan mode; `/rewind`; `/btw`, `/recap`, `/color`, `/autocompact`, `/diff`, `/doctor`, `/init`, `/review`, `/security-review`; the `/agents`, `/memory` and `/skills` lists (`/settings` → Installed shows them); `/copy N` and its list; `.txt` export; the status line script; the notifications when the agent waits and the title's ○/● (the progress indicator, OSC 9;4, does it better); Ctrl+R's prompt search (the keys decision of 2026-11-16 stands); the `env` setting. Not built: native background subagents, a session in a new worktree, vim mode. Not a goal: drop-in compatibility with `claude -p`'s options.

Kept: `grep`, `find` and `ls` built in (they work without ripgrep, on Windows, and with bash off); `/copy` (every harness has it, and line mode has no selection of Scramjet's); `/effort` (for those who don't know Shift+Tab) and `/theme` (`/settings`' themes); the settings keys by Claude Code's names (`effortLevel`, `model`, `alwaysThinkingEnabled`); headless JSON in Claude Code's form (`--output-format json|stream-json`), with `--max-turns`, `--max-budget-usd`, `-n`/`--name`, `--resume ID`, `--plugin-dir` and `--no-session-persistence`.

Its agreed designs, built:

- **Copying a selection as markdown** (a setting, on by default): a selection in a reply copies that part of its markdown source, the markers within it included (`**`, backticks, link targets), and a block selected whole with its own (fences with the language, bullets, `#`, `>`, table pipes); prompts and tool output copy as shown. Off: the rendered text, as before.
- **Going back without a question:** in `/tree` (Escape twice), Enter goes back with no summary; two other keys, shown in its hints, summarize, or summarize with the user's instructions.
- **Escape before any reply** puts the prompt back in the editor and takes it out of the conversation, as Claude Code does since 2.1.83. Before any reply: no text or tool call saved yet. Any prompt is taken back, not only typed ones: a next step's, a `/loop` run's and a `/goal` continuation's too (confirmed at the second steer of 2026-11-27).
