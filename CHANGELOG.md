# Changelog

What changed in each version of Scramjet, for the people using it. The newest comes first; the versions before 2.140.0, when it was scramjet-rs, are under their own heading after them.

## Unreleased

## 2.515.0 — Alt+C copies the other form

### Added

- Alt+C copies the selection in the form Copy as markdown does not choose: as shown while it is on, as markdown while it is off. A copy from a reply notes which form went, "Copied as markdown" or "Copied as shown". Remappable as `tui.input.copyOther`.
- In Apple's Terminal and iTerm2, `/hotkeys` notes that Alt with a letter (Alt+C, Alt+O, Alt+V, …) arrives only when the terminal's Option key sends Meta ("Use Option as Meta key", or iTerm2's Left Option key set to Esc+).

## 2.514.0 — A chain's earlier sessions open on their own

### Changed

- A chain's earlier sessions no longer open with Ctrl+O, which now shows the current session's hidden lines only. A click on an earlier session's heading shows or hides its conversation, and Alt+O shows or hides them all (remappable as `app.sessions.expand`); each one's summary always shows whole.

## 2.513.0 — Ctrl+X cuts in the prompt

### Added

- Ctrl+X cuts the text selected in the prompt, or in a question's text box: it is copied as Ctrl+C copies it, then deleted, and Ctrl+Z brings it back in one step. Without a selection there it does nothing, and `/resume`'s and `/models`' own Ctrl+X stay theirs. Remappable as `tui.input.cut`.

## 2.512.1 — Site packages in versioned directories

### Fixed

- A package `SCRAMJET_PACKAGES` names by a directory named as a version, as a module lays them out (`…/tools/0.7.0`), and a set in such a directory, are named by the directory above (`tools`), no longer by the version: its commands, set data and `disabledPackages` keep their name across versions.

## 2.512.0 — Packages a site offers

### Added

- `SCRAMJET_PACKAGES` names package directories a site offers its users, separated as in `PATH`, so that a cluster's module can bring packages without writing anyone's settings. They load as installed packages with their programs in place; a package or set of yours of the same name comes instead; `scramjet list` and `/settings` mark them `(site)`; `scramjet update` and `remove` leave them to the site; and the new `disabledPackages` setting turns one off by name ([command sets](docs/guide/command-sets.md#installing-them)).

## 2.511.3 — A home that is a symlink

### Fixed

- With `blockReadsOutsideWorkingDirectories`, a home directory that is itself a symlink to another directory (`/home/you -> /data/you`) is found inside the sandbox again, with what the reach keeps in it and a project spelled through it.

## 2.511.2 — A home reached through a symlink

### Fixed

- With `blockReadsOutsideWorkingDirectories`, a home directory or project reached through a symlink (as on machines whose homes are under a link to the real ones) no longer loses what the reach keeps: `~/.gitconfig`, programs on `PATH` in the home directory, paths `allowRead` re-opens, and the project itself are found as spelled.

## 2.511.1 — Automounts on diskless machines

### Fixed

- On diskless machines, mounts made after a sandboxed command starts, such as automounted project or home directories, now reach it, as they do with Bubblewrap elsewhere.

## 2.511.0 — The sandbox on diskless machines

### Changed

- Where `/` is the initial ramfs, as on diskless machines, the sandbox starts Bubblewrap over a bind mount of `/` in a namespace of its own, so subagents' commands and `--sandbox` work there without a launcher ([diskless machines](docs/guide/configuration.md#diskless-machines)).

## 2.510.1 — What to do when Bubblewrap cannot start

### Fixed

- When Bubblewrap is missing, or fails with `pivot_root: Invalid argument` (as where `/` is the initial ramfs, on diskless machines), the sandbox's message says what to do: install it, or name a launcher in `sandbox.launcher`.

## 2.510.0 — Sign-in pages over SSH

### Changed

- Over SSH, `/login`'s and `/mcp login`'s pages are copied through the terminal (OSC 52), as a mouse selection is, and no browser is started on the remote machine; the dialog says "Open this page in your browser" rather than that a browser opened. `scramjet mcp login` there opens none either.
- A sign-in page's address is a link (OSC 8) that terminals which know them open on a click, wrapped or not. Where the desktop's clipboard cannot be used, a login's page or code is copied through the terminal too.

## 2.509.0 — A set's own directory

### Added

- A command set's commands and agents get the set's directory for `${CLAUDE_PLUGIN_ROOT}`, as a Claude Code plugin's commands do, so a set ships scripts its commands call (`Run ${CLAUDE_PLUGIN_ROOT}/scripts/check.sh`). It is written with `/` on Windows too (`C:/…`).

### Changed

- On Windows, a Claude Code plugin's commands get `${CLAUDE_PLUGIN_ROOT}` with `/` rather than `\`.

## 2.508.1 — The lint's old tool names

### Fixed

- `scramjet lint`'s `tool-renamed` warning no longer says `delegate`, `report_scramjet_command_status` and `suggest_scramjet_next_steps` are still accepted: they have not been offered since 2.469.0.

## 2.508.0 — Claude Code's hooks

### Added

- `/settings` → Claude Code's files → Hooks (`claudeCode.hooks`, off by default) reads the hooks of Claude Code's settings: `~/.claude/settings.json`'s run as yours, and a project's `.claude/settings.json` and `.claude/settings.local.json` once you approve them in `/hooks`, as the project's own hooks are; what else Claude Code writes in those files does not ask again ([hooks](docs/guide/configuration.md#hooks)).

## 2.507.0 — A project's own hooks

### Added

- A project's own hooks, in its `.scramjet/hooks.json` and its own sets' `hooks/hooks.json`, run once you approve them for that project: Enter on one in `/hooks` approves them, and a hook file added or changed since is asked about again ([hooks](docs/guide/configuration.md#hooks)).

## 2.506.0 — /hooks

### Added

- `/hooks`, as Claude Code's, lists the hooks the session runs by event, with their matchers and whether each comes from your settings or a command set or plugin, after any problem in them; on the full screen Enter opens the file that gives one ([hooks](docs/guide/configuration.md#hooks)).

## 2.505.0 — Hooks from sets and plugins

### Added

- Command sets and Claude Code's plugins run the hooks in their `hooks/hooks.json`, as Claude Code's plugins do, after the settings' hooks, with `CLAUDE_PLUGIN_ROOT` and `CLAUDE_PLUGIN_DATA` set and replaced in exec form; a project's own sets' wait for approval to come ([hooks](docs/guide/configuration.md#hooks)).

## 2.504.0 — Stop hooks see the loop

### Added

- `Stop` and `SubagentStop` hooks are given Claude Code's `background_tasks` and `session_crons`: the session's `/loop` with its interval as a cron schedule, so a hook can tell a finished session from one a loop will wake again ([hooks](docs/guide/configuration.md#hooks)).

## 2.503.0 — Hooks that reach the terminal

### Added

- A hook's `terminalSequence`, as Claude Code's, is written to the terminal on the full screen: a window title, a desktop notification (OSC 9, 99 or 777) or a bell, from any event, through tmux's or screen's passthrough; anything outside that allowlist is ignored ([hooks](docs/guide/configuration.md#hooks)).

## 2.502.0 — Hooks that answer for you

### Added

- Claude Code's `PermissionRequest` hooks run as you are about to be asked whether a call may run (under `--ask`, or a `PreToolUse` hook's `ask`): their `decision` allows it without asking (with `updatedInput` to change it) or denies it with a `message` for the model, `interrupt: true` ending the turn after it; one that decides nothing leaves the question to you ([hooks](docs/guide/configuration.md#hooks)).

## 2.501.0 — Hooks as Scramjet waits for you

### Added

- Claude Code's `Notification` hooks run on the full screen as Scramjet waits for you: `permission_prompt` once a question of the turn has waited 6 seconds untouched, `idle_prompt` once the prompt has waited a minute after a turn; given `message` and `notification_type` ([hooks](docs/guide/configuration.md#hooks)).

## 2.500.0 — Hooks that end the turn after a tool call

### Added

- A `PreToolUse`, `PostToolUse` or `PostToolUseFailure` hook's `continue: false` ends the turn after the call, as in Claude Code: the call still runs, those after it in the reply do not, no `Stop` hook runs, and its `stopReason` is shown and kept in the call's result; in a subagent only that subagent finishes ([hooks](docs/guide/configuration.md#hooks)).

## 2.499.0 — Hooks as you stop a turn

### Added

- Claude Code's `Interrupt` hooks run once you stop a turn with Escape (or an ACP client cancels it), matched on `source` (`user`) and given `reason: "stop"`; they run without holding up the next prompt, and a quit runs none ([hooks](docs/guide/configuration.md#hooks)).

## 2.498.0 — Hooks around compactions

### Added

- Claude Code's `PreCompact` hooks run before a compaction, matched on `manual` (`/compact`) or `auto`: what they print is added to the summary's instructions, and exit code 2 or `decision: "block"` stops the compaction ([hooks](docs/guide/configuration.md#hooks)).
- Claude Code's `PostCompact` hooks run after one, given the summary as `compact_summary`.

## 2.497.0 — Hooks as sessions start and end

### Added

- Claude Code's `SessionStart` hooks run before a session's first prompt, matched on how it began (`startup`, `resume`, `fork`, `clear`, or `compact` after a compaction); what they print, and their `additionalContext`, go to the model before the prompt ([hooks](docs/guide/configuration.md#hooks)).
- Claude Code's `SessionEnd` hooks run as such a session ends, matched on why (`clear`, `resume`, `prompt_input_exit` when you quit, `other`), within Claude Code's 1.5-second budget unless their `timeout` or `CLAUDE_CODE_SESSIONEND_HOOKS_TIMEOUT_MS` gives more.

## 2.496.0 — Hooks as subagents start and finish

### Added

- Claude Code's `SubagentStart` and `SubagentStop` hooks run, matched on the agent's name (Claude Code's own agents by the name Claude Code gives them): the first as a subagent starts, its `additionalContext` given to the subagent before its task; the second where a subagent would finish, able to keep it going as `Stop` keeps a turn (eight times in a row at most) or end it with `continue: false` ([hooks](docs/guide/configuration.md#hooks)).

### Changed

- In a hook's input, one of Claude Code's agents has its own name as `agent_type`, without Scramjet's `claude:`, so Claude Code's matchers reach it.

## 2.495.0 — Hooks as prompts are sent and turns end

### Added

- Claude Code's `UserPromptSubmit`, `Stop` and `StopFailure` hooks run: the first as a prompt is sent, able to block it or tell the model more; the second where a turn would end, able to keep it going (eight times in a row at most) or end it with `continue: false`; the third when a provider's error ends the turn, matched on Claude Code's kind of error ([hooks](docs/guide/configuration.md#hooks)).

## 2.494.0 — Claude Code's hooks around the tools

### Added

- Claude Code's `hooks` setting, copied into the settings as it is: `PreToolUse`, `PostToolUse` and `PostToolUseFailure` command hooks run around the agent's and its subagents' tool calls, with Claude Code's tool names (and Codex's `apply_patch`), input fields, `if` rules, exit codes and JSON output (`permissionDecision`, `updatedInput`, `additionalContext`, `updatedToolOutput`, `systemMessage`), exec form, `onFailure` and `async`. Its other events and kinds of hooks are named in one warning and skipped; `--bare` runs none ([hooks](docs/guide/configuration.md#hooks)).

## 2.493.0 — An update hint for managed installs

### Added

- `SCRAMJET_UPDATE_HINT` says how an install made for its users is updated (`module load scramjet`, say): `scramjet update self`, `scramjet update`, the start's notice of a newer release and a package's "needs a later Scramjet" say it instead of `scramjet update self`, and nothing is replaced.

### Changed

- `scramjet update self` on a program in another user's directory outside your home (a managed install) says it is updated as it was installed, and exits 0, rather than failing; the start's notice says the same.

## 2.492.0 — MCP servers from SCRAMJET_MCP_CONFIG

### Added

- `SCRAMJET_MCP_CONFIG` adds MCP servers for every run, as `--mcp-config` takes them: the JSON itself, or `.mcp.json`-shaped files separated as in `PATH`, so a cluster's modulefile can set them. A file that cannot be read is a warning, `/mcp disable` keeps one of them off, and `scramjet mcp login` signs in to them too.

## 2.491.0 — MCP servers with an unset variable

### Changed

- An MCP server whose entry names an environment variable that is not set (`${VAR}` without a `:-default`) is not started, and `/mcp` shows it with the variable to set, while the other servers start. Before, `--mcp-config` refused to start Scramjet, and the settings' entry was dropped with a warning.

## 2.490.2 — A command after options

### Fixed

- A command given after options (`scramjet --mcp-config FILE mcp login NAME`, `scramjet -p update`) is refused, saying to run it without them, instead of being sent to the model as a prompt. `scramjet --help` lists `mcp login|logout`.

## 2.490.1 — MCP sign-in for the right server

### Fixed

- An MCP server whose sign-in metadata names another server's resource is refused at `/mcp login`, so it can no longer have you sign in to that server and receive its token.

## 2.490.0 — MCP sign-in

### Added

- MCP servers over HTTP that ask for sign-in sign in by MCP's OAuth, as Claude Code's and Codex's do: `/mcp login SERVER` in the full screen, or `scramjet mcp login SERVER [--no-browser]` from a shell, opens the sign-in page; the browser comes back to Scramjet by itself, or you paste the address it ended on, as when it runs on another machine. `/mcp` shows a server that needs it, and one signed in; `/mcp logout SERVER` (`scramjet mcp logout SERVER`) removes its tokens.
- The tokens are kept with the other logins in `auth.json`, for the server's URL, and renewed before they expire and when the server refuses one; a refused renewal says to sign in again.
- An entry's `oauth` names a client registered beforehand (`clientId`, its secret from `MCP_CLIENT_SECRET` or `--client-secret`'s prompt), `callbackPort`, `authServerMetadataUrl` and `scopes`, as Claude Code's; otherwise Scramjet registers itself with the server's authorization server.

### Changed

- A browser sign-in that the authorization server refuses (ChatGPT's too) ends with what it said, rather than waiting for a paste.

## 2.489.2 — Subagents' call outcomes and compaction usage

### Fixed

- A subagent's reply with a call whose arguments did not parse no longer shows each later call with another call's time and outcome, for the rest of its run.
- `/usage` counts a subagent's compaction requests, and a subagent on a local runtime compacts when its request passes the window though the runtime reported less, as the main agent does.

## 2.489.1 — Subagents run their calls together and compact

### Fixed

- A subagent runs the calls of one reply at the same time, as the main agent does (commands and edits of one file still wait for the calls before them), where it ran them one after another; each shows its own time and outcome as it runs.
- A subagent whose conversation fills its model's window compacts it, as the main agent compacts its own (automatic compaction on), and goes on, where it failed; a request refused as too long is compacted and sent again once. A notice says when it compacted.

## 2.489.0 — Orbit listed first

### Changed

- `/settings` lists the working animations with the default, `orbit`, first, and its cycle starts there, as the looks, bottoms and banners do; the guides list them so too. A setting that names an animation keeps it.

## 2.488.0 — Copilot's, Gemini CLI's and Cursor's sessions

### Added

- The built-in `reading-past-sessions` skill now says where GitHub Copilot (its chat in VS Code, and Copilot CLI), Gemini CLI and Cursor (its IDE and `cursor-agent`) keep a project's chats and which fields matter, so the agent can read your history from them. VS Code's is checked against real files; the others come from their documentation and source, dated, and tell the agent to look at a file first.

## 2.487.0 — Orbit by default

### Changed

- `orbit` is the default working animation and the one `/settings` recommends, in place of `braille`. A setting that names an animation keeps it; `"animation": "braille"` brings the spinner back.

## 2.486.0 — A running subagent's time

### Changed

- Each running child of a parallel or chain subagent call shows its time in its heading as it runs, a second at a time, rather than only once it ended.

## 2.485.0 — The animations' room

### Changed

- `shimmer`, `tide` and `typing` keep the text where `braille` has it, after two blank cells, and `trace`'s two cells take the mark's place, so the text no longer moves when the animation changes.
- `orbit` climbs through the one cell just before the text, as it comes down the one after it, the first column blank.
- `shimmer`'s highlight is wider, its middle three letters bold in the accent, so it shows plainly.
- A setting naming a removed animation (`contrail`, `pulse`, `scan`, `still`) is now an unknown value, warned about like any other, rather than read as `braille`.

## 2.484.0 — Six animations

### Changed

- The working animation's choices are now `braille` (still the default), `shimmer`, `orbit`, `drop`, `tide`, `trace`, `sand` and `typing`. `orbit` laps a dot up the mark, along what the agent does and back; `drop` falls, splashes and ripples through the text; `tide` tints the background behind the text and drains (`braille` in a theme without exact colors); `trace` scrolls a heartbeat through two braille cells; `sand` piles grains up in the mark and the text glows when it is full; `typing` walks a reverse-video caret through the text and blinks.
- `shimmer` no longer has a dot before the text. `contrail`, `pulse`, `scan` and `still` are gone; a setting naming one reads as `braille`.
- While a request waits to be retried, every animation keeps moving, in the warning color.

## 2.483.0 — Subagent cards that show their calls

### Changed

- Each child of a parallel or chain subagent call is under a rule of its own, inset a column, like a small card heading: how it went, a chain step's number and the agent, then at the right its model, effort and time. Its task, calls and reply sit inset beneath it.
- While children run, each shows its task's first line and its latest calls live (three each among several, five for one subagent), the running call with its time; texts between calls, and a reply not yet final, show with Ctrl+O. This replaces the row per running parallel task, which hid what the children did.
- Every chain step and parallel task is listed from the call's start, marked `·` and `waiting` until it starts; a chain's steps after the one that failed say `not run`.

## 2.482.0 — Errors that say where they came from

### Changed

- A provider's error names the provider and model that answered, as `--model` names them (`Error: provider: anthropic/claude-sonnet-5: HTTP 529 …`), on the error line, in a retry's notice and in a failed subagent's card; a connection's error no longer adds `(provider NAME)` after the host.
- Where the body is a provider's usual JSON error (Anthropic's, OpenAI's, Google's), its message shows with its type and code after it (`prompt is too long: … (invalid_request_error)`), and any other field it held stays as JSON (`{"request_id":"req_…"}`); a body of any other shape shows as it came. Ctrl+O shows the body as it came, and copying the error on the full screen copies it so.

## 2.481.0 — Subagent cards

### Changed

- A subagent call's card names the agent once, as its title, with its model, effort and running time at the right, muted; the task follows once, then the child's latest calls drawn as calls are (how each went, its tool and what it acted on), its reply rendered as a reply, and its usage in words (`3 turns · 4.4k in · 1.2k out · 16k cached`, and the cost where it is known). Ctrl+O shows every call, the texts between them and the whole reply.
- Parallel tasks are a row each while they run (how each goes, its agent, its task and its time or state), each shown whole once all have ended; a chain's steps are numbered, its heading saying which step runs of how many. A failed child says why in the error color under its task, with what it did before under "Before it failed:".

## 2.480.0 — The working animation

### Added

- An `animation` setting, the Appearance page's Animation row: what moves before the status row's text while the agent works. `braille`, Scramjet's spinner, stays the default; `contrail` flies a `━━▶` in the banner's trail colors, `pulse` fades a dot to the accent and back, `shimmer` sweeps a highlight over what the agent does, `scan` sweeps a short bar back and forth, and `still` does not move.
- The Appearance page's sample session runs the chosen animation in its status row, as during its running call, so each can be seen before leaving `/settings`.

## 2.479.0 — An Appearance page

### Changed

- `/settings` → Display gathers the theme, the look, the bottom and the banner on an Appearance page of their own, with a sample session in the conversation's place, opening with the banner: stepping one (Enter or ←→) shows it there and in the bottom at once, and the theme list opens over the same sample. Escape gives the conversation back where it was. The settings' names (`theme`, `look`, `bottom`, `banner`) stay.

## 2.478.0 — The approval as a dialog

### Changed

- Under `--ask`, a call to approve opens a dialog named after it (`Allow bash: seq 1 30 | …`) in place of the `Allow? [y/N, a = allow all until exit]` prompt: allow once, allow all until exit or deny, with y, a and n still answering it and Escape denying. Enter allows once, as the selected row; it used to deny.
- The call's block says `Waiting for approval` while the dialog asks, then only how it was answered (`Allowed`, `Allowed all until exit`), inside the block; a denied call's result says so as before.

## 2.477.0 — The recommended looks marked

### Changed

- `/settings` marks the recommended theme, look, banner and bottom, the defaults, as `(recommended)` where they are chosen, and each row's line names it, so after trying others you can go back to it. Its hint says `Enter or ←→ change`.

### Fixed

- The theme list's line for `scramjet-light` called it Pi's light theme; it says Scramjet's.

## 2.476.0 — The boxed bottom after Gemini CLI's

### Changed

- The `boxed` bottom follows Gemini CLI's input and footer: the prompt after a `>` on its band, with half a row of the band above and below (rules in a theme without backgrounds), in place of the rounded box; dialogs keep a rounded box, their title now inside it. The footer shows its parts in labelled columns spread across the screen, the label naming the command that changes what it is over (`/model`, `/sandbox`); on a screen too narrow for them in two rows, the values alone, as before.

## 2.475.0 — The cards look after Gemini CLI's

### Changed

- The `cards` look follows Gemini CLI's: each prompt after a `>` on its band, with half a row of the band above and below; a call's glyph, tool and time on the first row inside its card, a blank row before its output, the border neutral once it ended and in the warning color while it runs, a failure in its bold `✗`; reasoning beside a `│`; notices after `✕`, `⚠` or `ℹ`. `tinted` and `ribbons` keep the earlier cards where a theme paints no backgrounds.

## 2.474.0 — The classic look after Claude Code's

### Changed

- The `classic` look follows Claude Code's transcript: each prompt after a `❯` on a band, a call as `name(arguments)` with its output under a `⎿`, a `●` before each reply, reasoning and notices two columns in, and a quiet `✻ Worked for` line where a turn that ran calls ends. Printed output (`-p`) shows calls the same way, and its prompts with `>` as before when not on a terminal.

## 2.473.0 — The composer bottom after Codex's

### Changed

- The `composer` bottom follows Codex's composer: no edge down its left; the prompt starts at the screen's edge after a bold `›` in the thinking level's color (the command color for `!`), its text where the footer's starts, a dialog two columns in. In a theme without backgrounds ("Terminal colors"), the prompt or dialog sits between rules, which the edge alone marked before.

## 2.472.0 — The outline look after Codex's today

### Changed

- The `outline` look follows Codex's transcript today: each prompt on a band, a command after a `$` with its output at the left edge, `✓` or `✗` and how long it ran on the row under it, and a quiet `Worked for` line where a turn ends, in place of the rule.

## 2.471.0 — A colleague's project keeps its files

### Changed

- A file or directory another user owns is loaded when it is the project's, within its Git root and through no directory others can write: a colleague's shared repository keeps its `CLAUDE.md`, commands, agents and skills. Another user's files above the project, or in a directory anyone can write such as `/tmp`, are still left out, each said under `/settings` → Installed.

## 2.470.0 — The model list from A to Z

### Changed

- `/model`'s list of all models lists each provider's models by ID from A to Z, ignoring case; the current model's provider still comes first and the others keep their order. A scope's list and Ctrl+P keep the scope's order.

## 2.469.0 — The old tool names go

### Changed

- Scramjet 1's tool names `report_scramjet_command_status`, `suggest_scramjet_next_steps` and `delegate` no longer run `handoff` and `get_command`: a call by one is answered that there is no such tool, naming the tools there are; a settings `tools` entry naming one is warned about and ignored, and an agent file's `tools` naming one no longer gives its agent the new tool. Sessions that called them still resume and show as before, and `scramjet lint` still points command and agent files naming them to the new names.

## 2.468.1 — Archives named by their file when their folder names nothing

### Fixed

- An archive whose one top folder is `package`, `dist`, `release`, `build` or `out` is named by its file, so two such packages no longer replace each other; and a set zipped with only its `commands`, `agents` or `skills` folder at the top installs as that set, named by the file, rather than as a package named `commands` holding none.

## 2.468.0 — Models that think at their own effort

### Changed

- A model that reasons but takes no effort level, its `thinkingLevelMap` mapping every level to `null` or its catalog entry listing no efforts, is asked for no effort, where any effort set was sent before; Shift+Tab and `/effort` say it thinks at its own effort, and the effort set goes on to the next model.

## 2.467.1 — Archive installs that fail replace nothing

### Fixed

- An archive that cannot be installed, such as one holding two command sets of the same name, is refused before it replaces anything, rather than leaving the package it was to replace uninstalled.
- `scramjet update NAME` updates only the package it names, no longer downloading again every package installed from a URL; and a package named `raw` or `old` installs from an archive.

## 2.467.0 — Packages from an archive file

### Added

- `scramjet install FILE` installs a package from its `.tar.gz` or `.zip` archive, and `scramjet install URL` from a public `https://` one, for those who cannot reach the package's repository: it is unpacked into `~/.local/share/scramjet/archives/`, with the programs it brings. Installing a newer archive replaces the older, and replaces the same package installed from git. `scramjet remove NAME` deletes it; `scramjet update` downloads again one installed from a URL.

## 2.466.4 — A scrollbar thumb without gaps

### Fixed

- The scrollbar's thumb is drawn in reverse video rather than with `█`, which some fonts, such as SF Mono in Apple's Terminal, draw with a gap between rows.

## 2.466.3 — Apple's Terminal's page keys

### Fixed

- In Apple's Terminal, which scrolls its own window with Option+PgUp and Option+PgDn, `/hotkeys` says it keeps them; Shift+PgUp and Shift+PgDn are the keys that select a page there (reported by a Mac user, `LeanAndMean/scramjet#2`).

## 2.466.2 — `update self` finds a fresh release

### Fixed

- `scramjet update self`, and the start's daily check for a newer version, find a release published minutes before: they ask GitHub for its latest release as well as its list of releases, which can go on naming an older one as the newest for a while.

## 2.466.1 — Ctrl+O at once in a long conversation

### Fixed

- Ctrl+O no longer freezes the screen in a long conversation: what is on screen shows expanded (or collapsed) at once, and the rest follows between frames while the spinner, keys and scrolling go on. Toggling back is instant. A resumed conversation keeps the place you scrolled to, where Ctrl+O used to jump far up it (`LeanAndMean/scramjet#19`).

## 2.466.0 — A set's publication defaults for any tool

### Changed

- A set's `autonomy-defaults.yaml` may suggest a publication setting for any of its own top-level commands, whatever their `allowed-tools` say; the warning "ignored publication default for undeclared tool" is gone. `allowed-tools` is Claude Code's list of tools that run without asking, and limits nothing here.

## 2.465.0 — Publishing by your choice, for any set

### Changed

- You decide which commands post issues, pull requests and comments without asking, whatever their `allowed-tools` say: `/settings` → Publishing lists every loaded set, with a row per tool for all its commands and each command's own rows, which go before the set's. Each choice is for this project (its `.scramjet/autonomy.yaml`) or all projects; a set's setting is `"<set>:*"` under `publications`. Posts without asking still go only to the project's own repository.

## 2.464.0 — Ctrl+- and Ctrl+/ undo again

### Changed

- Ctrl+- and Ctrl+/ undo in the prompt again, where the terminal reports them as themselves (xterm, kitty): since 2.460.0 turned key reporting on, Ctrl+/ no longer arrived as Ctrl+_, and Ctrl+- had no meaning. Ctrl+Z stays the key the hints name; `/hotkeys` notes that Windows Terminal and GNOME Terminal keep Ctrl+- for zooming.

## 2.463.2 — Ctrl+Shift+- undoes in xterm again

### Fixed

- In xterm, Ctrl+Shift+- undoes and Ctrl+Shift+6 redoes again: since 2.460.0 turned on its modifyOtherKeys, it reported them as `_` and `^` with Shift still held, which matched no key.

## 2.463.1 — Keypad keys, and /mcp keeping what is disabled

### Fixed

- In terminals with the kitty keyboard protocol (Windows Terminal, kitty, Ghostty, foot), the numpad's Enter sends again and its arrows, Home, End, PageUp/PageDown, Insert and Delete move as the main ones do, rather than typing a stray character.
- `/mcp enable` and `/mcp disable` in a run with `--mcp-config` no longer drop from `disabledMcpServers` a settings server that the flag replaces for the run, which had made it start again in later runs.

## 2.463.0 — The header banner's trail under its name

### Changed

- The `header` banner's contrail moved under the name and version, as wide as they are with `▶` just past them, so the name is back at the top left; it now fades in from the background itself.

## 2.462.1 — Pasting in the Windows console

### Fixed

- In the Windows console (conhost), where neither Ctrl+Shift+V nor Shift+Insert pastes, a failed image or clipboard paste now says the console pastes with a right click, not "most terminals paste with Ctrl+Shift+V".

## 2.462.0 — MCP servers for one run

### Added

- `--mcp-config FILE|JSON` (repeatable) adds MCP servers for one run, from a file shaped as `.mcp.json` or the JSON itself, over the settings' of the same names; `--strict-mcp-config` uses only those, so `-nt --strict-mcp-config --mcp-config task.json` gives that server's tools alone. As Claude Code's; `scramjet acp` takes both.

### Changed

- `--tools`, `--no-tools` and the settings' `tools` list limit only the built-in tools, as Claude Code's `--tools`: the MCP servers' tools stay. A list such as `--tools Read,Glob` now offers the settings' MCP servers too; `/mcp disable`, `--strict-mcp-config` alone or `"tools": {"mcp_search": false, "mcp_call": false}` leave them out.

## 2.461.0 — The header banner's trail

### Changed

- The `header` banner's first row starts with a contrail and `▶` before the name, in the theme's colors: from near the background through the headings' color to the accent. In "Terminal colors" it is one color; without color, and in a copy of the banner, there is none, and a terminal too narrow for it shows the name alone.

## 2.460.0 — Keys that work in every terminal

### Added

- The full screen asks the terminal to report keys, as Scramjet 1 does: the kitty protocol where the terminal answers (Windows Terminal), else xterm's modifyOtherKeys. Shift+Enter and Ctrl+Shift+O then arrive in Windows Terminal, and Shift+Enter, Ctrl+Shift with a letter and Alt with a letter in xterm, where Alt+V typed `ö`.
- Ctrl+S queues a follow-up, in every terminal; Tab does too during a turn when it has nothing to complete, as in Codex. Alt+Enter, which Windows Terminal and xterm keep for their full screen, still does where it arrives.
- In `/tree`, Tab and Shift+Tab go to the next and previous filter, beside Ctrl+O and Ctrl+Shift+O.
- Alt+Page Up and Alt+Page Down select a page, where xterm and GNOME Terminal keep Shift+Page Up and Down.

### Changed

- Every action's first key arrives in every terminal measured, and the hints name it: Ctrl+J for a new line unless the terminal said it reports keys (Shift+Enter then), Ctrl+S to queue, Ctrl+P/Ctrl+L for the models, Alt+Shift+Left/Right to select a word in GNOME Terminal, Alt+V to paste an image in Windows Terminal. `/hotkeys` lists every key again, `(none here)` gone, and notes which keys do not arrive here and why.
- Ctrl+- no longer undoes by default: no terminal measured delivers it. Ctrl+Z, Ctrl+_ and Ctrl+Shift+- still do, and a `keybindings.json` that names Ctrl+- keeps working.

### Fixed

- Ctrl+Backspace deletes a word in xterm, GNOME Terminal and wherever Backspace sends `0x7f`, over ssh too; it deleted only a character outside Windows Terminal.
- Shift+Space types a space where the terminal reports keys.

## 2.459.0 — No yank

### Changed

- Alt+Y no longer puts back deleted text (yank, `tui.editor.yank` and `tui.editor.yankPop`): Ctrl+Z brings back what Ctrl+W, Ctrl+U, Ctrl+K and Alt+D deleted, and Alt+Y is free. A `keybindings.json` that still names them gets the usual note that they are no action.

## 2.458.1 — An example key that takes none

### Fixed

- `/hotkeys` and `/keybindings` suggest `{"app.message.followUp": "f2"}` for a key of your own, a key no action has; the old example, Ctrl+Q, silently took quoting's key, and it is what Windows Terminal and xterm users need, whose terminals keep Alt+Enter.
- `--help` and the guides say what to press in Apple's Terminal, which sends Shift+Enter as Enter (Ctrl+J starts a new line), and that Alt with a letter needs the terminal's Option as Meta on a Mac.

## 2.458.0 — Keys the terminal keeps

### Changed

- The hints name only keys that reach Scramjet in the terminal it runs in: in Windows Terminal, which keeps Ctrl+V for its own paste, image paste shows as Alt+V, and keys it keeps for itself (Alt+Enter, Ctrl+Shift+P and a few more) are left out; likewise xterm's, VTE terminals', Apple's Terminal's and iTerm2's own keys (Option with a letter on a Mac), and macOS's Ctrl+arrows.
- `/hotkeys` lists the keys that reach Scramjet, `(none here)` for an action left without one (queuing a follow-up in Windows Terminal and xterm, which keep Alt+Enter), says on each action what the terminal keeps, and its printed list ends with every key kept.

## 2.457.0 — The mouse in the prompt

### Changed

- The mouse in the prompt, and in a dialog's text: a click puts the cursor there, a drag selects the prompt's text (staying inside it), and a double or triple click selects a word or the line. Typing, Backspace and Delete replace that selection, Shift with the arrows extends it, and Ctrl+C or a right click copies it. A drag that starts in the conversation still selects only to copy.
- A prompt taller than its room scrolls only as far as keeps the cursor shown, as in Scramjet 1, rather than keeping the cursor on its last row shown.

## 2.456.0 — Left and Right in /settings

### Changed

- In `/settings`, Left steps the selected setting's value back and Right forward, wherever Enter steps through values (the thinking level too), also while a search is typed; so do the Tools, Next steps, Publishing and Sandbox lists, where Left and Right step a next step, a publication, what the agent can change or read, and the network through what Enter offers. The hint shows `←→ change`.

## 2.455.1 — Pasting text, and Apple's Terminal

### Fixed

- Ctrl+V with only text on the clipboard says which key pastes text in your terminal (Command+V on a Mac), not only that there is no image ([#2](https://github.com/LeanAndMean/scramjet/issues/2)).
- `docs/TERMINALS.md` says what Apple's Terminal sends for Shift+Up, Shift+Down and Shift+Enter, and how to map them; `scripts/try-sandbox.py` no longer fails its `/Volumes` check on every Mac.

## 2.455.0 — Ctrl+A selects all

### Changed

- Ctrl+A selects all of the prompt, and of a dialog's text, which typing or Backspace then replaces; Home still goes to the start of the line. `{"tui.editor.cursorLineStart": ["home", "ctrl+a"], "tui.editor.selectAll": []}` in `keybindings.json` gives Ctrl+A its old meaning. In lists Ctrl+A keeps its own.

## 2.454.0 — Release and install hardening

### Changed

- The file `/export` writes, a web page or a `.jsonl`, is readable by you only, as session files are, also when it replaces one ([#17](https://github.com/LeanAndMean/scramjet/issues/17)).
- `install.sh` and `install.ps1` stop before installing anything when the downloaded program says a version other than the release's, as `scramjet update self` does; `install.sh` downloads over HTTPS with TLS 1.2 or newer only, redirects included. The release workflow's actions are pinned to their commits ([#17](https://github.com/LeanAndMean/scramjet/issues/17)).

## 2.453.0 — The system prompt over ACP

### Added

- Over ACP ([#15](https://github.com/LeanAndMean/scramjet/issues/15)): `_io.github.leanandmean.scramjet/system_prompt` gives what `/system-prompt` shows: the instructions the last request sent (or, before one, the next will send), part by part with each part's estimated tokens, then the tool definitions.

## 2.452.0 — A cancelled prompt given back over ACP

### Added

- Over ACP ([#13](https://github.com/LeanAndMean/scramjet/issues/13)): a prompt cancelled before any reply leaves the conversation, as on the full screen, and a client that knows Scramjet's extension gets its text back in the response (`takenBack`), to put back in its box.

## 2.451.0 — How a saved session ended, over ACP

### Added

- Over ACP ([#12](https://github.com/LeanAndMean/scramjet/issues/12)): each session `session/list` and `live_sessions` list says how it ended (`outcome`, its last reply's first line), its item count, the session it was forked from, its latest completed report's summary, and whether its title is a name given.

## 2.450.0 — More of the full screen's details over ACP

### Added

- Over ACP ([#14](https://github.com/LeanAndMean/scramjet/issues/14)): `usage_update` says when part of the cost is unpriced (`unpriced`, the footer's `+?`); a permission option carries the note the full screen draws under it, such as a write grant's `/sandbox remove DIR takes it back`; the display settings include `copyMarkdown`; and each of `authMethods` says whether it is signed in (`signedIn`).

## 2.449.0 — The first stable release

### Changed

- Scramjet leaves alpha: this is a normal release, and the ones after it are too. From here on an update keeps reading your settings, key bindings, sessions and command sets in the forms they had ([compatibility](https://github.com/LeanAndMean/scramjet/blob/main/docs/guide/compatibility.md)).
- In a next-step list, Enter on a step of plain text sends it at once, as Enter on a command runs it; Tab on it puts it in the editor to change before sending, where Enter used to ([#11](https://github.com/LeanAndMean/scramjet/issues/11)). Over ACP, a client's `next_step` answer takes `"edit": true` for that.

## 2.448.0 — Release archives carry the licenses

### Changed

- Each release archive holds, beside the program, `scramjet-licenses/` with Scramjet's `LICENSE` and `THIRD_PARTY_NOTICES`, now listing every one of the 194 locked dependencies (it had fallen to 172 of them). The installers and `scramjet update self` take only the program, as before; to unpack by hand, name it: `tar -xzf scramjet-VERSION-ARCH-OS.tar.gz -C ~/.local/bin scramjet`.

## 2.447.0 — Helpers say `user-invocable: false`

### Changed

- A command whose instructions only other commands get is marked with Claude Code's `user-invocable: false`, which keeps it out of the `/` list, the model's list of commands and next steps; `delegate-only: true` is still read the same way. `scramjet lint` warns on `delegate-only: true` without `user-invocable: false`, and messages say "not user-invocable".

## 2.446.0 — `update` names the local command sets it leaves alone

### Changed

- `scramjet update` with no packages from git says how many command sets load from local directories and that it leaves them as they are; the install hint shows only when there are none.

## 2.445.0 — Ctrl+Q quotes a selection

### Added

- With text selected in the conversation, Ctrl+Q copies it and quotes it in the prompt at the cursor, each line after `> ` (a reply's markdown, its lists and code blocks, in one quote), then a blank line to reply on. Remappable as `app.message.quote`; a `keybindings.json` that already gives Ctrl+Q to another action keeps it there.

## 2.444.0 — Ctrl+Z undoes, Ctrl+Y redoes

### Changed

- In the prompt Ctrl+Z undoes and Ctrl+Y redoes on every platform, as in Windows' editors (Ctrl+_, Ctrl+Shift+- and Ctrl+6 still do too). Suspending to the shell has no key by default: `{"app.suspend": "ctrl+z"}` in `keybindings.json` gives Ctrl+Z back to it. Pasting the text deleted last (yank) moves from Ctrl+Y to Alt+Y, which pressed again cycles through what was deleted before.

## 2.443.0 — GPUs in the sandbox

### Changed

- On Linux the sandbox's commands, and subagents', reach the GPUs: the GPUs' devices that exist (`/dev/dxg` on WSL, `/dev/nvidia*`, `/dev/dri`, `/dev/kfd`) are in its own `/dev`, in both modes, so `nvidia-smi` and CUDA work there. Before, WSL's `nvidia-smi` said "GPU access blocked by the operating system".

## 2.442.3 — Claude Code's files on macOS and Windows

### Fixed

- On Windows, Claude Code's memory (`claudeCode.memory`) is found in a linked Git worktree too: the main worktree's path was taken in Windows' `\\?\` form, so its project's directory under `~/.claude/projects` was never the right one.
- A file written outside the project, where it did not exist yet, brings in the `.claude/rules` that match it when its path goes through a link or a Windows short name (as macOS's and Windows' temporary directories do): the file and the directories were compared in different forms, so no rule matched.

## 2.442.2 — Dependencies past their advisories

### Fixed

- `rustix` 1.1.6 and `tokio` 1.53.3 replace the versions RustSec marks unsound (RUSTSEC-2026-0486, extended-attribute reads; RUSTSEC-2026-0386, `AsyncFd`'s constructors). Scramjet called neither, so nothing it did was affected.
- The MCP client is `rmcp` 3.12.0, which no longer needs the unmaintained `chrono` (RUSTSEC-2026-0543). The highlighter's `syntect` still uses the unmaintained `bincode` 1.3.3 (RUSTSEC-2025-0141), as its every release does; no fix is needed for it, and it goes when `syntect` replaces it.

## 2.442.1 — Commands that describe the action

### Changed

- The built-in `writing-scramjet-commands` skill tells command authors to describe the action ("hand off to", "get the instructions of") rather than name the tool that does it, so a command reads right in another harness and survives a rename, and says what getting another command's instructions does; the concepts guide's tutorial set says it so too.

## 2.442.0 — The lint on the old tool names

### Added

- `scramjet lint` warns (`tool-renamed`) where a command or agent lists `delegate`, `report_scramjet_command_status` or `suggest_scramjet_next_steps` among its tools, saying the new name, and where a command's text names one of them, suggesting it describe the action ("hand off", "get the instructions of") instead. A line that names the new tool too, as one explaining the rename, is left alone; `delegate` counts only in backticks, so "delegate to" as a verb does not.

## 2.441.0 — `get_command`

### Changed

- The agent's `delegate` tool is `get_command`: it gets another command's instructions, with their arguments, for the command that is running, which keeps going and still hands off when its part is over. With no command running it refuses, saying to hand the command off to run it, and where its file is to read it; an agent's name gets pointed to `subagent`. It no longer warns when the two commands' `allowed-tools` share no tool. Calls, `--tools`, `tools` in the settings and commands' `allowed-tools` by the old name still work.

## 2.440.0 — `handoff`

### Changed

- The agent's `report_scramjet_command_status` and `suggest_scramjet_next_steps` tools are one, `handoff`: in a command it ends the command's part with its status, summary and next steps as before; outside one it hands off the commands to run next, for you to accept or dismiss, and ends the turn there. Its result says whether each step runs in this session or a new one. Calls, `--tools`, `tools` in the settings and commands' `allowed-tools` by the old names still work.

## 2.439.0 — Commits in the sandbox

### Changed

- In `workspace-write`, commands can commit, switch branches and stash: the project's `.git` is writable but for `.git/hooks` and `.git/config`, which stay read-only as in Claude Code's sandbox, with `.scramjet` and `.agents` (the same for a directory added with `--add-dir`, and a writing subagent's). `git config`, `git remote add` and `git branch -u` are still refused; `/add-dir .git` allows them, as it allowed commits before. Where `.git` has no `hooks` or `config`, all of it stays read-only. SECURITY.md says what this gives up: the history is no longer protected, and Git can still run what a command leaves in the project.

## 2.438.0 — The sandbox no longer keeps `.claude` read-only

### Changed

- In `workspace-write`, commands, `write` and `edit` may change the project's `.claude` again (and that of a directory added with `--add-dir`, and a writing subagent's); `.git`, `.scramjet` and `.agents` stay read-only. Claude Code's files are read only once turned on in `/settings`, and SECURITY.md says what a command writing there can do then.

## 2.437.0 — Claude Code's files told of once

### Added

- The first start that finds Claude Code's skills, commands, instructions, agents, plugins or memory while they are off says once which were found and that /settings → Claude Code's files turns them on.

## 2.436.0 — Claude Code's agents named by their source

### Changed

- Claude Code's agents from `~/.claude/agents` and `.claude/agents` are now `claude:NAME`, so the agent's list of subagents shows where each comes from, as their commands' `/claude:NAME` does. One no longer replaces a Scramjet agent of the same name: both are there.

## 2.435.0 — Claude Code's commands named by their source

### Changed

- Claude Code's commands from `.claude/commands` and `~/.claude/commands` are now `/claude:NAME` (one in a subdirectory `/claude:DIR:NAME`), so the `/` list shows where each comes from; typing `/NAME` still finds it there, and Tab takes it. A plugin's stay `/PLUGIN:NAME`.

## 2.434.0 — Claude Code's memory of the project

### Added

- `/settings` → Claude Code's files → Memory (`claudeCode.memory`, off by default) gives the agent the `MEMORY.md` Claude Code keeps for the project in `~/.claude/projects`, as Claude Code loads it: its first 200 lines, within 25,000 bytes, with a warning when more is left out. A worktree shares its repository's. Scramjet only reads it.

## 2.433.0 — Claude Code's files, off until turned on

### Changed

- Claude Code's own files are no longer read unless you turn them on: its skills, commands, instructions (`~/.claude/CLAUDE.md`, `.claude/CLAUDE.md`, rules, `@` imports and the files a file worked on brings in), agents and enabled plugins each have a row in `/settings` → Claude Code's files, saying how many it finds, and changing one loads them at once (`claudeCode` in the settings). A project's `CLAUDE.md`, `CLAUDE.local.md` and `AGENTS.md`, `.agents/skills` and `--plugin-dir` load as before; with instructions off, a `CLAUDE.md` is sent as it is, its `@` lines and comments included.

## 2.432.0 — Copying a selection as markdown

### Added

- Text selected in a reply is copied as the markdown it was written in: the marks for bold, code and links within it, and those of a heading, list, code block or table selected whole (a table's pipes rather than its box drawing). Prompts and tool output copy as shown. `copyMarkdown: false`, or Copy as markdown in `/settings`, copies the text as shown.

## 2.431.0 — Going back without a question

### Changed

- `/tree` no longer asks whether to summarize the branch it leaves: Enter goes back without a summary, Shift+S goes back with one, and Shift+P with your own instructions for it. Its `/settings` row goes, and `branchSummary.skipPrompt` is still read but changes nothing.
- Escape (or Ctrl-C) before any reply puts the prompt back in the editor, before what was queued, and takes it out of the conversation, as Claude Code does; the stopped turn stays in `/tree` as a branch left.

## 2.430.1 — Compaction after a reasoning-only summary

### Fixed

- A compaction summary that comes back as reasoning only is asked for once more without reasoning, instead of failing.
- After an automatic compaction fails within a turn, it is tried again once the context has grown by a twentieth of the window, up to three times a turn, instead of never until the next prompt.

## 2.430.0 — Unreleased skills as /NAME taken out

## 2.429.0 — Unreleased /rewind taken out

## 2.428.0 — Unreleased plan mode taken out

## 2.427.0 — Unreleased tools taken out

## 2.426.0 — Unreleased permission options taken out

## 2.425.0 — Unreleased background commands taken out

## 2.424.0 — Unreleased options taken out

## 2.423.0 — Unreleased hooks taken out

## 2.422.0 — Unreleased settings taken out

## 2.421.0 — Unreleased commands and keys taken out

## 2.420.0 — Unreleased commands taken out

## 2.419.0 — Unreleased commands taken out

## 2.417.0 — `--name`

### Added

- `-n NAME` or `--name NAME` names the session as `/rename` does, as Claude Code's: a new one, the one `-c` or `--resume ID` continues, or the one `-r`'s list picks. The name shows in the footer, the terminal's title and `/resume`.

## 2.413.0 — `--plugin-dir`

### Added

- `--plugin-dir DIR`, Claude Code's: loads a directory for this run only (repeatable), as a command set when it has a `set.yaml`, else as a Claude Code plugin, in place of an installed set or plugin of the same name; `scramjet --plugin-dir ~/repos/mach12` tries a checkout without installing it.

## 2.412.0 — `--resume ID`

### Added

- `-r ID` (`--resume ID`) resumes the session whose id starts with ID, or a `.jsonl` file, as Claude Code's `--resume` does, and works with `-p`, so `scramjet -p --resume ID 'follow-up'` scripts run unchanged; `-r` without one still opens the list. A word that is not digits and dashes is still the first prompt.

## 2.411.0 — `--no-session-persistence`

### Added

- `--no-session-persistence`, Claude Code's name for `--no-session`.

## 2.410.0 — Claude Code's tool names in `--tools`

### Changed

- `--tools` takes Claude Code's tool names (`Bash`, `Read`, `Edit`, `Glob`…), names separated by spaces as well as commas, and `default` for the tools the agent has without it.

## 2.409.0 — `--max-budget-usd` for `-p`

### Added

- `--max-budget-usd AMOUNT` bounds what a `-p` run spends, as Claude Code's does: once its requests, subagents' and compactions' included, cost AMOUNT dollars or more, it stops with `reached max budget ($AMOUNT)` before the next request to the model and exits 1; `--output-format json` says `error_max_budget_usd`. Responses of a model no prices apply to, as a local proxy's often are, are not counted, and a notice says so once.

## 2.408.0 — `--output-format stream-json` for `-p`

### Added

- `-p --output-format stream-json` prints a JSON line as each thing happens, as Claude Code's does: first `system` `init` (`cwd`, `session_id`, `model`, `tools`), then an `assistant` line for each text, thinking or `tool_use` block of a reply and a `user` line for each `tool_result`, and last the `result` object `json` prints. `--verbose`, which Claude Code needs with it, is accepted and not needed.

## 2.407.0 — `--output-format json` for `-p`

### Added

- `-p --output-format json` prints the run's result as one JSON object on stdout once it ends, as Claude Code's does: `type` `result`, `subtype` (`success`, `error_max_turns` or `error_during_execution`), `is_error`, `duration_ms`, `num_turns`, `result` (the last reply's text) or `errors`, `session_id`, `total_cost_usd` and `usage`. The replies then show on stderr with the tool calls. `stream-json` is not in yet.

## 2.406.0 — `--max-turns` for `-p`

### Added

- `--max-turns N` bounds a `-p` run, as Claude Code's does: before a request to the model past the Nth, counted over all the run's messages, it stops with `reached max turns (N)` and exits 1. The last reply's tool calls run first; subagents' requests and compactions are not counted.

## 2.405.1 — A Claude Code plugin's skills as its marketplace lists them

### Fixed

- A Claude Code plugin whose marketplace entry lists its skills, as Anthropic's `document-skills` does (`xlsx`, `docx`, `pptx`, `pdf`), now offers only those, as Claude Code does, instead of every skill in its `skills` directory. Skill directories a plugin's `plugin.json` lists are looked in too.

## 2.405.0 — A Claude Code plugin's broken file no longer warned of at every start

### Changed

- A file in one of Claude Code's plugins that cannot be read (such as an agent whose frontmatter is not valid YAML) is no longer warned of at each start, as you cannot fix a plugin's cache and Claude Code skips such a file quietly too. `/settings`' Installed still shows it. A problem in Claude Code's own plugin lists is still said at start.

## 2.404.0 — Told when the sandbox cannot keep .git read-only

### Added

- On a drive that ignores case (WSL's `/mnt/c`), a sandbox that starts (or `/sandbox` turning one on) warns that commands can change the project's `.git`, `.claude`, `.scramjet` or `.agents` through other spellings of their names; each spelling is tried in the sandbox first, so a drive where the protection holds gets no warning.

## 2.402.3 — Protected names under a grant above the project

### Fixed

- On a drive that ignores case, `write` and `edit` refuse a missing `.claude`, `.scramjet`, `.agents` or `.git` of the project also when the path spells the project's directory otherwise (`PROJ` for `proj`) through a writable directory granted above it.

## 2.402.2 — Protected directories under other spellings of their names

### Fixed

- In `workspace-write` on a drive that ignores case (WSL's `/mnt/c`), `write` and `edit` refuse the project's `.claude`, `.scramjet`, `.agents` and `.git` under other spellings too (`.CLAUDE`, `CLAUDE~1`); commands there still reach them (SECURITY.md says so).

## 2.402.1 — `write` and `edit` keep a missing `.claude` out

### Fixed

- In `workspace-write`, `write` and `edit` refuse to create the project's `.claude`, `.scramjet`, `.agents` or `.git` when it does not exist yet, as they refuse to change it when it does; on Linux a command can still create one (SECURITY.md says so).

## 2.402.0 — The sandbox keeps `.claude` read-only

### Changed

- `workspace-write` keeps the project's `.claude` read-only, as its `.git`, `.scramjet` and `.agents`: the Claude Code commands, agents, skills, rules and plugin settings Scramjet reads from it can no longer be changed by a sandboxed command, `write` or `edit` (or a subagent that writes). `/add-dir` and `allowWrite` directories keep theirs too; grant `.claude` by name to let the agent change it.

## 2.400.0 — Claude Code's plugins

### Added

- Claude Code's installed plugins that its settings turn on are loaded: their commands run as `/PLUGIN:NAME`, as Claude Code runs them, and their agents and skills are there as `PLUGIN:NAME`. `scramjet list` and `/settings` show them with the command sets.

### Fixed

- Agents, skills and Claude Code commands whose frontmatter is not valid YAML (a description holding `: `, as several of Claude Code's own plugins' agents have) load as in Claude Code, their values quoted, rather than being skipped.

## 2.398.0 — Claude Code's skills as Claude Code runs them

### Added

- `/skill:NAME` for a skill of `.claude/skills` or `~/.claude/skills` now works as in Claude Code: its arguments go where `$ARGUMENTS`, `$0` or its `arguments` names say (else after it as `ARGUMENTS: …`), `${CLAUDE_SKILL_DIR}`, `${CLAUDE_PROJECT_DIR}`, `${CLAUDE_SESSION_ID}` and `${CLAUDE_EFFORT}` are replaced, and its `` !`command` `` lines run first, as a Claude Code command's do. Skills of other places are sent as before.

## 2.397.0 — Claude Code's command variables

### Added

- A Claude Code command's `${CLAUDE_PROJECT_DIR}`, `${CLAUDE_SESSION_ID}` and `${CLAUDE_EFFORT}` are now replaced, as in Claude Code, by the project's directory, the session's id and the reasoning effort (`high` when none is set), also within its `` !`command` `` lines.

## 2.396.0 — Claude Code's commands run their shell commands

### Added

- A Claude Code command's `` !`command` `` lines and ```` ```! ```` blocks now run when you type its `/NAME`, as in Claude Code, and the prompt sent holds what each printed. They run one after another as the agent's commands do: in the sandbox when it is on, after asking under `--ask`. An argument you type is never run (`!` in it is escaped, as Claude Code escapes it). If a command fails or you deny it, the prompt is not sent, and a notice says which and why.
- The full screen shows such a prompt's text once its commands have run (Ctrl+O shows it whole); a prompt that was not sent shows as typed only.

## 2.395.0 — Claude Code's subagents

### Added

- Claude Code's agents are subagents here too: the `.md` files of `~/.claude/agents` (or `CLAUDE_CONFIG_DIR`'s) with your own agents, and of `.claude/agents` in the project and the directories above it up to its Git root with the project's, each named by its frontmatter's `name`, subdirectories included. Scramjet's own agent of a name wins over Claude Code's, and a project's over yours. Project ones still need your approval once.
- An agent file's `tools` and `disallowedTools` may be a list, as Claude Code takes them, `"*"` meaning the default tools; `model: inherit` runs on the main agent's model, and a model no provider offers by that name, such as `haiku` or `sonnet`, names the newest of that family, the main agent's provider's first.

## 2.394.0 — Claude Code's rules for subagents' files

### Added

- Subagents now get the rules whose `paths` match the files they read, write or edit, and the `CLAUDE.md`, `.claude/CLAUDE.md`, `CLAUDE.local.md` and rules of the directories down to them, as the main agent does since 2.393.0 and as Claude Code's subagents do. Each comes once in that subagent's conversation, and a notice names the subagent and what it loaded.

## 2.393.0 — Claude Code's rules for the files worked on

### Added

- Claude Code's rules whose frontmatter gives `paths` are no longer left out: once the agent reads, writes or edits a file they match, they are added to the conversation, as Claude Code adds them. So are the `CLAUDE.md`, `.claude/CLAUDE.md`, `CLAUDE.local.md` and rules of the directories between the project and that file. Each comes once in a conversation, and a notice says which were loaded.

## 2.392.0 — Claude Code's imports and comments

### Added

- `@path` imports in `CLAUDE.md`, `CLAUDE.local.md` and Claude Code's rules are followed as Claude Code follows them: the file named (relative to the importing file, absolute or `~/`) is read right after the file importing it, with its own imports, up to four hops, and each file once. A `CLAUDE.md` holding only `@AGENTS.md` no longer adds anything twice.
- Block-level HTML comments (`<!-- … -->` on lines of their own, outside code) are left out of those files, as Claude Code leaves them out, so notes for maintainers cost no context.

## 2.391.0 — Claude Code's instructions files

### Added

- Claude Code's other instruction files are read as context files: your `~/.claude/CLAUDE.md` and the rules in `~/.claude/rules`, then in the project and each directory above it `.claude/CLAUDE.md` after its `CLAUDE.md`, and the `.md` files under its `.claude/rules` (frontmatter left out) last. A rule whose frontmatter gives `paths` is not read yet. `--bare` leaves out `~/.claude`, `--no-context-files` all of them.
- Claude Code's `CLAUDE_CONFIG_DIR` is followed: where it is set, its directory is read in place of `~/.claude` (skills, commands, `CLAUDE.md`, rules), and its `.credentials.json` is hidden with the other credential stores.

## 2.390.0 — Claude Code's commands

### Added

- Claude Code's commands run here too: each `.md` file of the project's `.claude/commands` (and of the directories above it up to the Git root) and of your `~/.claude/commands` is `/NAME`, one in a subdirectory `/DIR:NAME`, its arguments filled in as Claude Code fills them (`$ARGUMENTS`, `$0`, `$ARGUMENTS[1]`, named `arguments`). The banner lists them under `[Commands]`, and the `/` list and ACP clients with the other commands. `--bare` leaves out `~/.claude/commands`.

## 2.389.0 — Claude Code's skills

### Added

- Skills are also read from Claude Code's places: the project's `.claude/skills` (and those of the directories above it up to the Git root) and your `~/.claude/skills`, after `.agents/skills` at each level. `--bare` leaves out `~/.claude/skills`.

### Fixed

- A skill kept twice with the same `SKILL.md`, as a project keeping copies for both Codex and Claude Code does, is no longer reported as a name already loaded.

## 2.385.0 — Claude Code's alwaysThinkingEnabled

### Added

- Claude Code's `alwaysThinkingEnabled` setting: `false` starts sessions with thinking off, whatever `effortLevel` says, until you choose a level.

## 2.381.0 — Claude Code's model in the settings

### Added

- Claude Code's `model` setting: an id, `provider/id` or one of its aliases (`sonnet`, `opus`, `haiku`, `best`, `opusplan`, `default`, with or without `[1m]`) names the model new sessions start with, found as `--model` finds one (`sonnet`: the newest Sonnet the providers offer). It is read before `defaultModel`, and when it is set, choosing a model saves the choice there.

## 2.378.0 — Claude Code's effortLevel in the settings

### Changed

- The settings' thinking level is read as Claude Code's `effortLevel`, so a settings file written with Claude Code's name starts sessions at that level; Scramjet's `defaultThinkingLevel` is still read when there is no `effortLevel`. Shift+Tab, `/effort` and the ACP thinking option now save `effortLevel`, replacing a `defaultThinkingLevel` in the file.

## 2.371.0 — /loop

### Added

- `/loop [INTERVAL] PROMPT` sends a prompt now and again each interval while the full screen waits for you, as Claude Code's does: `/loop 5m check the deploy`, or `/loop run the tests every 20m`, 10 minutes when no interval is given. The footer says `loop every 5m`; `/loop` says when it runs next, `/loop stop` ends it, and it ends with the session or after 7 days.

## 2.362.0 — /goal

### Added

- `/goal CONDITION` gives the agent a goal, as Claude Code's does: after each turn that ends by itself, the model is asked whether the conversation shows it met, and until it is, the reason goes back to the agent and the work goes on. `/goal` says the goal, `/goal clear` clears it, and Escape stops the work.

## 2.360.0 — /theme

### Added

- `/theme` changes the theme, as Claude Code's does: alone it opens the list of themes `/settings` has (New theme… among them), and `/theme NAME` uses one by name. Either saves it as your `theme`.

## 2.358.0 — /effort

### Added

- `/effort LEVEL` sets the thinking level by name, as in Claude Code, and saves it as the default, as Shift+Tab does; `/effort` alone lists the levels the model takes, on the full screen to pick one.

## 2.349.1 — A timed-out command's orphans named

### Fixed

- A timed-out command's list of what was still running now also names programs it left in the background whose parent had ended, such as `(server &)`; they were stopped with the rest but not listed.

## 2.349.0 — What a timed-out command was still running

### Changed

- A command the agent runs that times out now says, after `Command timed out after Ns`, which of its programs were still running when it was stopped (`sleep 31`, `tail -3`), so the agent sees which part hung, and that a `| tail` held back its output, instead of guessing; the shell itself is left out. Hung commands in real sessions each cost the full 30 minutes, then the agent had only that line to go on.

## 2.348.0 — A file in /tmp the sandbox's commands do not see

### Changed

- On Linux, a sandboxed command that fails naming a file in your `/tmp`, which the sandbox's private `/tmp` does not show it, is now told so after its output: `read`, `grep`, `find` and `ls` reach the file, and the main agent can ask for its directory with `request_permissions`, while a subagent says so in its result, so that the file can be put where commands see it. A subagent checking a dump its parent left in `/tmp` took the file for missing.

## 2.347.8 — Lazy lines in a quote

### Fixed

- In a reply, a line indented four columns after a quoted table, without its `>`, now shows as code in the quote, as in Scramjet, where it was plain text; the lines after it stay in the quote too.
- Lines without their `>` after a quoted heading or rule now go on in the quote, and keep their indent, as Scramjet shows them; a code block that closes with its quote no longer shows an empty quote line before its closing fence.

## 2.347.7 — One note for a refused write

### Fixed

- In the sandbox, a `git` command (or another that uses logins, such as `gh` or `ssh`) that failed on a write the sandbox refused, as `git checkout` on the read-only `.git`, told the agent both that the write was refused and that the credential stores are hidden and a login may be why. It now gets only the note about the refused write, which is the cause.

## 2.347.6 — A quoted table that ends without a blank quote line

### Fixed

- A table inside a quote (`> | a |` lines) vanished from a reply when the quote ended without a `>` blank line, as before a blank line, a list or a heading; it now shows, and a line after it without its `>` goes on in the quote as Scramjet shows it, not as one of the table's rows.
- A quoted table's quote style no longer runs into the text after the quote, and holds after a header cell's bold.

## 2.347.5 — A refused write behind a pipe

### Fixed

- In the sandbox, a command whose refused write was piped through `tail` or `head`, and so ended well, got no reminder that the agent can ask for the write; it now does when an error message says "Read-only file system" (on macOS "Operation not permitted").

## 2.347.4 — A list item opening a quote

### Fixed

- A list item whose text starts with a quote (`- > text`) showed the `>` as typed; it now shows the quote's border after the bullet, and the quote's later lines under it, as Scramjet does.

## 2.347.3 — A long report's status row

### Fixed

- A report taller than the screen (What's new, `/changelog`, `/usage`, `/context`, `/system-prompt`) said "N more lines below · PgDn to go back" under it from the start, as if you had scrolled away from somewhere; it now says only how many lines are below, its keys being in the row under it.

## 2.347.2 — A closed terminal no longer crashes Scramjet

### Fixed

- When the terminal under the full screen went away without sending Scramjet a hangup signal (its input ended and writes to it failed), Scramjet crashed with a core dump while leaving the screen, and could leave a command the agent was running still going. It now ends the session as when you quit: the command is stopped and the unsent prompt kept as a draft.

## 2.347.1 — Leftovers of ended runs removed

### Fixed

- A run that was killed or crashed no longer leaves its private directories in the temporary directory for good: the next start removes the sandbox's `/tmp` (`scramjet-tmp-…`, which may hold whatever the agent saved there) and the sessions of a `--no-session` run (`scramjet-unsaved-…`) of runs that have ended. A running Scramjet's, older versions' included, are left alone.

## 2.347.0 — The file tools in the sandbox's /tmp

### Changed

- On Linux, in the sandbox, the `read`, `write`, `edit`, `ls`, `grep` and `find` tools now share the agent's private `/tmp` with its commands: a screenshot or file a command saves under `/tmp` can be read, and a script `write` puts there runs in the next command, even in a `read-only` sandbox. A path under `/tmp` the private one does not hold is still read from yours.

## 2.346.0 — A sandbox's /tmp kept between commands

### Changed

- On Linux, the sandbox's `/tmp` is now kept from one of an agent's commands to the next, where each command had a fresh, empty one: a script an agent writes to `/tmp` and runs in its next command is still there. It stays private: your `/tmp` and its sockets remain hidden, each subagent has its own, and it is removed when the agent ends. The `read`, `write` and `edit` tools still see your `/tmp`, not it.

## 2.345.1 — A request no provider answers ends

### Fixed

- A model request whose connection was made but never answered waited forever, with nothing on screen to say so, and an unattended turn stalled until someone looked. Now a connection not made within 30 seconds, or a request whose response has not begun within 10 minutes (the limit a stream that stops already had), fails as a network failure does and is retried.

## 2.345.0 — A cut command's output kept whole

### Changed

- A command whose output is too long to show the agent whole (over 2,000 lines or 50 KB) has all of it saved to a file in the temporary directory (its first 64 MB at most), named in the note on what was cut, so the agent can `read` the start it lost, as in Scramjet 1. Before, the start was gone: `cat` of a long file showed the agent only its end.

## 2.344.9 — Summaries in the cost

### Fixed

- The session's cost in the footer and `/usage` count the requests that compaction and `/tree`'s branch summaries make, which they left out: each compaction or summary saves its requests' tokens and cost with it.

## 2.344.8 — Styles across a paragraph's lines

### Fixed

- Bold, italic, struck text and code spans that a reply opens on one line of a paragraph and closes on a later one are styled, as in Scramjet, instead of showing their markers as typed; a code span's line break shows as a space. A span left open waits for the paragraph's next line before it shows.

## 2.344.7 — Five minutes' cache writes priced

### Fixed

- With `--cache-retention short`, a Claude model from a catalog or OpenRouter's list no longer prices its five-minute cache writes at the hour's rate: their `cacheWrite` is now five minutes' rate as in a `models.json`, and the reply's own split, or the retention asked for, decides which writes cost the hour's.

## 2.344.6 — An hour's cache writes priced

### Fixed

- A Claude reply's cache writes kept for an hour, which Scramjet asks for, now cost twice the input rate, as Anthropic and Bedrock charge them; a `models.json` card's `cacheWrite` (five minutes' 1.25 times) had priced them about 40% low.

## 2.344.5 — MCP tools after a model switch

### Fixed

- Switching to a model with a smaller context window now takes MCP tools out of the tool list when they no longer fit in its 2%, and switching back offers them again; before, the first model's set stayed until `/reload`.

## 2.344.4 — tmux in a sandboxed /tmp project

### Fixed

- On Linux, a sandboxed command in a project at `/tmp` itself (or `/`) can start tmux too, in a socket directory of its own apart from your servers; before, it still failed there as it did everywhere before 2.344.3.

## 2.344.3 — tmux in the sandbox

### Fixed

- On Linux, a command in a subagent's sandbox or the main agent's `--sandbox` can start tmux: it gets its own socket directory in the sandbox's private `/tmp`, apart from your servers, where before it failed with "Read-only file system".

## 2.344.2 — A reply kept whole after Ctrl+Z

### Fixed

- In `-p` on a terminal, a reply whose stream lost a part is no longer rewritten over the shell's lines when you stopped Scramjet with Ctrl+Z and continued it with `fg` while it streamed: the full reply follows what was shown, as when it has scrolled away.

## 2.344.1 — A list's keys on a short screen

### Fixed

- On a short terminal, a list such as `/resume` or `/hotkeys` now keeps its keys on a second line while one row stays in view, so the last ones (`Ctrl+D delete`, `Esc close`) show, where before they were cut whenever fewer than three rows fit.

## 2.344.0 — Grants kept with the project's sandbox

### Changed

- A write you allow "Always for this project" when the agent asks is now kept in the project's sandbox, as `/sandbox` keeps a directory made writable there: it shows as "(set here)" under Also writable, Ctrl+R forgets it with the project's other rows, and Ctrl+S takes it into every project's default. Directories kept before in `sandbox-grants.json` move there at the project's next start, and the file goes once empty.

## 2.343.0 — A refused write points to asking

### Changed

- In the sandbox, a command that fails on a write the sandbox refused ("Read-only file system", such as a tool's cache in your home directory) now tells the agent it can ask you for that directory with `request_permissions`, rather than leaving it to work around the failure.

## 2.342.3 — The ACP guide followed

### Fixed

- When the agent asks to write in one directory and is not asked or is denied, it is told the directory "stays" read-only, not "stay".

## 2.342.2 — A refused long wait said

### Fixed

- A request that fails because the provider's Retry-After is longer than `retry.provider.maxRetryDelayMs` allows says so, with both waits, rather than showing only the provider's error.

## 2.342.1 — allowWrite on /reload

### Fixed

- `/reload` (and ACP's reload) applies `sandbox.filesystem.allowWrite` again: a directory added to it, or made since the start, becomes writable, and one taken out of it is read-only again; before, both waited for a restart.

## 2.342.0 — Mistyped settings named

### Changed

- A `settings.json` key that mistypes one Scramjet reads (`defaultModle`, `Theme`, `compaction.reserveToken`, `sandbox.filesystem.alowWrite`) is warned of at start, with the one meant; Scramjet 1's keys and others near none still pass.

## 2.341.0 — The providers guide followed

### Changed

- A `models.json` key that mistypes one Scramjet reads (`contextWindw`, `base_url`, `modelOverides`, `cost.inptu`) is warned of at start and by `--list-models`, with the one meant; other keys it does not read still pass, as in Scramjet 1.
- An `api` Scramjet does not take names the three it does, and the one meant when it is mistyped, also for a provider that asks its server for its models, which said it had no `api`.

## 2.340.7 — The install guide followed

### Fixed

- The installers, given a `SCRAMJET_VERSION` that was never released (not every version in this changelog is), say so and where the releases are listed, rather than failing with a bare HTTP 404.

## 2.340.6 — The command sets guide followed

### Fixed

- `scramjet remove NAME` takes a command set by the name `scramjet list` shows, its `set.yaml`'s, as well as by its directory's name, and says that name when it removes it; installing a second set of the same name is refused by that name too.
- `scramjet install` and `remove` name a `file://` package as you typed it, not as `git:localhost/…`.

## 2.340.5 — The import from Scramjet 1 followed

### Fixed

- `scramjet import` leaves out a theme Scramjet 1 had built in and Scramjet does not (`dark`, `light`, `pi-dark`), saying so, so the theme follows the terminal's background rather than falling back to `terminal-colors`.
- It no longer keeps `skills` and `themes` entries inside Scramjet 1's own `skills/` and `themes/`, which it copies here, so a skill is not loaded twice; and it writes relative paths without `./` and `..` (`~/sets/myset`, not `~/.scramjet/agent/../../sets/myset`).
- A provider entry it leaves for want of a `baseUrl` or an `api` is said to lack them, no longer called one of Scramjet 1's built-in providers.
- `--mode rpc` points to `scramjet acp`, Scramjet's RPC mode, rather than saying it is not in yet. The migration guide is in sections and lists.

## 2.340.4 — A `!!` command's block is dim

### Fixed

- A command run with `!!`, whose output the agent does not see, now shows its `$ command` line dim as well as its rules, as in Scramjet 1, so it no longer looks like a `!` command's.

## 2.340.3 — A subagent's title without the default scope

### Fixed

- A subagent's box no longer titles an agent `[user]` when the call gave no scope: the default said nothing of a command set's agents, such as a project set's, whose row says where each came from. A scope the call gives still shows.

## 2.340.2 — The AppArmor profile for Bubblewrap, checked

### Changed

- The troubleshooting guide's AppArmor profile, which lets Bubblewrap run on Ubuntu 23.10 and later, is now checked with each release on Ubuntu 24.04 (x86_64 and arm64), and the guide says so.

## 2.340.1 — "1 request" after a one-request answer

### Fixed

- The usage line after a printed answer (`-p`) says "1 request", not "1 requests".

## 2.340.0 — /login says how it saved a key

### Changed

- `/login`'s API key prompt names the other two forms it takes, an environment variable's name and `!command`, and its message says which one it saved. A name in capitals with an underscore that no variable here holds is warned of: requests would send the name itself as the key.

## 2.339.1 — The worktree sweep leaves the user's own worktrees

### Fixed

- Finishing a subagent's worktree that had been deleted by hand no longer drops git's record of the user's own worktrees whose directories are missing (on an unmounted drive, say); only that subagent's entry goes.

## 2.339.0 — Worktrees left by a run that ended are finished at the next start

### Added

- A subagent's worktree whose run ended first, its terminal closed or its process killed, is finished at the next start in that project, as the subagent's end would have: removed with its branch if unchanged, else kept and said once, with its path, branch and how to remove it. Before, it stayed with its branch until removed by hand.

## 2.338.0 — A subagent's box names the worktree it kept

### Added

- A subagent with `isolation: worktree` that leaves changes shows in its own box on the screen, and in `/export`, where its worktree and branch were kept and how to remove them once merged (a chain's under its last step); before, only the main agent's reply could say so. An unchanged worktree removed with files git ignores is said there too.

### Fixed

- A long warning or error in a subagent's box kept its colour only on its first row.

## 2.337.2 — The providers and editor guides in sections

### Changed

- The providers guide's long paragraphs are in sections and lists: `models.json`'s fields, the server's own list, catalogs' commands, `/login`'s subscriptions, API keys (with a table of the built-in providers and the model a new session takes of each), keys for `models.json` providers, and local models' steps.
- The editor (ACP) guide opens with what it does as a list, and shows a whole `~/.jetbrains/acp.json` for JetBrains IDEs.

## 2.337.1 — The configuration guide in sections

### Changed

- The configuration guide's sandbox part, one long paragraph, is in sections (the modes, the network, writable, hidden and readable paths, the reach, the sandbox screen, what it leaves out) with lists, and subagents have a section of their own; the themes, the theme editor's keys, the looks and the bottoms are lists.

## 2.337.0 — A short --help

### Changed

- `scramjet --help` is short: each option in a line, grouped, the commands, and where to read more; `scramjet --help-all` prints the full text it printed before, with the keys, the built-in commands and the main settings. A mistyped option shows the two usage lines and those two commands, not the whole help.

### Fixed

- `scramjet install --help`, `remove`, `update`, `list` and `catalog` with `--help` or `-h` print their usage; `install --help` looked for a directory named `--help`.

## 2.336.1 — A settings reference

### Added

- [The settings reference](docs/guide/settings.md) lists every key of `settings.json` with its values, its default and what it does, from the model and display to the sandbox, MCP servers and retries.

### Fixed

- `/settings`' Look row names all ten looks, `tinted` first; it named four, as before `tinted` became the default.

## 2.336.0 — A model's mistyped fields said

### Changed

- A model in a `models.json` whose `name`, `reasoning`, `input`, `contextWindow`, `maxTokens`, `maxInputTokens`, `thinkingLevelMap` or `cost` has the wrong type (`"contextWindow": "200000"`, a price written as text) is said at the start, naming the provider, the model and the field; the field is ignored and the model still offered. It was ignored in silence.

## 2.335.9 — Scramjet's own logo in the banner

### Changed

- The `logo` banner draws Scramjet's own logo, the one the README shows: the wordmark with its red italic "RS" past the `t`, and the version beside it without the separate "rs".

## 2.335.8 — npm's packages removed

### Changed

- The release no longer packs `@leanandmean/scramjet` for npm, which was never published: the one-line installers and `scramjet update self` install and update Scramjet on every platform. `update self` no longer checks for an npm install.

## 2.335.7 — The compatibility promise

### Added

- A compatibility guide (`docs/guide/compatibility.md`): an update keeps reading your settings, `models.json`, `auth.json`, key bindings, themes, `autonomy.yaml`, sessions and command sets, converting an old form rather than refusing it, from the first stable release on; what it does not cover (going back, what you see, Scramjet's own records, options, ACP's extensions). The README and the install guide link it, and the agent reads it with the other guides.
- The tests read the files of this version, kept in `tests/compatibility/2.335`, at every build: a later version that stops reading one of them fails them.

## 2.335.6 — Concepts, and a first command set

### Added

- A concepts guide (`docs/guide/concepts.md`): what commands, command sets, agents, skills, next steps and their four policies, `chain` and `pause`, autopilot, delegation and publications are, then a tutorial building a first set in a project: a reviewer agent, a review command offering a commit next, and a commit command that delegates the review. The README, getting started and the command-sets guide link it, and the agent reads it with the other guides.

## 2.335.5 — Security and privacy

### Added

- `SECURITY.md`: how to report a vulnerability privately, what the agent can do by default, what the sandbox guarantees on each system and what it does not, how credentials are kept, and what the release checks catch.
- A privacy note (`docs/guide/privacy.md`): Scramjet sends no telemetry; what each request to a model carries and where each provider is reached; the other requests Scramjet makes (model lists, models.dev, the daily release check, packages, `gh`, MCP servers); and what stays on your machine and how to delete it. The README and the troubleshooting guide link both, and the agent reads them with the other guides.

## 2.335.4 — Troubleshooting and uninstalling

### Added

- A troubleshooting guide (`docs/guide/troubleshooting.md`): the wrong `scramjet` on `PATH`, a missing model, providers' errors (keys, waits, certificates, proxies), Bubblewrap missing or refused by Ubuntu's AppArmor, keys a terminal keeps, pasting, MCP servers, missing commands, and reporting a problem without sharing a whole session.
- The installing guide says where Scramjet keeps its files and how to uninstall it, its files and subagents' worktrees included, leaving what Scramjet 1 still reads.

## 2.335.3 — Getting started

### Added

- A getting-started guide (`docs/guide/getting-started.md`), linked from the README: installing, connecting a model by each way `/login` offers, choosing what the agent may do, a first task, steering and queueing, Escape, undo and going back in the session tree (which leaves the agent's file changes to Git), resuming, and running Mach 12's workflow with its next steps. The agent reads it with the other guides when asked about Scramjet.

### Fixed

- The providers guide's link to `/login`'s section works again.

## 2.335.2 — Named Scramjet

### Changed

- The guides, `--help`, the program's messages and the bundled `scramjet` set's skills name the product Scramjet rather than Scramjet 2. Scramjet 1 is named only where upgrading or running both needs it (its files and names that still work, `scramjet import`, the files both read); the many "as in Scramjet 1" notes in `--help`, `/settings` and the guides are gone.

### Fixed

- The providers guide no longer says there are no built-in providers, and `scramjet import` no longer says so of a `models.json` entry that only changes one of Scramjet 1's: Anthropic, Google Gemini, OpenAI and OpenRouter are built in for an API key.

## 2.335.1 — A README for new users

### Changed

- The README, which the program carries for the agent's own questions about it, is written for someone new: what Scramjet does, with screenshots, a short section per feature linking to its guide, and up front that tool calls run without asking and outside a sandbox unless you choose `--ask` or `--sandbox`. Its Status, which heads each release's notes, now says macOS is used by several people, three people use Windows daily and a Raspberry Pi 5 runs the recent releases.

## 2.335.0 — Google Gemini with an API key

### Added

- `/login` lists Google Gemini under API keys: enter a Gemini API key and the models Google offers it are offered, as models.dev's public catalog describes them (windows, effort levels, prices), newest first, through Gemini's OpenAI-compatible Chat Completions; a new session takes the newest Gemini. Tool calls keep Gemini's thought signatures, which Gemini 3 and newer need to go on after a call. Gemini's thinking is not shown. `--api-key` with `--model google/…` uses a key for one run; a key in `GEMINI_API_KEY` alone does not set one up.

### Fixed

- `--list-models` with `--api-key` and `--model anthropic/…` (or `google/`, `openai/`, `openrouter/`) lists that provider's models for the key; before, it listed none.

## 2.334.0 — OpenAI with an API key

### Added

- `/login` lists OpenAI under API keys, beside Anthropic and OpenRouter: enter a key and the models OpenAI offers it are offered, as models.dev's public catalog describes them (windows, effort levels, prices), newest first; embedders, voices and models that take no tools are left out. `--api-key` with `--model openai/…` uses a key for one run. A key in `OPENAI_API_KEY` alone does not set one up.

### Fixed

- A new API key for Anthropic, OpenAI or OpenRouter saved in `/login` reads the provider's models again with it, so a wrong key is said at once; before, a list another key had read was offered again.

## 2.333.1 — `--api-key` for Anthropic or OpenRouter

### Fixed

- `--api-key` with `--model anthropic/…` or `openrouter/…` works with no saved key and alongside other providers: the key reads that provider's models before `--model` is looked up. Before, the run stopped at "no provider offers any model" or found no such model.
- A key given for the provider `--model` names is never sent to another provider whose model has that id (OpenRouter's `anthropic/…`): the run stops saying so.

## 2.333.0 — Anthropic and OpenRouter with an API key

### Added

- `/login` lists Anthropic and OpenRouter under API keys: enter a key and their models are offered as their servers list them, with no `models.json` to write; a new session takes the newest Sonnet. `--api-key` with `--model anthropic/…` uses a key for one run. A key in `ANTHROPIC_API_KEY` or `OPENROUTER_API_KEY` alone does not set one up.

### Changed

- With no models, the first start's message names the API-key path in `/login`.

## 2.332.2 — A fresh next step keeps the session's profile

### Fixed

- `scramjet acp`: a next step that starts a fresh session saves the session's profile in the new session too, so resuming or loading it runs with the profile (its instructions, tools, sandbox and model) rather than your own settings, and its grants stay with the session.

## 2.332.1 — A session profile keeps grants to itself

### Fixed

- `scramjet acp`: in a session with a profile, `request_permissions` no longer offers "Always for this project", which kept a runner's grant in your own `sandbox-grants.json` for every later session there; it grants for the session only. Where the profile sets the reach, it asks nothing and says the reach is fixed, as the `sandbox` extension already refused to change it.

## 2.332.0 — The whole sandbox screen over ACP

### Added

- `scramjet acp`: the `sandbox` extension shows and changes all that `/sandbox`'s screen does: the Hidden and Also readable lists, subagents' rows and their own lists, which rows this project sets, saving the sandbox for every project and resetting the project; each writable directory says where it comes from.

## 2.331.1 — Offline commands on macOS keep off the system's services

### Fixed

- macOS: with the network off and no sandbox, commands can no longer reach the network through the system's services (`open` of a URL, a job given to `launchctl submit`): every Mach service but user lookups and preferences is closed to them, as Linux hides `/run`'s sockets. Not yet tried on a user's Mac.

## 2.331.0 — A session profile's model and output limit

### Added

- `scramjet acp`: a session `profile` may also set the session's `model`, `thinkingLevel` and `maxTokens`; a model no provider offers refuses the session. A session with a profile never saves the model or level chosen for it in your settings or as the project's last-used model, so many sessions at once leave them alone.

### Changed

- `--max-output-tokens`, and a profile's `maxTokens`, are capped at the model's own output limit where it is known, rather than sent above it.

## 2.330.0 — Session profiles over ACP

### Added

- `scramjet acp`: a session `profile` in `session/new`'s `_meta` gives that session its own instructions, tools and sandboxed reach (read-only paths, writable directories, network), saved with the session and applied again when it is resumed; the result says the sandbox it got. See the ACP guide.

## 2.329.0 — Undo and redo keys that reach

### Changed

- Undo is shown as Ctrl+_ (Ctrl+Shift+-), which Windows Terminal lets through where it keeps Ctrl+- for its font, and also answers Ctrl+Shift+- in terminals that tell it from Ctrl+_; redo is shown as Ctrl+6, as Windows Terminal keeps Ctrl+Shift+6 (Ctrl+^) for a new tab.
- On native Windows, Ctrl+Z undoes in the prompt, as it does in Windows' other programs.
- Ctrl+Z, where it suspends, says that the shell's `fg` brings Scramjet 2 back.

### Fixed

- On native Windows, Ctrl+Z in the full screen no longer ends Scramjet 2: the console's input was read as the standard library reads it, which takes a Ctrl+Z as the end of input.

## 2.328.0 — Redo in the prompt

### Added

- Ctrl+^ (Ctrl+6 in most terminals) redoes what Ctrl+- undid in the prompt, until you edit it again; what undo took back is kept with the prompt when you leave, so redo works after resuming too. `/hotkeys` lists it as `tui.editor.redo`.

## 2.327.0 — The prompt kept with its session

### Added

- The prompt you are typing is no longer lost when you leave: it is kept with its session a few seconds after each change and at every exit (Ctrl+C, Ctrl+D, the terminal closing), and resuming the session (`-c`, `-r`, `/resume`) brings it back, with its undo steps. Leaving with Ctrl+C or Ctrl+D right after Ctrl+C cleared the prompt keeps the prompt it cleared, and `-c` also continues a new session whose prompt was never sent.

### Changed

- Undo keeps the last 200 steps of a prompt (at most 2 MB of text), dropping the oldest, where it kept every step.

## 2.326.3 — The home directory through a symlink, and MCP servers that end at start

### Fixed

- When the home directory is reached through a symlink (`HOME` naming a link, as macOS's `/var` is one), a project under it no longer takes the home directory's `~/.agents/skills` as its own, and `--bare` now leaves out its `AGENTS.md` and `CLAUDE.md` there too.
- An MCP server that ends as it starts is now said to have ended, with what it wrote, also on a busy machine, rather than "did not answer as an MCP server".

## 2.326.2 — What a subagent's removed worktree held

### Fixed

- A subagent's worktree that changed nothing git tracks is still removed, as in Claude Code, but when files git ignores were in it (an ignored `out/`, a `.env`, build output) the main agent is now told which went with it, rather than finding them gone.

## 2.326.1 — Review of the sandbox's reaches and subagents' writes, fixed

### Fixed

- With `blockReadsOutsideWorkingDirectories`, a project that is itself a directory the reach hides (Scramjet started in the home directory, or a top-level `/workspace` with `"minimal"`) is no longer empty to the agent, and `allowRead` or `/add-dir` naming such a directory (`/scratch`) now opens it.
- A subagent that may write, working in a directory above the project (`cwd: ".."` with that directory writable), can no longer write the project's `.git`, `.scramjet` or `.agents`, nor a project the main agent keeps read-only: it gets read-only tools and is told why.
- A subagent chain's later `isolation: worktree` step whose `cwd` is in another repository now fails with why, rather than working in the first repository's worktree.
- On macOS, commands no longer fail to start in another directory when Scramjet was started by a relative path (`./scramjet`).

## 2.326.0 — Network off without a sandbox

### Changed

- `/sandbox`'s Network row now works with no sandbox too, on Linux and macOS: off keeps the agent's commands from the internet, the local network and this machine's own servers while they still change any file, and the model is told. `sandbox.network: false` in the settings now does so without a sandbox as well, said at every start; `/sandbox network on` (or the row) puts commands back on it. ACP's `sandbox` answers `network` as a boolean then, not null.

## 2.325.1 — Also writable without a sandbox, fixed

### Fixed

- Without a sandbox and with Can read hiding nothing, an `allowWrite` directory that does not exist no longer warns "not writable" at every start: everything is writable then.
- `/sandbox remove` without a sandbox says the directory is hidden again where Can read hides it, and that everything stays writable where it hides nothing, rather than "read-only again".

## 2.325.0 — Also writable without a sandbox

### Changed

- With no sandbox and Can read keeping the agent to the project or the system, `allowWrite`'s directories, `--add-dir`'s, `/add-dir`'s and those added on `/sandbox`'s Also writable rows stay readable and writable to commands and the file tools, where Can read would hide them: `uv run` can write `~/.cache/uv` once it is listed. `/sandbox` shows the Also writable rows in that case too.

## 2.324.1 — The read limit without a sandbox, fixed

### Fixed

- With `/sandbox`'s Can read keeping commands to it without a sandbox (2.324.0), `hideCredentials` decides again whether credential variables and stores are hidden: the read limit alone no longer took `GH_TOKEN` and the like from commands, nor kept `allowRead` from re-opening `~/.config/gh`. In a project that is a linked worktree, git works again (its repository's Git directories stay readable), and tmux starts servers again.
- Re-opening `/mnt/wslg` (`allowRead`) in a hidden `/mnt` no longer shows commands WSL's second mount of the whole filesystem at `/mnt/wslg/distro`, without a sandbox or in one.

## 2.324.0 — Commands keep to the read limit without a sandbox

### Changed

- On Linux and macOS, `/sandbox`'s Can read (`blockReadsOutsideWorkingDirectories`) now keeps commands to it also when the agent can change anything: what it leaves out is hidden from them as from read, grep and find, and stays unchanged; the rest stays writable. Only on Windows does the row still say "read, grep and find only".

## 2.323.0 — Headings that read as headings

### Changed

- In `/settings`, `/login`, `/model`'s list of all models, `/hotkeys`, Installed, Next steps and Publishing, headings are bold in the theme's heading color with a blank line above, and the rows under them are indented.

### Fixed

- A list scrolled through its headings no longer shows a heading without any of its rows: one scrolled away shows above its rows, and one with no room for a row under it waits until there is.

## 2.322.0 — The sandbox remembered per project

### Changed

- What you change in `/sandbox` is remembered for the project: the next session there, a resumed one too, starts with it, and `/reload` keeps it. Only the rows changed there are kept, marked "(set here)" (a default's path taken out shows as "taken out here", to put back); the others follow the default, so a default changed later reaches them. Kept beside your settings in `sandbox-projects.json`, never in the repository.
- Ctrl+R in `/sandbox` resets the project to the defaults, once confirmed; Ctrl+S saves the sandbox as every project's default, and the project then follows it. Also writable's Add… makes a directory writable in this project, where `/add-dir` stays for the session.

## 2.321.0 — One sandbox screen

### Changed

- `/sandbox` is one screen for the whole sandbox, in plain rows: Can change (nothing, this project, anything), Can read, Network, the lists Also writable, Hidden and Also readable (Add… and Enter to take one out), and Subagents with the same rows. Every change applies at once, what the agent can read too; Ctrl+S saves it as every project's default. `/permissions` opens it as well.
- `/settings` has one Sandbox row, summing it up and opening that screen, in place of its Sandbox, Sandbox network and Project-only reach rows.

## 2.320.0 — A chain's subagents share their worktree

### Changed

- The steps of a `subagent` chain that run with `isolation: worktree` share one worktree, so a later step sees and builds on what an earlier one changed; before, each step got a fresh worktree from `HEAD`, and the chain left one per writing step. The chain's result names the worktree once, when it ends.

## 2.319.0 — Your own agents listed, and worktrees a sandbox cannot remove

### Changed

- The agent's instructions list your own agents (`~/.config/scramjet/agents`) with the command sets', so it uses one you name; before, it saw only the sets' and said the agent did not exist.

### Fixed

- A kept subagent worktree's note says when the main agent's sandbox keeps the worktree or the repository's `.git` read-only, so its removal command would fail there, and to ask for them (`request_permissions`) or leave the removal to you.

## 2.318.1 — Subagent worktrees kept when they should be

### Fixed

- A subagent's worktree is kept when the subagent wrote only into a submodule's directory; before, `git status` missed those files and the worktree was removed with them.
- A chain that stops or is aborted names the worktrees its earlier steps kept.
- A `cwd` that `HEAD` lacks is made in the worktree rather than left missing, which failed every command there; a symlink in `HEAD` cannot take the subagent's writes out of its worktree.
- On Windows, a subagent's worktree can be made: its directory's name no longer carries the `?` of a `\\?\` path, which Windows refuses.
- With a project in a subdirectory of its repository, the main agent can read the worktrees kept for it, even with reads outside the working directory blocked.
- In a linked worktree, a `.git` the user granted writable by name stays writable in the sandbox, and git works there from a subdirectory too.

## 2.318.0 — A worktree for each subagent

### Added

- `isolation: worktree` in an agent's file, or `"isolation": "worktree"` in a `subagent` task, as in Claude Code, runs the subagent in a git worktree of its own, on a new branch from `HEAD`, under the state directory's `worktrees/`; with `sandbox.subagents.mode: "workspace-write"` it writes there, even where the main agent's sandbox is read-only. A worktree left unchanged is removed with its branch; otherwise the result names its path and branch.

### Fixed

- Git works in the sandbox in a linked worktree whose repository is under `/tmp`: the repository's `.git` stays readable there.

## 2.317.0 — Resume an ACP session in another folder

### Changed

- `scramjet acp` resumes and loads a saved session in the `cwd` the client gives, though it started in another project, rather than refusing it: it goes on there, its file where it was. A session open in another folder is still refused until the client closes it.

## 2.316.0 — Subagents that write

### Added

- `sandbox.subagents.mode: "workspace-write"` lets a subagent whose agent file lists `write` or `edit` change files in its working directory, its `.git`, `.scramjet` and `.agents` kept read-only, with its commands in a sandbox where only that directory is writable; `sandbox.subagents.filesystem.allowWrite` adds directories. With the main agent's own sandbox on, a subagent writes only where the main agent may. Subagents stay read-only by default, and on Windows.

## 2.315.0 — A reopened session's compactions over ACP

### Added

- `scramjet acp`'s `session/load` and `watch` give a replayed compaction what a live one has: the tokens before it, the items it kept and, for an automatic one, why it ran. Sessions now save why a compaction ran; older ones replay without the reason.

## 2.314.0 — Display settings and context files over ACP

### Added

- `scramjet acp` gives the client the user's display settings (`look`, `bottom`, `banner`, `hideThinkingBlock`, `markdown.toolDisplay`) at `initialize`, and tells a client that knows Scramjet's extensions when the settings file changes them, so a client drawing a session as the full screen does draws it as the user's own would.
- A session's result over ACP lists the context files its instructions hold (`contextFiles`) and, as documented, its session file's path; `state` gives them too, and a client is told when `reload` changes them.

## 2.313.0 — A reopened session's commands and times over ACP

### Added

- `scramjet acp`'s `session/load` and `watch` replay the session's `!` and `!!` commands, each as a `user_command` with how it ended, and give replayed tool calls and replies their saved times (`ran`, `response`: when they started and how long they took), so a client can show a reopened session's call durations.

## 2.312.0 — ACP clients see what the full screen shows

### Added

- `scramjet acp` sends more of what the full screen shows: the window's usage as a session opens, before any reply; a `preparing` status (`Preparing NAME`) while the model writes a tool call; a compaction's kept items and, when automatic, why it ran; and on `thought_level` whether the model reasons at all.

### Changed

- Over ACP, the core's notices (an MCP server not available, a setting refused) are `warning`s, as the full screen shows them in the warning color; next-step records stay `info`.

## 2.311.0 — --bare and --ephemeral

### Added

- `--bare`, as Claude Code's: nothing is read from your own directories but the settings, `models.json` and `auth.json` (no context files or `SYSTEM.md` of `~/.config/scramjet` or the home directory, no skills of `~/.config/scramjet/skills` or `~/.agents/skills`, no agents of `~/.config/scramjet/agents`). What the settings list and the project's own still load. For runs given their own instructions, such as an ACP client's sessions.
- `--ephemeral`, as Codex's: as `--no-session`, and the settings' changes, the models last chosen, the output rates, the quotas and the agents approved last for the run only, kept in a private temporary directory removed at exit. Logins and the providers' model lists are still saved.

## 2.310.0 — Each tool call's run time, and sessions the ACP client names

### Added

- Each tool result in a session file keeps when its call started and how long it ran (`_scramjet_timing`, as each response has), the call's own run time when calls run together.
- `scramjet acp`: `session/new`'s `_meta["io.github.leanandmean.scramjet"].sessionId` names the new session, which is saved as `<id>.jsonl` in the session directory and resumed or loaded by that id; an id already taken is refused.

## 2.309.0 — A minimal reach: the system's directories only

### Added

- `"blockReadsOutsideWorkingDirectories": "minimal"` keeps the agent's commands in the sandbox, and its `read`, `grep` and `find`, to the system's own directories (`/usr`, `/etc`, `/opt`, `/bin`, `/lib`…) besides the project, the writable directories and what Scramjet gives it; everything else at the top of `/` is hidden, as is the rest of the home directory, `PATH`'s programs there included. `allowRead` re-opens what a task needs. `/settings`' Project-only reach row moves through off, on and minimal; `sandbox.subagents` takes it too.

## 2.308.0 — A launcher in bubblewrap's place

### Added

- `sandbox.launcher` (Linux): a program started with Bubblewrap's arguments instead of the first `bwrap` on `PATH`, such as a wrapper for machines where `bwrap` alone cannot start. It serves the sandbox, the stores hidden by `hideCredentials` and subagents' commands; a launcher that cannot start is named in the refusal.

## 2.307.0 — No shared wait with retries turned off

### Changed

- With `retry.enabled: false`, a provider's Retry-After is no longer kept for other requests to the model, in this process or the user's others, nor waited out before a request: a 429 fails the turn at once, so a runner that retries by itself does not stall other sessions.

## 2.306.0 — Key commands run once, not for every request

### Changed

- An `apiKey` or header given as `!command` in `models.json` or `auth.json` is kept for 5 minutes rather than run for each request, as Claude Code keeps its `apiKeyHelper`'s: requests made together wait for one run, and a 401 runs it again and sends the request once more. `SCRAMJET_KEY_COMMAND_TTL_MS` sets the time; `0` runs it for each request as before.

## 2.305.0 — Directives only where they apply, or none

### Added

- `--no-directives` (or the `directives` setting `false`, or ACP's `session/new` with `_meta["io.github.leanandmean.scramjet"]: {"directives": false}` for one session) leaves the `# Scramjet` orientation and Scramjet's directives out of the instructions, about 5,000 tokens a request, for sessions given a task and instructions of their own (`LeanAndMean/scramjet#5`).

### Changed

- Scramjet's directives give each part only where it applies: command framing with commands loaded, release timing with a pre-merge command, the structural mapper's guideline with that agent offered, and asking through a tool with the question tool offered, so weaker models no longer imitate commands and agents the session does not have.

## 2.304.2 — Commands started without copying the agent

### Fixed

- The agent's commands start several times faster (about 1 ms each rather than 6–8 ms, measured with `scripts/bench-commands.py`), and no longer slow down as the agent's memory grows, which made commands one at a time and costly with many sessions in one `scramjet acp` (`LeanAndMean/scramjet#3`): Scramjet now starts itself as a small helper that makes the command's session, rather than copying its whole process for each command.

## 2.304.1 — Sessions saving the settings at once

### Fixed

- Many ACP sessions in one `scramjet acp` choosing a model or thinking level at once no longer fail with `settings not saved`: each write of the settings, and of a login's model list, now has a temporary file of its own, and the settings file is locked while it is read and written again, so one session's change no longer drops another's.

## 2.304.0 — Compaction within a turn on every known window

### Changed

- Automatic compaction is checked before each request of a turn on every model whose context window is known, not only on local runtimes: a server such as vLLM 0.34.0 does not refuse a prompt past its window but shortens the reply, so a long turn of tool calls went on with ever shorter answers.
- `compaction.reserveTokens` and `keepRecentTokens` are each held to a quarter of any known window, not only a local runtime's: on a 16k window the defaults (16384 and 20000) never compacted, and compaction after an overflow kept more than the window holds.
- An automatic compaction that fails is not tried again before every later request of the same turn; the next prompt tries again.

## 2.303.3 — A cancelled package clone is not taken as installed

### Fixed

- `scramjet install git:…` clones beside the package's place and moves the clone there once checked out, so a clone cancelled or cut short is not taken for the package at the next run ("holds no command set"). A clone holding only `.git`, as earlier versions left one, is removed and cloned again by `install`, `update` and the start that clones a listed package.
- Git's progress shows while a package is cloned, so a clone waiting on the network or a sign-in no longer looks stuck.

## 2.303.2 — A clearer refusal for /proc

### Fixed

- The file tools' refusal of a process's directory in `/proc` names the real path and says `bash` can read it: `/proc/mounts` and `/proc/net` lead into `/proc/self`, and were refused as if they held the environment.

## 2.303.1 — Processes' files hidden from the file tools

### Fixed

- With the credential stores hidden (`--sandbox`, `hideCredentials`, the project-only reach), `read`, `grep`, `find` and `ls` refuse the processes' directories in `/proc` (`/proc/self`, `/proc/thread-self`, `/proc/<pid>`): they run in Scramjet's own process, whose environment holds a provider's key, and could read it from `/proc/self/environ`. The rest of `/proc` still reads.

## 2.303.0 — The project-only reach on Windows

### Fixed

- On Windows, `grep` and `find` keep to `blockReadsOutsideWorkingDirectories` and hide the credential stores, as `read` does; they had searched everywhere, as if they were commands.

### Changed

- On Windows the project-only reach hides the other users' profiles too and keeps the temporary directory readable, and the first command says once that commands are not kept to it.

## 2.302.1 — Subagents read the writable directories

### Fixed

- With `blockReadsOutsideWorkingDirectories`, subagents can read the directories the main agent may write (`allowWrite`, `/add-dir`), as the main agent can.

## 2.302.0 — The project-only reach in /settings

### Added

- `/settings` → Tools and safety → Project-only reach turns `blockReadsOutsideWorkingDirectories` on or off for new sessions, saying when only `read`, `grep` and `find` keep to it (the sandbox off, or Windows). A value under `permissions` is moved to the top level when it is changed there.

## 2.301.0 — /sandbox shows what is hidden

### Changed

- `/sandbox` lists what `sandbox.filesystem.denyRead` hides, what `allowRead` re-opens and the project-only reach, with the sandbox on or off, and marks the directories `allowWrite` grants. With the sandbox off it says that commands are not kept to the reach, and a read refused outside the project no longer suggests `/add-dir`, which grants nothing then.

## 2.300.0 — Keep the agent to the project

### Added

- `"blockReadsOutsideWorkingDirectories": true` in the settings (Claude Code's key, read under `permissions` too) hides the home directory, the other users' homes and mounted drives such as WSL's `/mnt/c` from the agent, but for the project, the directories it may write, what Scramjet gave it to read, the programs on `PATH` with their toolchains, and git's configuration. `read`, `grep` and `find` refuse the rest, saying how to re-open it; commands keep to it in the sandbox, and subagents' always.

## 2.299.0 — Subagents' own sandbox settings

### Added

- `sandbox.subagents` in the settings: `"network": true` lets subagents' commands reach the network (still read-only), and its `filesystem.denyRead` and `filesystem.allowRead`, each given, replace the main agent's lists for subagents, which otherwise take the main agent's. Subagents' `mode` and `allowWrite` are not taken yet, and say so.

## 2.298.1 — A project denyRead names stays hidden from commands

### Fixed

- A project, or a writable directory, that `sandbox.filesystem.denyRead` names itself is hidden from the agent's commands again, not only from `read`, `grep` and `find` (since 2.298.0); an `allowRead` equal to a `denyRead` path no longer re-opens it either.

## 2.298.0 — The project stays readable in a hidden directory

### Changed

- A project, and the directories the sandbox makes writable, inside a `sandbox.filesystem.denyRead` directory stay readable to the agent's commands, `read`, `grep` and `find`, as if `allowRead` named them (a subagent's project too); a `denyRead` path deeper in them stays hidden.

### Fixed

- Sandboxed commands no longer all fail when `denyRead` hides the state directory (`~/.local/state/scramjet`, or `~/.local` around it).

## 2.297.0 — The sandbox setting re-opens paths in hidden ones

### Added

- `sandbox.filesystem.allowRead`, as in Claude Code: files and directories inside a `denyRead` directory that the agent's commands, `read`, `grep`, `find` and its subagents can read again (and write where they could before). It never uncovers a credential store, and a `denyRead` path deeper in it stays hidden.

## 2.296.0 — The sandbox setting takes paths to hide and to write

### Added

- The `sandbox` setting is now an object, as in Claude Code: `{"mode": "workspace-write", "network": false, "filesystem": {"allowWrite": [...], "denyRead": [...]}}`. `allowWrite` (or Codex's `writable_roots`) makes directories writable in the sandbox in every project; `denyRead` hides files and directories from the agent's commands, `read`, `grep`, `find` and its subagents wherever the credential stores are hidden, and a refused read says your settings hide it. A mode's name alone and `sandboxNetwork` still work, and `/settings` moves them into the object when it saves.

## 2.295.1 — A too-old or missing git says where to get one

### Fixed

- When a git command fails and git is older than 2.20, or git is not installed, `install`, `update` and the start's package clone now say where to get a current one: Git for Windows' download page on Windows, `xcode-select --install` or `brew install git` on macOS, the system's package manager elsewhere. Before, an old git only said that updating it might help.

## 2.295.0 — Files Scramjet cannot write say how to give them back

### Changed

- When a directory Scramjet keeps its files in (`~/.config/scramjet`, `~/.local/state/scramjet`, `~/.local/share/scramjet`, or one above them), or a file or directory in one that another user owns, cannot be written, Scramjet now stops at start naming each one and its owner, with the one command that fixes it (`sudo chown -R "$USER" …`, as a command run with `sudo` usually left it root's), where it used to fail later with `session: Permission denied` or nothing at all.
- `scramjet update self` and `install.sh` check the program's directory before downloading, and say the same; outside the home directory they say to update it as its owner installed it, or to install into a directory of your own.

## 2.294.0 — A package's download says why it failed

### Changed

- When a package's program cannot be downloaded from its release, `install`, `update` and `/login` now say why and the one step that fixes it: `gh` not installed (where to get it), not signed in (`gh auth login`), or signed in to an account that cannot read the package's repository (naming the account); otherwise what `gh` said, where they used to say only to check `gh auth status`.
- `/login` to a package's provider whose program has not been downloaded yet downloads it first, as the ACP sign-in does, instead of failing on the missing file.

## 2.293.0 — `scramjet-light` on a light terminal

### Changed

- On a light terminal background, with no theme chosen, the default theme is now `scramjet-light`, the light companion of `scramjet-dark`, in place of `pi-light`, which stays offered in `/settings`.

## 2.292.0 — The macOS sandbox hides other processes again

### Changed

- On macOS, a command inside `--sandbox` or a subagent's shell can no longer list other processes or read their command lines, as in Codex: `pgrep` and `pkill` fail there again (they worked since 2.291.3), as `ps` does. The agent and subagents are told to stop their own background jobs with `kill $!` or `kill $(jobs -p)`.

## 2.291.6 — The macOS sandbox's /tmp told as it is

### Fixed

- On macOS, the sandbox's descriptions for the agent and subagents said commands write only to a private `/tmp` discarded after each command; Seatbelt leaves `/tmp`, `/var/tmp` and `$TMPDIR` writable, shared with other programs and kept, and they now say so. `--help` says it too.

## 2.291.5 — A `pgrep` hint that works

### Fixed

- On macOS, the sandbox's hint for listing processes named `pgrep -lf` without a pattern, which only prints a usage error; it now says `pgrep -lf <pattern>`.

## 2.291.4 — The agent knows `ps` cannot run in the macOS sandbox

### Fixed

- On macOS, `ps` cannot run inside the sandbox (Seatbelt refuses setuid programs): the agent and subagents are told so, and to list processes with `pgrep -lf`.

## 2.291.3 — ps and pkill in the macOS sandbox

### Fixed

- On macOS, `pgrep` and `pkill` failed inside `--sandbox` and in subagents' shells (`sysmond service not found`). They now work; as on Linux, `pkill` stops only the sandbox's own processes, but `pgrep` lists every process, with its command line.

## 2.291.2 — A command's answer no longer lost to a summary

### Fixed

- On Claude Opus 5.5 and other newer Claude models, the text written just before a tool call comes back only as a one- or two-sentence summary, shown as thinking: a command's final answer, or the explanation before a question, could be lost. A command's completed report now shows its summary as the answer when the response had no text of its own, live and when the session is resumed, and the model is told to put a question's context in the question itself.

## 2.291.1 — No MCP server left running as it starts

### Fixed

- An MCP server whose start was under way as its servers were stopped (Scramjet exiting, `/mcp reconnect`) could be left running: tokio gave up on it after creating its process. Its process is now held from its start and stopped with the others.

## 2.291.0 — Type an answer of your own

### Added

- A question the agent asks with options ends with a "Type something." row, as Claude Code's: Enter or typing there opens a field, and Enter sends what you typed as your answer, and the turn goes on. In `-p` it is the last numbered option, read from the next line; in ACP, an optional text field beside the options in the client's form.

## 2.290.0 — Tinted and bar by default

### Changed

- The full screen's look is `tinted` and its bottom `bar` by default, where they were `panels` and `pi`. Both of those stay offered in `/settings` → Display, and a `look` or `bottom` already in your settings is kept.

## 2.289.0 — The branch's pull request in the footer

### Added

- Every bottom shows the branch's open pull request after the branch, as `PR #N`, as Scramjet 1's footer did: when `origin` is on GitHub and `gh` finds exactly one open from the branch. It is looked up off the screen's thread, at the start, when the branch changes and after each turn or command.

## 2.288.0 — The harness's own blocks in each look

### Changed

- An earlier session's summary, what a command or skill sent, compaction and branch summaries and the release notes are drawn in the look's own language rather than always in Scramjet's box: a card with the label on its top edge in `cards`, rules on the message's fill in `tinted` and `ribbons`, the look's mark before them in `rails`, `timeline` and `outline`, the label in the margin in `margin`, rules in `mono`; `classic` and `panels` keep the box.

## 2.287.0 — Tinted cards without sides

### Changed

- The `tinted` look's cards have no left or right sides: a rule above carrying the call and one below, inset a column, with the fill between, each in the color of what the fill holds (a done call's green, a failed one's red, a running one's amber, a prompt's accent).

### Added

- A `ribbons` look (`/settings` → Look): `tinted` with its rules running the fill's full width.

## 2.286.0 — A bar bottom without backgrounds

### Changed

- The `bar` bottom's footer puts no background behind its text: the output rate, the context's fill with its gauge, the cost and the model keep their own colors, apart by ` · `, the model after its mark in the thinking level's color.

## 2.285.0 — A status-bar bottom

### Added

- A `bar` bottom (`/settings` → Bottom): the prompt and dialogs as `pi`'s, and the footer as a status bar: where the session is with its modes, then at the right chips for the output rate, the context's fill with a gauge in its warning and error colors, the cost and the model after a mark in the thinking level's color, going onto more rows rather than cutting any of them.

## 2.284.0 — A composer bottom

### Added

- A `composer` bottom (`/settings` → Bottom), after Codex's: the prompt, or a dialog in its place, on the prompt's background with a row of it above and below and an edge in the thinking level's color, `›` before the text as before a sent prompt; under it the output rate, the context's fill, the cost and the model, then where the session is with its modes, going onto more rows rather than cutting any of them.

## 2.283.0 — A boxed bottom

### Added

- A `bottom` setting (`/settings` → Bottom) for the status row, the prompt and the footer. `pi`, as before, stays the default. `boxed` puts the prompt in a rounded box in the thinking level's color and each dialog in a box of its own; under it, where the session is with its modes, then the output rate and the context's fill in the text's color, the cost and the model, going onto more rows rather than cutting any of them on a narrow screen. It leaves out the session's token counts and `auto`, which `/usage` and `/status` show.

## 2.282.0 — scramjet-light's cyan and orange

### Changed

- `scramjet-light`'s colors are brighter and more saturated: its cyan and orange read as cyan and orange rather than teal and brown, the other accents follow, and the backgrounds of prompts and calls carry more of their tint.

## 2.281.0 — A scramjet-light theme

### Added

- A built-in `scramjet-light` theme (`/settings` → Theme), the light companion of `scramjet-dark`: its hues, deepened for a light background it paints itself, every color within the contrast the theme editor calls readable. `pi-light` stays the default on a light terminal.

## 2.280.0 — Tinted cards

### Added

- A `tinted` look (`/settings` → Look): cards filled with the background of what they hold, a prompt's, and a call's while it runs, once done and when it failed, so a done card's border is muted and only running and failed cards keep a colored one. The fill ends with the card. In a theme that paints no backgrounds ("Terminal colors") it shows as `cards`.

## 2.279.0 — The mono look

### Added

- A `mono` look (`/settings` → Look) with no color but a failure's: a call shows how it went by its glyph (`○` bold while it runs, `✓`, `✗` in red) and the rail beside its output (dashed while it runs, thin once done, heavy and red once it failed); a prompt by its bold `›` and text under a rule; notices by a bold `!` and bold text, an error's in red. Replies keep the theme's colors for code and markdown.

## 2.278.0 — The timeline look

### Added

- A `timeline` look (`/settings` → Look), as `git log --graph` draws: one spine down the conversation, through the rows between its blocks, with a node on it for each event: `◆` before a prompt, `◇` before a reply, `○` (running), `●` (done) or `✗` (failed) before a call in its state's color, `!` before a notice; the spine is dotted beside reasoning and takes a running or failed call's color beside its output.

## 2.277.0 — The outline look

### Added

- An `outline` look (`/settings` → Look), after Codex: each call a line with `◦` (running), `•` (done) or `✗` (failed) in its state's color and a bold verb (`Ran`, `Read`, `Edited`, `Searched`…; other tools by name), its output under a `└`, a `•` before each reply and `■` before notices. A turn that ran calls ends with a rule saying how long it worked (`─ Worked for 1m 05s ───`).

## 2.276.0 — The cards look

### Added

- A `cards` look (`/settings` → Look): each call in a rounded card in the color of how it went (running, done, failed), its tool, `○`/`✓`/`✗` and time on the top edge; each prompt in a card in the accent, and a `✦` before each reply.

### Changed

- In the full screen, a selection is shown only over what a copy holds: not over a look's gutters, rails, rules and pads, nor over a call's time and glyph at the right.

## 2.275.0 — A running command's time

### Changed

- In the `panels`, `rails` and `margin` looks, a shell command that has run for a second or more shows its time so far at its heading's right, in whole seconds, counting up each second until it ends and shows what it took.

## 2.274.0 — Notices at the text's edge

### Changed

- In the `panels`, `rails` and `margin` looks, errors, retries and notes, and the session's own messages (a command's report such as `/session`'s, `(cancelled)`), start at the same left edge as replies, rather than at the screen's first column. The banner stays at the first column, with the status row and the editor.

## 2.273.0 — Panels in the terminal's own colors

### Changed

- In the `panels` look, where the theme gives prompts and calls no backgrounds of their own (as "Terminal colors"), a thin edge down each block's left side stands for its band: in the accent beside a prompt, and beside a call in the color of how it went (running, done, failed).

## 2.272.0 — The margin look says how each call went

### Changed

- In the `margin` look, a call's heading ends with how it went (`○`, `✓`, `✗`) after its time, as in `panels`; its output sits under a thin rail at the left edge in that color, so it keeps the screen's width, and a failed call's output keeps its normal color.
- The `margin` look draws a rule above each prompt, where a turn starts, and labels retries, errors and notices in its column (`retry`, `error`, `note`).

## 2.271.0 — The rails look says how each call went

### Changed

- In the `rails` look, a call's rail is in the color of how it went (running, done, failed), and a failed call's output keeps its normal color; a prompt's rail runs a row above and below it, where a turn starts, and replies have a thin rail of their own.
- Retry and error notices start with a `!` in the `rails` look; in every look, the error a turn stopped on is in the error color.

## 2.270.0 — The classic look says how each call went

### Changed

- In the `classic` look, each call's `●` takes the color of how it went (running, done, failed) and the tool's name is bold; a sent prompt's `>` is in the accent and its text bold, so it no longer reads as the editor's draft. Printed output (`-p`) keeps its plain lines.

## 2.269.0 — `/clear` opens as `scramjet` does

### Changed

- `/clear` (`/new`, `/reset`) and a next step's fresh session show the screen `scramjet` opens with, its banner and nothing else, in place of "New session started" and the session file's path (`/status` has it). Line mode prints the plain banner; notices shown only at start are not repeated. ACP clients still get their message.

## 2.268.0 — `/resume` shows before every session is read

### Changed

- When many sessions are not yet in `/resume`'s index (the first open after an update, or Tab's first look at every folder), the list shows at once with the 50 newest of them and fills in as the rest are read, saying "reading N more" in its title; a query typed meanwhile and the selected session are kept, and the search says it covers only those read so far.

## 2.267.0 — `/resume` opens fast

### Changed

- `/resume` opens about ten times faster: what it lists of each session is kept in `~/.local/state/scramjet/session-cache/` and read again only from the files changed since, the others are read in parallel, and the list is read once while sorting, filtering or showing chains differently (again after a rename or delete). On 544 sessions (195 MB) line mode's `/resume` went from 0.5–0.7 s to 0.04 s.

## 2.266.0 — `/settings` under headings, with search

### Changed

- `/settings` lists its rows under headings in one list: Model, Display, Input, Conversation, Tools and safety, Commands and sets (printed the same way without the full screen). Typing shows only the settings whose name, value, heading or description has each word typed, under their headings; after a change the list shows again with the query.

## 2.265.0 — Shift+PgUp and Shift+PgDn select a page

### Added

- Shift+PgUp and Shift+PgDn move a selection's end a page, in the conversation as PgUp and PgDn scroll, crossing into the rows below it at its end, and in the prompt by as many rows as it has room for; with the prompt empty, Shift+PgUp starts one at the end of the conversation shown. xterm and GNOME Terminal keep these keys for their own scrolling: [TERMINALS.md](docs/TERMINALS.md) says how to give them others.

## 2.264.0 — `modelOverrides` by id pattern

### Added

- A `models.json` provider's `modelOverrides` take id patterns: `"claude-*": {"api": "anthropic-messages", "baseUrl": "…"}` gives every listed model whose id matches what its list does not say, its protocol and server included, so one entry with no `models` serves a proxy that offers Claude on Messages and GPT on Responses, and keeps up as the proxy adds models. Patterns apply before a model's own id, the most general first.

## 2.263.0 — Built-in `explore` and `general-purpose` agents

### Added

- Two subagents come with the program, without any command set: `scramjet:explore` finds where something is defined or used, traces a behavior from entry point to effect, or maps what depends on what, at the breadth asked ("quick", "medium", "very thorough"), and answers with `path:line` evidence and what it could not establish; `scramjet:general-purpose` takes multi-step investigations that need judgment. Both are read-only, as every subagent.

## 2.262.0 — Model changes marked where they happen

### Changed

- When you change the model (`/model`, Ctrl+P, a next step's model, or resuming with another), the next request tells the model where the change happened and which model wrote the replies before it, so it can tell whose replies are whose: a `<model_switch>` developer message on OpenAI's Responses API, a `<system-reminder>` on the user's side elsewhere. Sessions saved before this version get the notes too. The agent's own `switch_scramjet_model` call stays its record, with no note.

## 2.261.0 — `/bug`

### Added

- `/bug` (also `/feedback` and `/report-issue`) has the agent draft an issue about Scramjet for `LeanAndMean/scramjet`, with the version, platform, terminal and steps, anonymized (home paths as `~`, no names, private repositories or code, nothing from the session unless you agree to the excerpt). The whole issue is shown for your approval before it is posted; if it cannot be posted, you get the draft and the link to post it yourself.

## 2.260.1 — An install's programs said rightly

### Fixed

- `scramjet install` of a package with a login program but nothing run at each start says "It runs no program at each start.", where it said it runs no program of its own.

## 2.260.0 — The harness's tools can be turned off

### Added

- `tools` in `/settings` lists the harness's own tools after the coding tools, so each (`switch_scramjet_model`, `subagent`, the GitHub publications, …) can be switched off; the setting takes Codex's table form, `{"switch_scramjet_model": false}`, which `/settings` now saves, and a list naming any of them as before. A list of coding tools alone keeps them all on.

## 2.259.0 — Autopilot shown while on

### Changed

- While `/autopilot` is on, the footer's first line says so (`• autopilot`, after the sandbox's mode), so a chained next step is never a surprise.

## 2.258.3 — Copying over SSH is quick

### Fixed

- In a remote session (SSH, mosh) a copy goes through the terminal (OSC 52) alone, at once: it no longer waits first on the desktop reached back over the network, which with X forwarding took over a second a copy and kept a process holding the forwarded display. Text too long for OSC 52 still goes through the desktop.

## 2.258.2 — A package's program not downloaded is said

### Fixed

- A git package whose program from its release was not downloaded (no `gh`, or `gh` not signed in to an account that can read it) says so at each start, with `scramjet update` to fetch it, instead of failing only at `/login`.
- A login or providers program that is not there names the full path it was looked for at, in place of "The system cannot find the path specified".

## 2.258.1 — Scramjet 2's own logo

### Changed

- The README shows Scramjet 2's own logo in place of Scramjet 1's.

## 2.258.0 — The README is a front page

### Changed

- The README is a front page: what Scramjet 2 does, its status, install, a first run, installing a command set (Mach 12 as the example) and the way over from Scramjet 1, Claude Code or Codex. The reference it held moved, nothing dropped, into guides under `docs/guide/` (installing, providers and logins, sessions and keys, command sets, configuration, ACP, migration), and the checks and tools for developing it into `CONTRIBUTING.md`.
- The program carries those guides and `docs/TERMINALS.md` beside the README it points its agent to, so a release's agent finds the whole reference; a read of one shows in one line, as the README's does.

## 2.257.0 — /system-prompt shows what the last request sent

### Added

- `/system-prompt` shows, on the full screen, the instructions the session's last request sent, each part under a heading with its size (the opening, each context file by its path, the skills, Scramjet's directives, the listings, identity, environment), then each tool's definition; before any request, those the next one sends, and it says which. Up and Down, PgUp and PgDn, Home and End scroll it, the mouse or Shift and the arrows select and Ctrl+C copies, Escape closes it; nothing goes into the conversation. In `/context`'s view, `s` opens it.

### Changed

- The full-screen reports (`/usage`, `/context`, `/release-notes`) scroll with Up and Down and go to their start and end with Home and End, and Shift with the arrows starts a selection in them as in the conversation.

## 2.256.0 — /context shows what the context holds

### Added

- `/context`, as Claude Code's: how much of the model's window each part of the context takes (the system prompt, identity and environment, the tools, MCP's tools, the context files, the skills', subagents' and commands' listings, the messages), then the free space and the compaction reserve. Each part's size is estimated from its text and scaled to the context the last response reported, and says so; before any response, the estimate alone. On the full screen `d` shows the items under each part: each tool, MCP server, context file, skill, and command set.

## 2.255.3 — MCP servers' processes end with them on Windows

### Fixed

- On Windows an MCP server is held in a job, as bash's commands are, so a process it started ends with it even after its parent ended, as a launcher's (`uvx`, `npx`, a Python shim) can; before, `taskkill /T` reached only those whose parent still ran.

## 2.255.2 — A failed git command names git's version

### Fixed

- When a git command for a package fails, the error also names git's version, and for a git older than 2.20 says that updating it may fix the failure: Git for Windows 2.10's HTTPS helper crashes on newer processors and git then ends without a word (`git clone failed (exit code: 128; git 2.10.0.windows.1; this git is old, and updating it may fix this)`).

## 2.255.1 — A model whose provider went says where it came from

### Fixed

- When the current model's provider is gone, as when a `providersCommand` asks a local server that moved to another port, the error names where the model came from ("… came from FILE: COMMAND, which offers it no longer") and each `providersCommand` that ran but listed no providers. A program's problems now show its whole command line, arguments included.

## 2.255.0 — Selection keys carry on across rows

### Changed

- In the conversation, Shift+Left/Right and Ctrl+Shift+Left/Right go on to the row before or after instead of stopping at a screen row's edge, as they do in the prompt; a selected line break shows as one selected cell, so a selection ending on a blank row shows.
- In the prompt, Shift+Home and Shift+End select to the start and end of the screen row in a wrapped line, as in VS Code, rather than the whole line's; Home, End, Ctrl+A and Ctrl+E still go to the whole line's.

## 2.254.1 — A failed git clone says how git ended

### Fixed

- When installing, updating or checking out a package from git fails, the error gives git's exit status (`git clone failed (exit code: 128)`), so a git that ended without printing anything, interrupted or stopped by something else, can be told from one that refused.

## 2.254.0 — `/model` reads model catalogs again

### Changed

- `/model` reads a model catalog again as it opens when its copy is over a minute old, waiting at most 2 seconds, so models a local proxy has just added are offered without waiting for the 15-minute refresh; a catalog that cannot be read is tried again a minute later, its copy offered meanwhile.

## 2.253.0 — A catalog's prices by backend and rejected fields

### Added

- A model catalog's models can price each response by the backend a response header names (`x-gateway.cost_by_header`), and say which request fields their server rejects (`x-gateway.unsupported_request_fields`): a model whose server rejects `prompt_cache_retention` is no longer sent it.

## 2.252.0 — Providers from a model catalog URL

### Added

- Providers and models can come from a model catalog URL in models.dev's `api.json` shape, such as a local proxy serves, without a `models.json` entry: `scramjet catalog add URL` (and `remove`, `list`) keeps it in the settings' `modelCatalogs`. Windows, output limits, effort levels, image input and prices come from the catalog; its last copy keeps the models offered while its server is down, and the full screen reads it again every 15 minutes.

## 2.251.2 — Next-step records the model does not copy

### Fixed

- The record of which next step the user chose now reaches the model as a note beside the user's message rather than as a tool call in the model's own turn. Models had copied that call right after suggesting next steps, wasting a request on "Tool not found" and once taking a choice the user had not made yet. Sessions keep the record as before.

## 2.251.1 — Hard-linked files on Windows

### Fixed

- On Windows, `write` and `edit` on a file with other hard links now change it in place, as on Linux and macOS, so its other names see the change; before, they got a new file and the other names kept the old content.

## 2.251.0 — A message sent as a turn ends is not lost

### Fixed

- In the full screen, a message sent with Enter just as a turn finished was put back in the prompt to send again, and Enter while the session got ready said "Busy" and did nothing. Both now go as the next prompt; Escape, `/new` and a failed turn still put queued messages back in the prompt.

## 2.250.0 — A watched session's running tool calls show as they run

### Changed

- Following a terminal's session over ACP (`watch`, Flightdeck's overview), a tool call now shows as running as soon as its reply is saved, and updates once its result is in; before, nothing showed until every call of that reply had ended, so a long build or subagent looked idle.

## 2.249.1 — A crash in the full screen says what happened

### Fixed

- When the full screen stops on a bug, the error now shows once the terminal is back (before, it was printed inside the screen and wiped as the screen closed, leaving only "the screen failed"), a running turn is stopped as Escape would stop it rather than going on unseen, and Scramjet exits with a failure status.

## 2.249.0 — Ctrl+C clears what you typed during a turn without stopping it

### Changed

- While the agent works, Ctrl+C clears text typed in the prompt and leaves the turn running, as in Claude Code and Codex; on an empty prompt it still interrupts the turn, as Escape does. Before, clearing a half-typed message also stopped whatever command was running.

## 2.248.0 — Requests outlast a few minutes of a provider's outage

### Changed

- A request that fails transiently (a gateway's 504, a connection reset, a busy 503) is sent again up to 10 times, as Claude Code does, where it was 3: the waits grow from 2 s to 60 s, so a turn left running rides out about 6 minutes of outage rather than 14 s before it stops for you to type "continue". Escape still stops it at once; `retry.maxRetries` and `--retries` still set the number.

### Fixed

- `--help` said a backoff longer than `provider.maxRetryDelayMs` fails the request; the backoff stops growing there, and only a longer wait the provider asks for fails it.

## 2.247.0 — Sessions an ACP client holds are not shared either

### Changed

- A session open in an ACP client (Zed, PyCharm, Flightdeck) is held as a terminal's is: `/resume` forks it, `--session` and `--continue` ask to fork it, and another client's `session/load` refuses it, so no two processes write one session. The messages name the client holding it ("Zed has it open (process N)").
- `live_sessions` lists the sessions other ACP clients hold beside the terminals', with the `state` their turns are in and the `client` holding them, so Flightdeck's overview shows what Zed runs and can follow it read-only.

## 2.246.0 — A session open in another terminal is forked, not shared

### Changed

- `/resume`, `--session` and `--continue` no longer open a session another running full screen or line mode holds, where both would write to the same file (the second marking an open question as ended): `/resume` forks it into a new session and says so, `--session` and `--continue` ask whether to fork it, or without a terminal to ask on refuse and name `--fork`. `/resume`'s Ctrl+D refuses to delete it.

## 2.245.1 — Empty files can be written

### Fixed

- The `write` tool writes an empty file (an empty `__init__.py`, say), where on Linux it failed with "Invalid argument (os error 22)", though it had made the file.

## 2.245.0 — Terminals' sessions followed read-only

### Added

- `scramjet acp` follows a session a running terminal holds, read-only, with the extension method `watch`: its conversation replayed from its file, then what the terminal saves as it goes, without opening the session; `watch_reset` when a compaction or a move in `/tree` changes its branch, `watch_ended` when the terminal quits or moves on. Flightdeck 0.29.0 shows it.

### Changed

- `session/load` and `session/resume` over ACP refuse a session a running terminal holds, as both would write to its file under it.

## 2.244.0 — Terminals' sessions for Flightdeck

### Added

- Each running full screen or line mode records the session it holds and whether a turn runs or waits for the user, in a private directory of `$XDG_RUNTIME_DIR` (`scramjet-live`), removed as it exits; a record a killed process left is removed by the next reader.
- `scramjet acp` lists those sessions with the extension method `live_sessions`, so Flightdeck can show what runs in terminals beside its own sessions.

## 2.243.0 — Themes on their own background, and the prompt says what is hidden

### Changed

- The built-in `scramjet-dark` and `pi-light` themes paint their own background and text color in the full screen, so they look the same in every terminal; `terminal-colors` keeps the terminal's.

### Added

- Once a prompt's text is taller than its rows, its top rule says how many rows are above (`─── ↑ 6 more`) and its bottom rule how many are below (`─── ↓ 12 more`), as in Scramjet 1.

## 2.242.1 — Suggested next steps in editors

### Fixed

- In editors and other clients of `scramjet acp`, the agent's suggested next steps are offered: as Scramjet's list to a client that knows its extensions, and as a message listing them to others (Zed, JetBrains IDEs), where the agent was told it could not suggest any.

## 2.242.0 — Commands' output shows in JetBrains IDEs

### Fixed

- In a JetBrains IDE (`scramjet acp` listed in `~/.jetbrains/acp.json`), a command's call keeps the command as its title and shows its output, as it runs and when done, in the IDE's terminal view, where it showed the output squeezed onto the title line and "No output" below.

## 2.241.4 — The Windows installer leaves PowerShell as it was

### Fixed

- Installing on Windows with `irm … | iex` no longer changes the PowerShell it ran in: the installer kept `$ErrorActionPreference` at `Stop` there, which turned later commands' ordinary errors into stops, and left its progress setting, variables and functions behind.

## 2.241.3 — Every image of an MCP tool's result

### Fixed

- An MCP tool's result holding several images sends the model all of them, where it sent only the first and said the others were not shown.

## 2.241.2 — Why a connection failed

### Fixed

- A request whose connection failed now says why and to whom, such as `request to api.example.com (provider github-copilot) failed: connection error: Connection reset by peer (os error 104)`, where it said only `request failed: connection error`. MCP servers' HTTP failures say why too.

## 2.241.1 — A long turn streams smoothly with Ctrl+O

### Fixed

- The full screen no longer redraws a whole turn at each streamed word: a long turn's earlier responses are kept as drawn, so a reply streaming after many calls stays smooth with their outputs shown whole (Ctrl+O), where a turn of 150 calls with 400-line outputs took about 150 ms a frame.

## 2.241.0 — A running `!` command expands with Ctrl+O during a turn

### Changed

- A `!` command typed during a turn shows at the conversation's end while it runs, as it does once ended, rather than in at most 20 lines under it: it scrolls with the conversation and Ctrl+O shows its whole output.

## 2.240.0 — The Wayland clipboard built in

### Added

- Under Wayland, copying and pasting text and images talk to the compositor itself (`ext-data-control-v1`, else wlroots' `wlr-data-control`, as sway, Hyprland, KDE and others offer), so `wl-clipboard` no longer needs installing; a copy stays pasteable after scramjet exits. Where the compositor offers neither (GNOME), `wl-paste`, `wl-copy` and XWayland are used as before.

## 2.239.1 — A clearer edit error

### Fixed

- An edit whose `edits` came as a string that is not valid JSON says so, with the parse error, instead of that it held no replacement.
- Building for Windows no longer warns `unused dependency x11rb`: it is a dependency on Unix only.

## 2.239.0 — The sandbox changed over ACP

### Added

- `scramjet acp` shows and changes the session's sandbox (`_io.github.leanandmean.scramjet/sandbox`) as `/sandbox` and `/add-dir` do: its mode, the network, and directories made writable or taken back, so a front end such as Flightdeck can offer them.

### Changed

- A refused `/sandbox` or `/add-dir` says why without an `Error:` in front, as its other refusals did.

## 2.238.0 — `@` file completion over ACP

### Added

- `scramjet acp` finds the project's files for an `@` reference (`_io.github.leanandmean.scramjet/files`), as the full screen's editor completes them, so a front end such as Flightdeck can offer them.

## 2.237.2 — Windows builds start again

### Fixed

- The Windows program starts again: 2.236.1's failed at once with "The procedure entry point WaitOnAddress could not be located", from a change in how Rust 1.100 links it. Each release's Windows archive is now run on Windows before it is published.

## 2.237.1 — An edit shows once in Zed

### Fixed

- In Zed and other ACP clients, an edit or a new file's write shows once, as the client's own diff; the same diff also showed as text above it. Flightdeck keeps its numbered diff.

## 2.237.0 — Commands' output shows in Zed

### Changed

- In Zed, `scramjet acp` shows a command's output as a terminal, live as it runs and when a session is reopened; Zed showed only the command before. Other clients are unchanged.

## 2.236.1 — Calls run together keep the reply's order

### Fixed

- Calls of one reply that run together are announced in the reply's order, so `scramjet acp`'s `call-N` ids follow it; under load a later call could take an earlier one's number.

## 2.236.0 — ACP lists and manages the MCP servers

### Added

- `scramjet acp` gives `/mcp` to front ends such as Flightdeck (`mcp`): each MCP server with how it is, its tools or why it failed, and `reconnect`, `enable` and `disable` for one or all.

### Fixed

- `scramjet acp` no longer refuses with "a turn is running" a request sent as soon as a compaction, a move in the tree, a fork or an MCP action answers.

## 2.235.0 — ACP lists the providers that take an API key

### Added

- `scramjet acp` lists the providers it takes an API key for (`api_keys`), each with where its key comes from now and never the key, so a front end such as Flightdeck can offer `/login`'s key entry.

## 2.234.0 — ACP says when a queued prompt goes in

### Changed

- `scramjet acp` tells a client that knows Scramjet's extension when a prompt it sent during a turn is queued (`queued`), and sends the prompt back as a user message where the agent takes it, so a front end such as Flightdeck can show it in its place rather than where it was sent.

## 2.233.0 — ACP shows calls running together as they run

### Changed

- `scramjet acp` shows the tool calls of a reply that run at the same time as they run, each under its own id, rather than holding a call back until the calls before it end.

### Fixed

- `scramjet acp` showed a write that made a new file without its diff when it ran beside an earlier call of the same reply.

## 2.232.0 — ChatGPT and GitHub Copilot hear from Scramjet

### Changed

- Requests to ChatGPT and GitHub Copilot, and ChatGPT's sign-in, now name the client `scramjet` (`originator` and `User-Agent`) rather than `scramjet-rs`.

## 2.231.2 — GitHub Copilot's sign-in described plainly

### Fixed

- In `scramjet acp`, GitHub Copilot's sign-in no longer tells the people choosing it about a protocol field; it reads "Sign in to GitHub with a device code".

## 2.231.1 — A prompt with images is not shown again

### Fixed

- In `scramjet acp`, a prompt carrying images no longer comes back as an empty user message, as if it were a command's expansion.

## 2.231.0 — ChatGPT's sign-in over ACP by a device code

### Changed

- In `scramjet acp`, signing in to ChatGPT gives a device code to enter at OpenAI's page, as `codex login --device-auth` does, in place of the browser login, which needed port 1455 free on the machine running Scramjet. A client on another machine (a phone through Flightdeck) can now sign in. `/login` in the terminal keeps the browser login.

## 2.230.1 — Permission requests show the call

### Fixed

- In `scramjet acp`, a permission request's `toolCall` carries the call's `title`, `kind`, `rawInput` and `locations`, as its `tool_call` update showed them, so a client can show what it allows without looking the call up.

## 2.230.0 — ACP passes ACP's test kit

### Changed

- In `scramjet acp`, `session/load` and `session/resume` of a session the connection has open go on with it between turns (load shows its branch again) rather than being refused; during a turn they are still refused.
- A session the connection does not know gets ACP's `-32002` with its `sessionId` in `data` from every method, not `-32602`.
- A model with no thinking levels keeps the `thought_level` option, offering the model's own only, so a client's options stay the same when the model changes.

## 2.229.0 — ACP titles a session by its first prompt

### Added

- `scramjet acp` titles a new, unnamed session by its first prompt's first line (`session_info_update`), as `session/list` already showed it, so a client's thread list names it at once.
- Its `usage_update`s carry the session's tokens (input, output, cache reads and writes) and the model's output rate in `_meta`.

## 2.228.0 — ACP offers a fork's next steps again

### Changed

- In `scramjet acp`, a fork or tree move back to a next-step list offers that list again, as the full screen does, rather than naming its steps; the step chosen runs in the session, and the fork's or move's answer comes once the list closes or that step's turn ends.

## 2.227.0 — ACP names a live turn's entries

### Added

- `scramjet acp` tells a client that knows Scramjet's extensions each entry a turn saves (`entry`: its `entryId`, its kind and the message, tool call or compaction that showed it), so the client can fork, move or label there without asking for the whole `tree`.

## 2.226.0 — ACP tells the working status

### Added

- `scramjet acp` tells a client that knows Scramjet's extensions what the full screen's working line says (`status`: waiting for the reply, compacting, summarizing a branch, retrying or held by the provider, with the wait left), and when a turn ends on a question the next prompt answers (`question`, with its text).
- A provider's request to wait (Retry-After) is a `notice` too.

## 2.225.0 — ACP catches a client up

### Added

- `scramjet acp` numbers each update, notification and request it sends a session's client that knows Scramjet's extensions (`seq` in `_meta`), and answers two new extension methods: `state`, what the session shows now (a turn running, the request waiting, a question, the queue, the model, autopilot, `--ask`, the sandbox, usage), and `events`, what it sent since a number during the current turn, so a front end that lost its client can catch it up.

## 2.224.0 — ACP asks for a sign-in

### Added

- `scramjet acp` answers `session/new`, or a prompt, with ACP's "authentication required" error (`-32000`) when the session's model needs a login not made yet, or no provider offers any model, so a client such as Zed can offer the sign-ins; nothing is sent to the provider.

### Fixed

- `scramjet acp`'s errors repeat their message under `data.details`, so Toad shows why a prompt failed instead of only "returned an error".

## 2.223.0 — ACP signs in

### Added

- `scramjet acp` offers `/login`'s sign-ins as `authMethods` (ChatGPT, GitHub Copilot and each package's login program): `authenticate` runs one, sending each page it opens to the client as a URL-mode elicitation, and `logout` signs out of all of them or one. Tokens stay in `auth.json`; open sessions read their providers again.

## 2.222.0 — ACP names replayed entries

### Added

- `scramjet acp`'s `session/load` replay names each message, reasoning, tool call and compaction's entry (`_meta["io.github.leanandmean.scramjet"].entryId`), the id `fork`, `navigate_tree` and `set_label` take, so a client can offer them on what it shows without asking for the `tree` first.

## 2.221.0 — ACP saves API keys

### Added

- `scramjet acp` saves an API key the client gives for a provider (`_io.github.leanandmean.scramjet/set_api_key` `{provider, key}`) in `auth.json`, as `/login`'s key entry does, for the servers its entry names; open sessions read their providers again, after the turn when one runs. The key is never sent back.

## 2.220.0 — ACP runs ! commands

### Added

- `scramjet acp` runs a command in the session's project as `!` does, or `!!` with `exclude` (`_io.github.leanandmean.scramjet/bash`), also while a turn runs, and answers with its output, exit code and whether it was stopped; `…/abort_bash` stops it. Its output goes to the model with the next prompt, after the turn when one runs.

## 2.219.0 — ACP reloads the settings

### Added

- `scramjet acp` reads the settings again in every open session (`_io.github.leanandmean.scramjet/reload`), as `/reload` does: the command sets, agents, skills, MCP servers, providers and context files, with what is wrong in them as notices, and the commands and models listed again. The MCP servers the client gave stay. It is refused while a turn runs.

## 2.218.0 — ACP moves in the tree and labels entries

### Added

- `scramjet acp` moves a session's conversation to one of its entries (`_io.github.leanandmean.scramjet/navigate_tree`), as `/tree` does: the prompt gone back to is given back to edit, a question gone back to is asked again, and with `summarize` the branch left is summarized first, shown as a compaction. It is refused while a turn runs.
- `scramjet acp` labels an entry, or takes its label away (`…/set_label`), as `/tree`'s labels do.

## 2.217.0 — ACP forks, branches and lists the tree

### Added

- `scramjet acp` forks a session before one of its prompts (`_io.github.leanandmean.scramjet/fork`), as `/fork` does, and answers with the new session and the prompt to edit; it branches the whole conversation into a new session (`…/branch`, optionally named), as `/branch` does. Both are refused while a turn runs.
- `scramjet acp` lists a session's entries as `/tree` does (`…/tree`), with the ids `fork` takes, labels and the current entry.

## 2.216.0 — ACP exports sessions and gives the usage

### Added

- `scramjet acp` exports a session on request (`_io.github.leanandmean.scramjet/export_html`), as `/export` does: a web page, or a session file for a `.jsonl` path, relative paths within the project; the answer names the file.
- `scramjet acp` gives `/usage`'s summary as data (`_io.github.leanandmean.scramjet/usage`): each provider's quota, then the requests, tokens and cost of today, this week, the last 30 days and by model.

## 2.215.0 — ACP compacts and renames sessions

### Added

- `scramjet acp` compacts a session on request (`_io.github.leanandmean.scramjet/compact`, with optional instructions), as `/compact` does, shown as compaction updates; it is refused while a turn runs, and prompts sent during it run once it ends. `session/cancel` stops it.
- `scramjet acp` renames a session (`_io.github.leanandmean.scramjet/rename`), as `/rename` does, and tells the client its new title; `initialize` lists the extension methods offered.

## 2.214.0 — ACP deletes saved sessions

### Added

- `scramjet acp` deletes a saved session (`session/delete`), as Ctrl+D in `/resume` does: to the trash when a `trash` command is installed, else for good. A session open on the connection is refused until it is closed; one already gone or never saved counts as deleted.

## 2.213.0 — ACP loads saved sessions

### Added

- `scramjet acp` loads a saved session (`session/load`), showing its current branch again before it goes on: the prompts, replies, reasoning, each tool call with its result, and compactions, so clients such as Toad can reopen past conversations. A turn that failed is said in a message of its own.

## 2.212.0 — ACP lists, resumes and closes sessions

### Added

- `scramjet acp` lists the saved sessions (`session/list`: a folder's or every project's, newest first, 50 a page, titled by their name or first prompt), resumes one in the folder it belongs to without replaying it (`session/resume`), and closes an open one, cancelling its turn (`session/close`).

## 2.211.0 — ACP sets the model and thinking level

### Added

- ACP sessions have `model` and `thought_level` config options: the providers' models grouped by provider, as `/model` lists them, and the current model's thinking levels, as Shift+Tab cycles them. A change is remembered as `/model` and Shift+Tab remember it, and one set during a turn applies at the turn's next pause; when the agent's `switch_scramjet_model` or a next step changes them, a `config_option_update` tells the client.

### Changed

- An ACP `autopilot` setting now applies at once, as do the other options, and turning it off while a next step's countdown runs stops the countdown.

## 2.210.0 — ACP offers next steps

### Added

- In `scramjet acp`, a finished command's next steps and the agent's suggested ones are offered to the client: as the `_io.github.leanandmean.scramjet/next_step` request to a client that knows Scramjet's extensions, which may also change the step's model, level and fresh session, else as an agent message that the next prompt answers. They used to be left out.
- ACP sessions have an `autopilot` config option (a boolean where the client offers those, else `on`/`off`): with it on, the recommended step runs after the 3-second countdown unless the client answers, holds it (`_io.github.leanandmean.scramjet/hold`) or a prompt comes.

## 2.209.0 — ACP asks questions in the client's forms

### Added

- In `scramjet acp`, the agent's select and confirm questions and a status report's abandon question are `elicitation/create` forms when the client offers them; a client without forms gets them as freetext questions, their options listed, which the next prompt answers. Project agents' consent and write grants are permission requests, where they were denied.

## 2.208.0 — ACP asks the client's permission

### Added

- `scramjet acp --ask` runs, where it was refused: each call `--ask` would ask about, and each publication waiting for approval, is a `session/request_permission` to the client (Allow, Allow all calls this session, Deny; Approve publication, Cancel). A turn cancelled meanwhile withdraws the request, and an answer that was not offered denies.

## 2.207.0 — ACP takes images while a turn runs

### Added

- In `scramjet acp`, a prompt with images sent while a turn runs is queued like any other: its images are saved to temporary files whose paths go before its text, as the full screen pastes an image, where it was refused before.

## 2.206.0 — ACP follows a next step's fresh session

### Added

- In `scramjet acp`, a next step that starts a fresh session sends `_io.github.leanandmean.scramjet/session_changed` with the new session's id to a client that knows Scramjet's extensions, and its updates then carry that id. Other clients keep their thread's id and are told in it that a new session started.

## 2.205.0 — ACP shows subagents' children

### Added

- In `scramjet acp`, a `subagent` call's updates carry its children (agent, task, state, replies and tool calls, usage) in `_meta`, as they run and in its result, and a line per child as the call's content for clients that read no `_meta`.

## 2.204.0 — ACP shows compactions and what commands sent

### Added

- `scramjet acp` reports a compaction as ACP's `compaction_update` (in progress, then completed with its summary, failed or cancelled) to a client offering `session.compaction`, and as an agent message to others; before, it was only a notice.
- A prompt that runs a skill or a command set's command is followed by a `user_message_chunk` with the text it sent in its place, marked with what was typed.

## 2.203.3 — `scramjet acp` stops cleanly on SIGTERM

### Fixed

- `scramjet acp` on SIGTERM cancels its running turns, killing their commands, answers their prompts `cancelled` and exits with status 143, as when its client closes stdin; before, it died at once and left a running command behind.

## 2.203.2 — Login tokens kept out of their endpoints' errors

### Fixed

- A login endpoint's error that echoes the refresh token or device code sent in its form (renewing a ChatGPT login, GitHub's device login) shows `[redacted]` in its place, and a credential cut across the end of a long error body no longer leaves its start shown.

## 2.203.1 — Credentials kept out of servers' errors

### Fixed

- A server's error that echoes a credential the request carried (an API key, an `Authorization` or other header from `models.json` or `auth.json`, an MCP server's headers) shows `[redacted]` in its place, in the full screen, `-p` and `scramjet acp` alike: model requests, model lists, logins, downloads and MCP's HTTP transport.

## 2.203.0 — The ACP client's MCP servers

### Added

- `scramjet acp` starts the MCP servers the client gives in `session/new`, over stdio or streamable HTTP (`mcpCapabilities.http`), with their variables and headers, for that session beside those of `settings.json`; one of the same name replaces the settings' entry, and runs though `disabledMcpServers` names it. A server it cannot take (the older SSE transport, a bad URL) refuses the session with what is wrong.

### Fixed

- In `scramjet acp`, `available_commands_update` no longer arrives before `session/new`'s answer, and `--retries` is followed.

## 2.202.0 — ACP's `max_tokens` and `refusal` stop reasons

### Added

- In `scramjet acp`, a turn whose reply stopped at the model's output token limit ends with `stopReason: max_tokens`, and one the model or the provider's content filter declined (Claude's `refusal`, a `content_filter` finish) with `refusal`, instead of an error; the text it gave stays, and a warning notice says why it went no further.

## 2.201.0 — Images in ACP prompts

### Added

- `scramjet acp` takes images in prompts (`promptCapabilities.image`): each goes to the model with the prompt's text, fitted to size as an `@` image is, and shows in the session as `[Image #N]`. A prompt with an image is never a command, and one sent while a turn runs is refused for now.

## 2.200.0 — ACP tool calls with their arguments and diffs

### Added

- In `scramjet acp`, each tool call carries its arguments (`rawInput`) and, for a read, edit or write, the absolute path it works on (`locations`, with a read's first line), so a client can follow along; a finished edit adds a `diff` per replacement, and a write that made its file a `diff` from nothing, beside the output.

## 2.199.0 — `scramjet acp`, a start of RPC mode

### Added

- `scramjet acp [options]` runs Scramjet as an Agent Client Protocol (v1) agent over stdio: `initialize`, `session/new`, `session/prompt` and `session/cancel`, with replies, reasoning, tool calls, their output and usage streamed as `session/update`s, commands and skills listed for the client, and a prompt sent during a turn steering it (`followUp` in its `_meta` queues it for the turn's end). Permission requests, next-step lists, images, the client's MCP servers and the other session methods come later (README).

## 2.198.0 — Local models' context counted as for every model

### Changed

- Compaction for a local model no longer corrects its chars/4 estimate by the runtime's count of earlier requests, nor asks Ollama to count a long request first: it goes by the larger of the usage the runtime reports and the estimate, as since 2.173.0. Session files no longer store `_scramjet_calibration` (those written by 2.179.0 to 2.197.0 read as before).

## 2.197.0 — Search tools answer as Claude Code's do

### Changed

- `grep`, `find`, `read` and `ls` that find nothing answer plainly again ("No matches found", "No files found matching pattern", the missing path), as Claude Code's tools do: grep no longer searches the rest of the project or drops its glob to show matches elsewhere, find no longer greps a phrase it was given, read no longer lists files of the same name, and ls no longer lists the nearest directory above a missing one.
- grep's errors are the pattern matcher's own, without the added advice to set `literal: true` or about line breaks in the pattern.

## 2.196.0 — Edits match as Codex's apply_patch does

### Changed

- An edit whose old text matches only with each line's indentation set aside now writes its new text as given, as Codex's `apply_patch` writes a patch's lines, rather than shifting it to the file's indentation or refusing it when the indentation differs unevenly.
- An edit no longer matches with escapes such as `\n` and `\"` read as the characters they stand for (2.186.0), which could apply a change other than the one sent, and a refused edit no longer says that its new text is already in the file.

## 2.195.0 — vLLM's models are not told apart by name

### Changed

- `/login` → Local models no longer recognizes gpt-oss on vLLM by its name to offer it low, medium and high: a vLLM model's thinking levels come only from how it answers the check, so one that thinks whatever it is asked is saved without levels, as any other.

## 2.194.0 — A reply of reasoning only ends the turn again

### Changed

- A Chat Completions reply that is only reasoning, with no answer and no tool call, ends the turn as on every other protocol, rather than being asked for again once (added in 2.188.0 for a habit of gpt-oss's).

## 2.193.0 — No renaming of gpt-oss's tool calls

### Changed

- Calls to tools by names Scramjet does not offer (gpt-oss's `search`, `open`, and `find` with a `query`) are no longer rewritten into grep, read and find: as for any other model, they are refused with the names of the tools that are offered. Scramjet carries no code for one model's habits.

## 2.192.0 — MCP servers outside the sandbox

### Changed

- MCP servers no longer start inside `--sandbox` (or the `sandbox` setting): they run with your environment and credential stores, as in Codex and Claude Code, so a server whose key is in a credential store (a search server's, say) works under the sandbox. Changing the sandbox with `/sandbox` no longer restarts them, and Scramjet's separate `sandbox-cache` for their `uvx` and `npx` is no longer used (it can be deleted from `~/.local/state/scramjet`).

## 2.191.0 — Ollama counts a long request before compaction

### Changed

- On an Ollama model (0.12.6 or later), when the estimate says the next request would be compacted or cut, Ollama is first asked to count it without cutting it. Conversations that fit are no longer compacted because the estimate ran 12–52% high, and the past-the-window notice gives Ollama's count. Where the request fits, Ollama keeps it cached for the real request, so this costs almost no time.

## 2.190.1 — Ollama's cut prompts not taken as measured

### Fixed

- On an Ollama model, a request past the window, which Ollama shortens by dropping the conversation's first messages, no longer has its shortened count taken as the measure of later requests; such a count made later estimates too low, so compaction could stop while Ollama kept dropping the start.

## 2.190.0 — What is there instead

### Changed

- `ls` given a directory that does not exist shows what the nearest directory above it in the project holds (50 entries at most), as a model guessing `src` otherwise spends its next call listing the project.
- `grep` with a `glob` that leaves out every file holding the pattern shows up to 20 lines in the files it left out (gpt-oss searched a Python project with `**/*.rs`).

## 2.189.0 — Did you mean

### Changed

- `read` given a file that does not exist names the project's files of the same name (for a `mod.rs`, `index.*` or `__init__.py`, also its directory's name as a file), as a model guessing a path (`src/agent/local/mod.rs` for `local.rs`) often means one of them.

### Fixed

- A `grep`, `find` or `ls` call with an empty `path` shows `in .` rather than `in ` with nothing after it.

## 2.188.1 — Matches elsewhere

### Fixed

- `grep` given a `path` in the project where the pattern is not found shows up to 20 lines elsewhere in the project that hold it. Local models (gpt-oss) kept searching `tests/` for tests that are in `src/`.

## 2.188.0 — Local models that stop to think

### Changed

- A Chat Completions reply that is only reasoning, with no answer and no tool call, is asked for again once, saying so. Ollama's gpt-oss now and then stops after reasoning about its next search, which ended the turn with nothing done.
- `find` given a plain phrase that names no file also shows up to 20 lines holding it as text, found as `grep` with `literal: true` would. Local models give `find` the text they look for, and often ignored the hint to use `grep`.

## 2.187.0 — No idle tools in -p

### Changed

- `-p` no longer offers `suggest_scramjet_next_steps`, which no one could answer there, nor, unless a message is a slash command (or `-`) or the continued session has a command waiting, `report_scramjet_command_status`. Small local models called them anyway; each request is also about 750 tokens smaller.

## 2.186.0 — Edits that spell escapes otherwise

### Changed

- An edit whose old text matches nowhere else is looked for with string escapes read as what they stand for: a line break for `\n`, `"` for `\"`, a line continued with `\` joined. Local models such as gpt-oss write a literal's value where the file has its source. Only the part the edit changes is written, and only when it spells no such escape; otherwise the refusal quotes the file's lines exactly.
- An edit refused because its old text is not there says when its new text already is, with the lines: the edit may have been applied already.

## 2.185.0 — Edits with other indentation

### Changed

- An edit whose old text matches nowhere, even loosely, is looked for with each line's indentation set aside, as Codex's patches are. Found with the same indentation missing or added on its lines, it applies, with the new text's lines shifted alike; lines copied with their indentation right stay as they are. Found with indentation differing unevenly, the refusal quotes the file's lines exactly. Local models such as gpt-oss drop the indentation of the lines they copy.

## 2.184.2 — A line break in a grep pattern

### Fixed

- grep given a pattern with a line break says it matches within single lines, instead of suggesting `literal: true`, which does not help there.

## 2.184.1 — Hints after a missed search

### Fixed

- grep's error for a pattern that is not a valid regex says to set `literal: true` to search for it as plain text, and `find` given a pattern with no glob characters that matches nothing says it matches file names and that grep searches contents. Local models such as gpt-oss passed text with `(` to grep and phrases to find.

## 2.184.0 — Replacing every occurrence

### Added

- The edit tool takes `replaceAll` on an edit (Claude Code's `replace_all` too), replacing every occurrence of its text instead of refusing one that is not unique; that refusal now says so.

## 2.183.0 — Where a refused edit's text is

### Changed

- An edit refused because its text occurs more than once says the lines where each occurrence starts ("Found 3 occurrences … on lines 12, 40 and 88"; the first ten, then how many more), so the model can add the right context without searching the file again.

## 2.182.4 — gpt-oss's find-in-page

### Fixed

- gpt-oss's `find` calls that carry its browser's `query` (text to look for, not a file pattern) run as a literal `grep`, where they failed for a missing `pattern`; its `max_results` on `find` sets the limit.

## 2.182.3 — Paths grep and find show

### Fixed

- `grep` and `find` show the files they find from the current directory (`src/agent/calls.rs`, not `agent/calls.rs` for a search in `src`, nor `calls.rs` for a file searched), as `rg` does, so the model reads them at the first try. Outside it they show the whole path. On Ollama's gpt-oss:20b, one edit task had 8 failed reads of such paths in 48 requests; two runs since had none.

## 2.182.2 — gpt-oss's other tool names

### Fixed

- gpt-oss's `search` calls with its browser's `query` (not grep's `pattern`) now run grep too, and `open` runs `read`; its `line_start` and `line_end`, given to either, read those lines. One edit task on Ollama's gpt-oss:20b had run 49 requests, 31 of them refused `search` calls, without making the edit; it now finishes in 20 to 50.

## 2.182.1 — gpt-oss finds grep

### Fixed

- gpt-oss calls grep `search`, the name of its training's browser tool, and kept calling it however often it was told no such tool exists: one task on Ollama's gpt-oss:20b ran 274 requests, 158 of them to `search`, and never finished. Such a call, carrying grep's `pattern`, now runs grep and stays in the conversation as grep.
- A call to a tool that is not offered is answered with the names of those that are.

## 2.182.0 — gpt-oss's thinking levels on vLLM

### Changed

- `/login` → Local models offers thinking levels for gpt-oss on vLLM, told by the weights' path vLLM lists: low, medium and high reach it as `reasoning_effort`; off and minimal are not offered, as vLLM refuses them. Such models were saved with no levels before.

## 2.181.1 — `localhost` answers at once on Windows

### Fixed

- Connections try a host's IPv6 and IPv4 addresses together, the next one 250 ms after the last unless it failed sooner, as Node does. On Windows, `localhost` is `::1` first: `/login` → Local models missed a runtime listening on `127.0.0.1` (WSL's Ollama, reached through mirrored networking), and each request to a `localhost` address could wait seconds before reaching it.

## 2.181.0 — gpt-oss's thinking levels on LM Studio

### Changed

- `/login` → Local models offers thinking levels for an LM Studio model that thinks but that `none` does not stop, such as gpt-oss: low, medium and high reach it, and off is not offered. Such models were saved with no levels before. A model LM Studio lists as reasoning counts as thinking even when the check's answer showed none.

## 2.180.0 — gpt-oss's thinking levels on llama.cpp

### Changed

- `/login` → Local models offers thinking levels for a llama.cpp model whose chat template takes `reasoning_effort`, such as gpt-oss's: low, medium and high reach its template; off is offered only where `none` stops its thinking. Such models were saved with no levels before.

## 2.179.1 — A stopped local runtime says how to start it

### Fixed

- A model a local runtime serves, sent a prompt while the runtime is not running, fails at once with how to start it (`ollama serve`, `vllm serve MODEL`, `lms server start`…), rather than retrying for 14 seconds and saying only "Connection refused".

## 2.179.0 — Local models' token count kept across restarts

### Changed

- On a model a local runtime serves, the runtime's last count of a request is saved in the session, so a session continued or resumed in a new process estimates its size from it rather than from chars/4.

## 2.178.0 — Local models keep their token count past a compaction

### Changed

- On a model a local runtime serves, how far its count of a request differed from the chars/4 estimate now carries over a compaction, `/new`, `/resume` and a `/tree` move, as a ratio, instead of starting again from chars/4, which ran 12–52% above Ollama's counts and compacted early.

## 2.177.1 — An Ollama model's window known before its first request

### Fixed

- A prompt to an Ollama model that is not loaded (after Ollama restarts, or once its keep-alive ends) loads it first and reads the window it is served with, so compaction and the over-window warning use it from the first request. Before, that request went with the window read earlier, which Ollama could cut silently.

## 2.177.0 — Local models follow a runtime's window reloaded mid-session

### Changed

- A session on a local model asks its runtime for the model's window again at each prompt, so a model loaded again with another window (Ollama restarted with another `OLLAMA_CONTEXT_LENGTH`, `lms load -c`, llama.cpp or vLLM started with other flags) is followed without starting again, and the change is said. Before, the first window read was kept until the process ended.

### Fixed

- The footer and compaction no longer go back to a local model's saved window after a model switch, a session switch or `/reload`, while its runtime serves it with another.

## 2.176.0 — LM Studio in Local models

### Added

- `/login` → Local models finds LM Studio at port 1234 (or an address given) and saves its models under `lm-studio`, each with the window LM Studio loaded it with (read from its REST API once the check has loaded it; the model's own maximum is shown before), whether it sees images, and its embedders left out. A model that thinks is asked whether `reasoning_effort` none stops it, and then offers off. LM Studio refuses a prompt past its window rather than cutting it, so compaction corrects its estimate by LM Studio's token counts.

## 2.175.2 — gpt-oss on Ollama offers no off

### Fixed

- `/login` → Local models asks an Ollama model that thinks once more whether `reasoning_effort` none stops it. One that keeps thinking, as gpt-oss does, is saved without an `off` level: its levels go as `reasoning_effort`, and off is taken as the lowest. Before, gpt-oss was offered off and kept thinking at medium. Models saved before keep their entry until checked again.

## 2.175.1 — Ollama's count taken on a first turn

### Fixed

- On an Ollama model, its count of a request below half its window now corrects compaction's estimate too, when the request was too small to have been cut (clear of the half window Ollama cuts to, and under the window by characters over four). A first turn reading a file on a small window no longer compacts early on the raw estimate.

## 2.175.0 — Local models count tokens as their runtime does

### Changed

- On a model a local runtime serves, compaction and the cutting of large tool outputs correct their characters-over-four estimate by the runtime's own count of the last request: by Ollama's when it is above half the window (below it the count may be of a prompt Ollama cut), by llama.cpp's and vLLM's always. Live against Ollama, chars/4 ran 19% over its count for the system prompt and tools; corrected, the next request's estimate was within 12 tokens, so compaction no longer runs early by that much.

## 2.174.0 — Local models fit a tool output too large for their window

### Changed

- On a model a local runtime serves, when compaction cannot bring a request under the window less the reserve for the reply, the request's largest tool outputs are cut in the middle, with a note saying so to the model, and a notice tells you once per turn; the session keeps them whole. Before, Ollama cut such a prompt to half its window without an error (20,681 tokens to 6,146 here). When the system prompt and tools alone fill the window, nothing is cut and the overflow notice stays.

## 2.173.0 — Local models say when a request overflows

### Changed

- On a model a local runtime serves, each request of a turn, the first included, is measured with its system prompt and tools as well as by the usage the runtime reports, which Ollama counts after cutting a prompt to fit; compaction runs on whichever is larger. When the request still passes the window, a notice says so once per turn, as Ollama then drops the conversation's start without an error.
- When the newest reply with its tool output alone is more than compaction keeps whole (`keepRecentTokens`), compaction summarizes everything before that reply instead of nothing, on every provider: a turn reading several large files at once could not be compacted at all.

## 2.172.0 — Compaction fits small local windows

### Changed

- On a model a local runtime serves, `compaction.reserveTokens` and `keepRecentTokens` are each capped at a quarter of its window. With their defaults (16384 and 20000), a window of 16k or less never compacted, and Ollama silently dropped the start of a longer conversation; a 40k one compacted at 24k yet kept 20k whole, so it compacted again at its next check.

## 2.171.0 — Local models compact within a turn

### Changed

- On a model a local runtime serves (`/login` → Local models), automatic compaction is checked before each request of a turn, not only between turns: a runtime such as Ollama drops what does not fit its window without an error, so a turn reading large files could lose its instructions before the overflow compaction other providers trigger could help.

## 2.170.0 — Local models follow their runtime's window

### Changed

- A session on a model saved from `/login` → Local models takes the window its runtime serves it with now (Ollama's once it has loaded the model, llama.cpp's and vLLM's from their lists) in place of the one saved, and says so when they differ, so compaction runs before the conversation outgrows it. Ollama cuts a prompt longer than its window without saying so, losing the instructions; `/login`'s warning for a small window now says that instead of claiming the runtime refuses it.

## 2.169.1 — A first login picks a model

### Fixed

- Logging in with `/login` (ChatGPT, GitHub Copilot, an API key or a package's login) when the session's model is one no provider offers, as on a first start with none, switches the session to the model a new session would start with, as saving a local model already did, instead of leaving it on a model it cannot reach.

## 2.169.0 — Thinking levels for local models

### Added

- A local model that thinks gets thinking levels that work: Ollama's are sent as `reasoning_effort` (off as `none`), and on vLLM and llama.cpp a model whose thinking stops when its chat template is asked (Qwen3's) gets off and high. The check in `/login` → Local models says which, and when the thinking comes as text in the answer, which flag of the runtime sends it apart. Check a saved model again to get them.

### Fixed

- Saving a local model when the session's model is one no provider offers (as on a first start with none) switches the session to it, instead of leaving it on a model it cannot reach.

## 2.168.0 — Local models in /login

### Added

- `/login` → Local models: Ollama, llama.cpp's server and vLLM found running on this machine, or a runtime at an address you give, with each model's context window as the runtime reports it. A model is saved in your `models.json` only after it has called a harmless tool; a failure says at which step (not reachable, key needed, no models, did not answer, no tool call) and what to change. Saved runtimes can be checked again or removed from the same list.

## 2.167.0 — The sandbox in a list

### Added

- `/sandbox` on its own opens a list of the session's sandbox: its mode (read-only, workspace-write or off), its network, "Add a directory…" and each directory granted, for the session or always here; Enter changes the mode or the network, adds a directory, or makes a granted one read-only again (and forgets it if it was granted always). `/sandbox` with an argument works as before, and so does `/sandbox` in line mode.
- `/settings` has Sandbox and Sandbox network rows: the mode and network new sessions start with (`--sandbox` still overrides them). A mode is not saved when the sandbox cannot start on this machine.

## 2.166.0 — Write access kept for a project

### Added

- When the agent asks for write access, you can allow it always for this project as well as for the session. The grant is kept in `sandbox-grants.json` beside your settings, under the project's path, never in the repository; each later session with a sandbox in that project starts with it. `/sandbox` lists it under "Always here", and `/sandbox remove DIR` forgets it.

## 2.165.0 — The agent asks for write access

### Added

- With a sandbox on, the agent is told which directories it can write, and asks for more with a new `request_permissions` tool, giving the directories and why; you allow them for the rest of the session or deny them. In `-p` and steps that autopilot runs, no one is there to answer, so the request is refused with a note the agent can pass on.

## 2.164.1 — Sandbox grants that hold

### Fixed

- In `read-only`, granting a directory that holds a repository and then a parent of the project no longer lets commands write the project; nor can they move it out from under its read-only mount by renaming a directory above it.
- Granting a directory inside a `.git`, `.scramjet` or `.agents` that stays read-only is refused (grant that directory itself) instead of making all of it writable; granting `/`, or `/dev`, `/proc`, `/run`, `/tmp` or what holds them, is refused, as it would bring back sockets that lead out of the sandbox.
- `/add-dir .` in `read-only` makes the project writable to writes and edits too, not only to commands; `/sandbox remove` restarts the MCP servers so that they lose the grant too.

## 2.164.0 — Changing the sandbox while working

### Added

- `/sandbox` shows the sandbox's mode, network, writable directories and what stays read-only in them, and changes the mode (`off` included) or the network without a restart.
- `/add-dir DIR`, and `--add-dir DIR` at start, as in Claude Code, let the sandboxed agent's commands, writes and edits change another directory for the session; its `.git`, `.scramjet` and `.agents` stay read-only unless granted by name. `/sandbox remove DIR` takes a grant back.

## 2.163.0 — Reading other harnesses' sessions

### Added

- The built-in `scramjet` set has a `reading-past-sessions` skill: where Scramjet, Scramjet 1, Pi, dreb, Claude Code, Codex, OpenCode, Cline and Posit Assistant keep a project's sessions, and which fields hold the prompts, tool calls, summaries and command reports. The agent's instructions point to it when earlier work on the project may hold a missing detail.

## 2.162.0 — Setting up a command set's repository

### Added

- The built-in `scramjet` set has a `setting-up-command-sets` skill: a new set's repository layout, and the decisions its author owns (SemVer releases or plain commits, Claude Code compatibility, license), recorded in its `CLAUDE.md` with what each means for an agent working there.
- `scramjet lint` warns when `plugin.json` gives a `version` but the repository's `CLAUDE.md` (or `AGENTS.md`) has no `## Versioning` section, and when the repository has `vX.Y.Z` tags but `plugin.json` gives no version.

## 2.161.0 — The linter catches what breaks a set elsewhere

### Added

- `scramjet lint` warns about `:` in command and agent file names (Windows cannot check them out), a set without `set.yaml`, tool names Claude Code denies for their case (`bash` for `Bash`, `find` for `Glob`) or that neither harness nor a configured MCP server has (with the closest name), statuses the harness refuses (`blocked`, `incomplete`…), `next:` candidates and `/set:command` mentions that name no command, `autonomy-defaults.yaml` edges their command's `next:` block never offers, and a `.claude-plugin/plugin.json` naming the set otherwise.

### Fixed

- `scramjet lint` points `autonomy-defaults.yaml` warnings at the line of the edge they name, counts agent files in its summary, and no longer repeats a file's path inside its messages.

## 2.160.0 — No command sets from ~/.local/share/scramjet

### Changed

- Command sets in `~/.local/share/scramjet` (or `SCRAMJET_CACHE`), where an old Scramjet 1 install seeded Mach 12, are no longer read: a stale copy there no longer runs. Each one found is named in a warning at start and in `scramjet list`, with what to do instead (for Mach 12, `scramjet install git:github.com/LeanAndMean/mach12`).

## 2.159.0 — The progress indicator means the agent is working

### Changed

- The terminal's progress indicator (OSC 9;4) stops while the agent waits for you (a question, next steps, an approval) and starts again when it works, so a tab that stops spinning means it is your turn.
- It is on by default in Windows Terminal, ConEmu, Ghostty 1.2+ and iTerm2 3.6.6+, told from the environment, and off elsewhere and inside tmux; `terminal.showTerminalProgress` (Terminal progress in `/settings`) still turns it on or off, and Claude Code's `terminalProgressBarEnabled` is read too.

## 2.158.0 — Provider packages listed as providers

### Changed

- A package that brings only providers (a `models.json`, with no commands, agents or skills), such as a company's provider package, is listed under `[Providers]` when a session starts, no longer under `[Command sets]`, and is not counted as a command set.

## 2.157.1 — No Scramjet 1 warnings in the home directory

### Fixed

- Started in the home directory, Scramjet 2 no longer takes Scramjet 1's `~/.scramjet/agent` (or `SCRAMJET_CODING_AGENT_DIR`) for a project command set named `agent`, which listed it in `scramjet list`, took the providers of Scramjet 1's `models.json`, and warned of each `mach12:` and `scramjet:` agent link there.

## 2.157.0 — Packages say which Scramjet they need

### Added

- A `models.json` can name the earliest Scramjet it works with, as npm's `engines`: `"engines": {"scramjet": ">=2.157.0"}`. An older Scramjet takes nothing from it but its `credentialFiles` and says which version it needs; `scramjet install` refuses such a package.
- `scramjet install`, and the start for a listed package, say when a package is a Scramjet 1 extension (a `package.json` with a `pi` manifest) rather than that it holds no command set.

### Changed

- The installers say where another `scramjet` (Scramjet 1's) is left unchanged, to run should Scramjet 2 fail, and, when they replace an earlier Scramjet 2, how to go back to it. The README's Install section says how to fall back.

## 2.156.0 — A day's cache on Responses

### Changed

- OpenAI Responses servers are asked to keep the prompt cache for 24 hours (`prompt_cache_retention`) at the default long retention, as in Scramjet 1, not only Chat Completions servers. A model whose `models.json` entry (or its provider's) sets `"compat": {"supportsLongCacheRetention": false}` is not asked.

## 2.155.0 — --api-key

### Added

- `--api-key KEY`, as in Scramjet 1: the requests to the model's provider carry KEY, as it is, for the run, in place of the key `/login` saved or `models.json` gives; `/login` shows it as the key from `--api-key`. A key with spaces is refused without repeating it.

## 2.154.0 — Cache retention

### Added

- `--cache-retention short|long` and the variable `SCRAMJET_CACHE_RETENTION` (or `PI_CACHE_RETENTION`; also `none`), as in Scramjet 1: `short` asks providers for their default caching (5 minutes on Anthropic's) instead of an hour, `none` for no caching. Long stays the default.

## 2.153.0 — Scramjet 1's command lines

### Added

- `--provider NAME`, as in Scramjet 1: `--provider P --model M` chooses `P/M`.
- `scramjet update --extensions` updates only the packages, `--extension NAME` one of them, `--self` only the program, and `--force` takes the newest release even when it is not newer, as in Scramjet 1.

### Changed

- `--verbose`, `--mode text`, `-ne` (`--no-extensions`) and `-np` (`--no-prompt-templates`) are taken, changing nothing, so Scramjet 1's aliases and scripts with them start. `--mode json` and `rpc`, `--extension`, `--prompt-template`, `--api-key` and `--model-definition` stop with what to do instead, rather than as unknown arguments.

## 2.152.1 — The ssh-agent in the hidden-stores note

### Fixed

- With `hideCredentials` set, a failed command's note no longer says the ssh-agent is hidden: only `--sandbox` keeps it out of reach.

## 2.152.0 — Credentials in every turn

### Changed

- The agent's tools see your credential stores in every turn by default, so `gh` and `git` over SSH work in a loop or autopilot turn too. `hideCredentials` set to `unattended` or `always` hides them as before.
- A command that failed for want of a hidden store tells the agent to ask you if the task needs that access, and to go on without it if it does not.

### Fixed

- The agent's commands no longer get the terminal, as in Scramjet 1, so an `ssh` passphrase or host-key prompt, or `sudo`'s, fails at once instead of waiting where nobody sees it.

## 2.151.0 — --offline

### Added

- `--offline`, as in Scramjet 1: the same as `SCRAMJET_OFFLINE=1`, so the start neither clones packages nor looks for a newer release. Scramjet 2 refused it as an unknown argument.

## 2.150.0 — MCP servers start again when used

### Changed

- An MCP server that failed to start or ended starts again when the model next uses it, a minute or more later, as in Scramjet 1; until then its tool calls say when. `/mcp reconnect` still starts it at once.

## 2.149.0 — Requests through HTTPS_PROXY

### Added

- Requests go through the `http://` proxy that `HTTPS_PROXY` or `HTTP_PROXY` names, with its `user:password@` if given, and not to the hosts `NO_PROXY` lists, as in Scramjet 1. Servers on this machine are always reached directly.

## 2.148.1 — Saying so when no provider offers a model

### Fixed

- `scramjet -p` with no provider set up stops at once with one error saying to log in or add providers, as Scramjet 1 does, rather than starting a turn that fails, printing a usage line and leaving a session file.
- With no provider set up, a prompt in the full screen says no provider offers any model, rather than naming a default model you never chose, and the footer shows `no-model` without an effort level.

## 2.148.0 — npm's packages, ready for Scramjet 1's update

### Added

- Each release can be packed for npm, as esbuild's are: `@leanandmean/scramjet` runs the program from a package of its own for each platform, so that `npm install -g @leanandmean/scramjet`, which Scramjet 1's `scramjet update` runs, brings Scramjet 2. They are not published yet.

### Changed

- When npm installed the program, `scramjet update self` says to update it with `npm install -g @leanandmean/scramjet`, and the start's notice of a newer release names that command, rather than replacing a file npm keeps.

## 2.147.1 — Lists keep their keys on a short screen

### Fixed

- A list longer than the screen, such as `/resume`'s or `/hotkeys`', cut its keys to one line, losing those at the end (Ctrl+D delete, Esc close); it now shows them on up to three lines and one or two rows fewer, as long as three rows stay in view.

## 2.147.0 — The scramjet set comes with the program

### Added

- The `scramjet` command set comes with the program, as it does with Scramjet 1: `/scramjet:troubleshoot`, its agents for designing, reviewing and diagnosing commands, and the `writing-scramjet-commands` skill, so a release needs nothing installed to write command sets. A release writes its files under `~/.local/share/scramjet/builtin/`; a set you install under the name `scramjet` replaces it.

### Fixed

- The agent can read the README when you ask it about Scramjet: a release, which has no checkout, used to point it at the build machine's path; it now writes its own README beside the built-in set.

## 2.146.0 — Commands name tools as Claude Code does

### Changed

- A command's `allowed-tools` may name the built-in tools as Claude Code does (`Bash`, `Read`, `Grep`, `Glob`, `Edit`, `Write`), as agents' `tools` already could, so one command file serves both; Claude Code matches those names case-sensitively and asks for, or in `dontAsk` mode refuses, a tool listed as `bash`. The `scramjet` set's command lists them so.

## 2.145.0 — Import Scramjet 1's setup

### Added

- `scramjet import` copies your Scramjet 1 setup from `~/.scramjet/agent`: settings (merged into yours, your keys kept; paths made absolute, npm packages left out), `models.json` providers that have a `baseUrl` and an `api`, keybindings, ChatGPT's and GitHub Copilot's logins, your own agents, themes, skills and context files. It never replaces a file, lists what it leaves and why (API keys, providers that only changed a built-in one, command sets' agents, extensions, prompts, sessions), and `--dry-run` only lists. The first start that finds Scramjet 1's settings and none of yours says so, once.
- `install.sh` (Linux, macOS) and `install.ps1` (Windows) install the newest release in one line, checked against its `SHA256SUMS`; on Windows the program's directory goes first on your user `Path`, ahead of Scramjet 1's npm directory, and on Linux and macOS the line to add is shown when another `scramjet` comes first.

## 2.144.0 — Unattended turns say why git and gh fail

### Changed

- When a command run with the credential stores hidden fails and runs `git`, `gh`, `ssh` or another program whose login lives in them, its result says the stores are hidden and why (`hideCredentials`, or `--sandbox`), so that the agent tells you instead of taking "Host key verification failed" or "not logged in" for a fault.

## 2.143.1 — Quiet when output is cut short, and a guide from Scramjet 1

### Fixed

- `scramjet --help | head`, and any other command whose output is cut short, ends quietly instead of with "failed printing to stdout: Broken pipe".
- An `npm:` entry in `packages`, Scramjet 1's, says so instead of "not a directory".

### Added

- The README's "Coming from Scramjet 1" says which of `~/.scramjet/agent`'s files to copy and what does not carry over, and Install how to keep both programs' `scramjet` on the `PATH`.

## 2.143.0 — 300 model requests before a turn stops

### Changed

- A turn, and a subagent's, stops for you after 300 model requests rather than 200 ("stopped after 300 model requests in one turn").

## 2.142.1 — Fixes from the first runs on macOS and Windows

### Fixed

- On Windows, a package from a local repository given as `file:///C:/path/repo` is cloned under `~/.local/share/scramjet/git/localhost/C/path/repo`, and a source path's `..` is refused between `\` as between `/`.
- On macOS, `--ask`'s question for a write outside the project says "through a symlink" only when one leads there, not for every path under `/var`, which is a link to `/private/var`.
- Source checkouts on Windows keep LF line ends (`.gitattributes`), which the built-in instructions and changelog need.

## 2.142.0 — The start says when a newer release is out

### Added

- The full screen's start says when a release newer than the running one is out, and that `scramjet update self` installs it. It looks at `LeanAndMean/scramjet`'s release list at most once a day, in the background, so what it finds shows at the next start; `SCRAMJET_OFFLINE` turns it off. The last finding is kept in `~/.local/state/scramjet/version.json`.

## 2.141.0 — scramjet-rs's versions under their own heading

### Changed

- The changelog keeps the 0.x versions, from before scramjet-rs became Scramjet 2, under a `scramjet-rs` heading of their own; `/changelog` and What's new show it above the first of them.

## 2.140.0 — Scramjet 2's version, and updates from its public releases

### Changed

- The version is now 2.140.0: Scramjet 2's major, the minor and patch counting on from 0.139.0's. Its releases are GitHub prereleases until one is called stable.
- `scramjet update self` takes the newest release of the public `LeanAndMean/scramjet` over HTTPS, with no `gh` needed, prereleases included, still checked against its `SHA256SUMS` and run before it replaces the program. Until Scramjet 2's first release there, it finds only Scramjet 1's older versions and says the program is up to date.

# scramjet-rs

This Scramjet was scramjet-rs, "Scramjet in Rust", until 2.140.0. Its versions then were 0.x, and until 0.139.0 its program was `scramjet-rs`.

## 0.139.0 — The command is `scramjet`

### Changed

- The program is `scramjet` (`scramjet.exe` on Windows), no longer `scramjet-rs`: `--help`, error messages, the banner, the terminal's title and the instructions name it so, `/export` writes `scramjet-session-….html`, and release archives are `scramjet-VERSION-ARCH-OS.tar.gz`. Scramjet 1's npm package also installs a `scramjet`: whichever comes first on the `PATH` runs (`which -a scramjet`). `cargo install --path .` installs the new name beside an older `scramjet-rs`, which stays until removed.
- Text that compares with Scramjet 1 now says "Scramjet 1".

## 0.138.1 — Scramjet 1's agent directory under a ~

### Fixed

- A `SCRAMJET_CODING_AGENT_DIR` starting with `~` keeps that directory's `auth.json` hidden from the agent's tools, as before 0.138.0.

## 0.138.0 — Scramjet 2's directories

### Changed

- scramjet-rs keeps its files where Scramjet 2 will: settings, credentials, models and keybindings in `~/.config/scramjet/` (beside Scramjet 1's `autonomy.yaml`), sessions and other state in `~/.local/state/scramjet/`, packages in `~/.local/share/scramjet/git/`. Files in the `scramjet-rs` directories are not moved for you: move them over yourself.
- Your own agents, skills, themes, `SYSTEM.md` and global `CLAUDE.md`/`AGENTS.md` are read from `~/.config/scramjet/`; Scramjet 1's `~/.scramjet/agent` is no longer read (its `auth.json` stays hidden from the agent's tools), and bash commands no longer get its `bin` (Scramjet 1's `rg` and `fd`) on their `PATH`.

## 0.137.0 — CLAUDE.local.md

### Added

- A `CLAUDE.local.md` beside a `CLAUDE.md` or `AGENTS.md` (in the project, the directories above it or `~/.scramjet/agent`) is read after them, as Claude Code reads it: instructions of your own that stay out of version control. `--no-context-files` leaves it out too.

## 0.136.2 — Updating on Windows while another session runs

### Fixed

- On Windows, `scramjet-rs update self` failed with `Access is denied` when a session started before the previous update was still running, as the copy moved aside then could be neither removed nor replaced. Each update now moves the running program to a free `scramjet-rs.exe.old` name and removes those no session runs any more.

## 0.136.1 — MCP servers that are slow to start the first time

### Fixed

- A program-run MCP server that took more than 10 seconds to answer, as `uvx` or `npx` do the first time while they download it, failed with `conflict initialized response id: expected 1, got 0`. Such servers now get the `initialize` handshake first, as Claude Code sends it, and have the full 30 seconds to start.

## 0.136.0 — Skills honor ignore files

### Changed

- Skill discovery leaves out what the `.gitignore`, `.ignore` and `.fdignore` files in a skills directory and its subdirectories ignore, as Pi does, so drafts and build output kept beside skills are not loaded; `scramjet-rs lint` skips them too. The rules read as git reads them: a pattern without a `/` matches at any depth, and the nearest file's rule wins.

## 0.135.0 — Windows: subagents run commands, read-only

### Changed

- On Windows, subagents get their shells (bash, PowerShell, cmd) instead of none, so Mach 12's reviewers can run `git` and `gh`. Their commands run at Windows' low integrity level: they can read, but cannot change files on this computer's disks, and get a `TEMP` of their own that is removed after each command. Unlike Linux's sandbox they keep the network and can read the credential stores, and they can still write to WSL's files and network drives; a notice says so once per run. An agent listing `Bash` gets PowerShell where Git Bash is not installed.

## 0.134.1 — Windows: `-p` no longer waits on a program left running

### Fixed

- On Windows, a program a command left running in the background (`start /b`, `&`) no longer holds `-p`'s output open after scramjet-rs exits, so a script or pipe reading it ends with the run.

## 0.134.0 — A package's programs from its releases

### Added

- A git package's `models.json` can name a program in `release` (`{"repository": "OWNER/REPO", "program": "PATH"}`): `install`, `update` and a start that clones the package download it for this machine from the release of the clone's newest `vX.Y.Z` tag through `gh`, check it against the release's `SHA256SUMS` and unpack it to PATH, so the package's users need no compiler. The private provider package does so from its 0.3.0 for Linux and Windows on x86_64.

## 0.133.0 — Command sets with their own skills, and the command-writing skill

### Added

- A command set's own skills, in a `skills/<name>/SKILL.md` at its top as a Claude Code plugin's, load with the set; `install`, `list` and `/settings` count them, and `scramjet-rs lint` checks them as they load.
- The `writing-scramjet-commands` skill comes with the `scramjet` set, rewritten for scramjet-rs: the format it reads (file names without `:`, frontmatter, `next` policies, `autonomy-defaults.yaml`), the `completed` and `abandoned` statuses, and `scramjet-rs lint --strict`. After installing the set, take Scramjet's `~/repos/scramjet/packages/scramjet/skills` out of the `skills` setting, which would otherwise come first.
- The `scramjet` command set lives in this repository, `sets/scramjet`: `/scramjet:troubleshoot` and the six read-only command-authoring agents, in Mach 12's new form (no `:` in file names, Claude Code's tool names, only the `completed` and `abandoned` statuses). Install it with `scramjet-rs install ~/repos/scramjet-rs/sets/scramjet` in place of Scramjet's copy (`scramjet-rs remove scramjet` first).

## 0.132.0 — `scramjet-rs lint`

### Added

- `scramjet-rs lint [--strict] [--json] DIR...` checks a command set, or a package's sets, in place of Scramjet's Node `scramjet-command-lint`, in its output format: as errors the files the harness would skip (commands and agents), as warnings what it would ignore and commands without an early `## Goals` list or with their arguments outside one `<user-context>` (delegate-only: `<caller-context>`) block. It accepts files named without `:`, so Mach 12's own repository passes. The agent's instructions name it.

## 0.131.0 — Agent files with Claude Code's tool names

### Added

- An agent file's `tools` and `disallowedTools` may name tools as Claude Code does: `Read`, `Write`, `Edit` (and `MultiEdit`), `Bash`, `PowerShell`, `Grep`, `Glob` (scramjet-rs's `find`) and `LS`, so one agent file serves both. Mach 12's own repository names them so.

## 0.130.0 — Command set files without `:` in their names

### Added

- A command set's files may be named `commands/<name>.md` and `agents/<name>.md` (an agent's frontmatter `name:` without its set too), still run as `/<set>:<name>`: Git for Windows cannot check out a name with `:`. `<set>:<name>.md` keeps working; a name given both ways is registered once, with a warning.
- A set's name comes from its `set.yaml`'s `name`, else from its directory's, so a repository's clone can hold a set under any directory name.

## 0.129.0 — The shell of `!` commands on Windows

### Added

- On Windows, `!` and `!!` commands run in bash when Git Bash is found, else in PowerShell, or in the shell `/settings` → Shell of ! commands chooses (`defaultShell`: `bash`, `powershell` or `cmd`, Claude Code's key). Before, without Git Bash they failed.

### Changed

- On Windows without Git Bash, a `models.json` `!command` value (an `apiKey` or header) runs in PowerShell, as the agent's `powershell` tool does, rather than in cmd.

## 0.128.0 — PowerShell and cmd tools on Windows

### Added

- On Windows the agent has a `powershell` tool, on by default: PowerShell 7 (`pwsh`) where it is installed, else Windows PowerShell 5.1, its description naming the edition and what 5.1 lacks. A `cmd` tool, off by default, runs a cmd.exe command line (`tools` in `/settings`). Both print UTF-8, end whole on Escape or a timeout, and list what they left running.
- On Windows without Git Bash the `bash` tool is off, and each launch says so and how to get it; `/settings` marks a shell that is not found. `!` commands still need bash there.

## 0.127.0 — All seven tools by default; grep and find built in

### Changed

- The agent has all seven tools by default: read, bash, edit, write, grep, find and ls (`tools` in `/settings` narrows them).
- `grep`, `find` and `@` file completion are built in, with ripgrep's libraries: nothing is downloaded into `~/.scramjet/agent/bin` and neither ripgrep nor `fd` is needed. They answer as before, ignore files honored and credential stores left out.
- A subagent whose file lists no `tools:` gets the read-only ones of the agent's own tools, as Claude Code's inherit; `disallowedTools` in its file removes some. Subagents keep `grep` and `find` where the read-only sandbox is missing, as on Windows.

## 0.126.1 — Ctrl+Backspace on native Windows, selections across a wrapped row

### Fixed

- In the native Windows program, Ctrl+Backspace deletes a word also when Windows Terminal took over a console started elsewhere (its default-terminal handoff, which leaves `WT_SESSION` unset).
- Shift+Left and Shift+Right across the end of a wrapped row in the prompt no longer show stray characters on both rows.

## 0.126.0 — Windows: stopped commands end whole, and unattended turns run them

### Changed

- On Windows, turns nobody started (`-p`, autopilot, a next step that runs by itself) run bash, grep and find with the credential stores not hidden, saying so once, instead of refusing them: scramjet-rs has no sandbox there yet. Subagents' commands stay refused.
- On Windows, a bash call whose shell ended while programs it started still run lists them, with how to stop one.

### Fixed

- On Windows, Escape or a timeout now ends every program a bash call started, also those whose parent had already ended (as `sleep` under Git Bash): each call runs in a job of its own.

## 0.125.0 — The program updates itself from releases

### Added

- `scramjet-rs update self` replaces the program with the newest release of `LeanAndMean/scramjet-rs`, downloaded through `gh` while the repository is private: the archive must match the release's `SHA256SUMS` and the program in it must run and give the release's version before it replaces this one. `scramjet-rs update` now updates the packages, then the program.

## 0.124.0 — What's new, and the changelog in a view of its own

### Added

- The first start on the full screen after scramjet-rs changed version opens What's new: the changelog of the versions since the one run before, newest first, in a view that scrolls on its own and Escape closes. The very first start records the version without showing it; a resumed session or a prompt given on the command line skips it until the next plain start.
- `collapseChangelog` (Changelog in `/settings`) shows each version's title line first; `d` switches between titles and whole versions in the view.

### Changed

- `/release-notes` (`/changelog`) opens the same view on every version, rendered as markdown, instead of writing the changelog into the conversation.

## 0.123.0 — Bash calls a model can find and stop

### Changed

- A bash call without a `timeout` now stops after 30 minutes, so a command that hangs for good ends; a longer `timeout` still holds.
- Each call's shell is named `scramjet-rs-bash-PID-N` (its `$0`, also in its error messages), so `ps` tells the calls apart and `pkill -f` stops one.
- A call that ends while processes it started still run lists them in its result, with their process group and the `kill -- -GROUP` that stops them all.

## 0.122.0 — Project command sets approve their own publications again

### Changed

- A command set inside a project (`.scramjet/<set>/`) may again mark its own commands' publications `auto-approve` in its `autonomy-defaults.yaml`, as in Scramjet; 0.97.7 had ignored that with a warning. A project's `autonomy.yaml` still cannot set publications.

## 0.121.0 — Prompt rows without dots

### Changed

- The prompt's rows after its first start with two spaces, under the text after `> `, rather than `. `, as in Claude Code and Codex.

## 0.120.0 — Retries spread out

### Changed

- A failed request retried without a Retry-After from the provider now waits its doubling backoff give or take a tenth (as Codex does), so that subagents failed together are not all sent again at the same moment. A provider's Retry-After is still waited exactly.

## 0.119.0 — Other scramjet-rs processes wait out a provider's Retry-After too

### Changed

- A provider's Retry-After now also holds the user's other scramjet-rs processes, other sessions and `-p` runs, sending to the same model there: they wait until then and start a quarter of a second apart, rather than each being refused in turn. The waits are kept in `$XDG_RUNTIME_DIR/scramjet-rs-cooldown` (else a private directory in the temporary directory).

## 0.118.1 — Requests held by a Retry-After start one after another

### Fixed

- Requests held by a provider's Retry-After no longer all reach it at the same moment when the wait ends: they start a quarter of a second apart, the refused request first, so parallel subagents are not refused together again. A longer wait given meanwhile is waited out too.

## 0.118.0 — Requests wait out a provider's Retry-After together

### Changed

- When a provider answers a request with Retry-After, the other requests this process sends to the same model there, the main agent's, subagents' and compactions', wait until then before they are sent, rather than each being refused in turn. The status line says `Provider asked to wait, sending in Ns`; Escape stops the wait. A wait longer than `retry.provider.maxRetryDelayMs` is not waited for.

## 0.117.0 — At most 8 subagents at once

### Changed

- At most 8 subagents run at once in a scramjet-rs process, whatever calls and conversations started them; the others wait their turn in the order they were asked for, and Escape stops those waiting. Several `subagent` calls in one reply used to run up to 4 children each, so three of them ran 12.

## 0.116.1 — `/status`, `/hotkeys`, `/mcp` and `/usage` follow a theme change

### Fixed

- What `/status`, `/session`, `/hotkeys`, `/mcp` and `/usage` showed in the conversation kept the colors of the theme in use when they ran; it now takes a new theme with the rest of the screen.

## 0.116.0 — `!` commands that end during a turn join the conversation

### Changed

- A `!` or `!!` command run in the full screen while a turn runs now shows at the conversation's end as soon as it ends, where it scrolls and Ctrl+O expands it, instead of staying cut to a few lines above the status line until the turn ends. Only the one still running stays there. The session still adds it after the turn, in the same place.

## 0.115.1 — `bg` lets a stopped turn run on

### Fixed

- After Ctrl-Z during a turn outside the full screen (as in `-p`), `bg` now lets the turn run on in the background, printing its reply there, instead of stopping it again at once (`Stopped (tty output)`). The status line waits for `fg`, which also brings back the turn's keys; a backgrounded run now exits on SIGTERM rather than stopping for the terminal. The full screen still stops when put in the background, as vim does.

## 0.115.0 — `/resume` continues a session in its own folder

### Changed

- A session of another folder chosen in `/resume` (Tab) now continues in that folder, as in Scramjet: tools run there, and that project's `AGENTS.md`, command sets, skills, themes and MCP servers apply; the footer shows its folder. A session whose folder no longer exists is still forked into this project, saying so.

## 0.114.2 — A stopped command's note follows the stop

### Fixed

- When a command's turn fails or is cancelled, `/NAME is waiting for you. Reply to continue.` now shows after the `Error: …` or `(cancelled)` that ended it, not before.

## 0.114.1 — Exported pages label commands and skills as the screen does

### Fixed

- `/export` and `--export` show a command's or skill's expansion under `[command] NAME` or `[skill] NAME`, without its tags, and compactions and branch summaries under `[compaction]` and `[branch]`, as the screen labels them.

## 0.114.0 — An edited command runs as edited

### Changed

- A command runs as its file says at that moment, when typed, taken as a next step or delegated, rather than as it was when scramjet-rs started or last ran `/reload`. A long-running session that edits its own commands (or chains through fresh sessions) no longer sends their old text. A file that no longer reads as that command leaves the last version found.

## 0.113.0 — The conversation stays in the terminal after exit

### Added

- Scramjet's `retainTranscriptOnExit` setting (Retain transcript in `/settings`, off by default): on exit, the full screen writes the whole conversation, the prompt and the footer into the terminal's scrollback, as they were on the screen, rather than leaving nothing behind.

## 0.112.0 — The terminal's tab shows the agent working

### Added

- Scramjet's `terminal.showTerminalProgress` setting (Terminal progress in `/settings`, off by default): while a turn, a compaction or a `!` command runs, the full screen tells the terminal it is busy (OSC 9;4), which Windows Terminal shows as a ring in the tab and progress on the taskbar, and clears it when the work ends or the screen is left. tmux does not pass it on.

## 0.111.0 — Lists' keys on narrow terminals, and /resume's notes that go

### Changed

- A list's keys that do not fit beside its title go on under it, on up to two more lines where the screen has room, rather than being cut off: `/resume`'s delete and rename keys now show below about 100 columns, and `/tree`'s filter keys at 80.
- `/resume`'s notes after a key (`Session deleted`, `Failed to rename: …`) go by themselves after 2 seconds, 3 for a failure, as in Scramjet, rather than staying until the next key.

## 0.110.0 — Images sent as they are, or not at all

### Added

- Scramjet's image settings: `images.autoResize` (on: images over 2000x2000 pixels or 4.5 MB that the agent reads or a prompt attaches are scaled down; off: sent as they are) and `images.blockImages` (on: no image goes to any model, each replaced by `Image reading is disabled.`, also in the conversation already held). `/settings` has a row for each (Resize images, Block images), applied at once.

## 0.109.1 — Next-step and approval settings safe alongside Scramjet

### Fixed

- `/settings` now takes Scramjet's update lock (`autonomy.yaml.lock`) while it changes an `autonomy.yaml`, so a next-step or publication setting saved by Scramjet at the same moment is no longer lost. A lock left by a process that has ended is taken back; one held by a running process is waited for briefly, then the change is refused with `update lock is busy`.

## 0.109.0 — Wheel, prompt height and completion rows as you set them

### Added

- Scramjet's layout settings: `scrollWheelStep` (3 lines a notch of the mouse wheel), `editorMaxHeightPercent` (30: the most rows the prompt's text takes, as a share of the screen's) and `autocompleteMaxVisible` (5 entries in a completion list), each kept within Scramjet's range. `/settings` has a row for each (Wheel scrolls, Prompt height, Completion rows), applied at once.

## 0.108.2 — Models no longer claim the next-step record

### Fixed

- The record of a next step chosen (or dismissed) now tells the model that the harness added it, so models stop taking it for a call they made by mistake. The session and the screen keep Scramjet's record as before.

## 0.108.1 — No status line left after SIGTERM

### Fixed

- When `-p` is ended by SIGTERM or SIGHUP, its status line (such as `Running` or a retry's countdown) is erased, so the shell's prompt no longer follows it on the same row.

## 0.108.0 — Compaction as you set it

### Added

- The `compaction` setting, in Scramjet's format: `enabled` (false: the conversation is never compacted by itself, only by `/compact`), `reserveTokens` (16384: compaction runs once the context passes the model's window less this, and summaries are capped by it) and `keepRecentTokens` (20000, the latest part kept whole), with `branchSummary.reserveTokens` for `/tree`'s summaries. `/settings` has an Auto-compact row, and `/reload` applies them.

### Changed

- The footer says `auto` beside the context only while compaction runs by itself, as Scramjet's.

## 0.107.0 — Retries as you set them

### Added

- The `retry` setting, in Scramjet's format: `enabled`, `maxRetries` (3), `baseDelayMs` (2000, doubled at each retry) and `provider.maxRetryDelayMs` (60000; 0 for no limit) say how a request that failed transiently is sent again. `/reload` applies them, and `--retries N` still overrides the number for the run.

## 0.106.0 — The session in the terminal's title

### Added

- The full screen titles the terminal's tab or window `scramjet-rs - NAME - FOLDER` (the session's name once it has one, and the project's folder), as Scramjet does, and clears the title when it leaves the screen, at the exit and while the external editor runs.

## 0.105.0 — Your own shell and lines before each command

### Added

- The `shellPath` setting names the shell that runs the agent's and your `!` commands (subagents' and the sandbox's too), in place of bash, as in Scramjet; one that is not there fails the command saying so. `shellCommandPrefix` runs its lines before each command, for example `shopt -s expand_aliases` and your aliases.

## 0.104.1 — One `!` command at a time

### Fixed

- On the full screen, a `!` command typed while another runs with no turn going is now refused with `A bash command is already running`, as during a turn and as in Scramjet; before, both ran at once.

## 0.104.0 — Sessions in a directory of your choice

### Added

- `--session-dir DIR` and the `sessionDir` setting save and find sessions in DIR rather than in the project's directory under `~/.local/state/scramjet-rs/sessions`, as in Scramjet; a relative DIR is from the current directory. `-c`, `-r`, `/resume` and `--session ID` look there, whatever project a session there was of; `/resume`'s Tab still lists every project's, and `/usage` counts the sessions there.

## 0.103.1 — A key command's children end with it on Windows

### Fixed

- On Windows, a `models.json` key command that is cancelled or runs past 10 s now ends with the programs it started; before, only its shell was stopped.

## 0.103.0 — Keys printed by a command

### Added

- A `models.json` `apiKey` or header value starting with `!` is a command, as in Scramjet: it runs with `sh` (10 s at most) each time a request or a model-list read is sent, and what it prints is the value, so a key can come from a password manager (`"apiKey": "!pass show openrouter"`) rather than sit in a file the agent's tools can read. A command that fails stops the request with what went wrong, never with what it printed. `/login` takes such a key too.

## 0.102.0 — Packages from a directory, with their skills and themes

### Added

- `scramjet-rs install DIR` of a directory that is not itself a command set installs it as a package, recorded in the settings' `packages` as Pi records a local path: its command sets, and its `skills` and `themes` directories, are loaded, and sets added to it later come at once. `install ~/repos/scramjet/packages/scramjet` brings Mach 12, `scramjet`, its skill and its theme; sets of it installed in `commandSets` before move into the package. `remove DIR` takes it out.
- A package from git brings its `skills` and `themes` directories too.

### Changed

- A theme file with a built-in theme's name and the same colors is no longer reported as skipped.

### Fixed

- A package's top directories count as command sets only when their `commands` or `agents` hold markdown, or they have a `models.json` or `set.yaml`: Scramjet's `dist` and `src`, whose `commands` hold code, were installed as empty sets.

## 0.101.0 — Ctrl+Backspace in Windows Terminal

### Added

- In Windows Terminal, Ctrl+Backspace deletes the word before the cursor in the prompt and in lists' searches, where it deleted one character; in `/resume` with an empty search it deletes the selected session, once confirmed, as in Scramjet (`app.session.deleteNoninvasive`). Ctrl+W and Alt+Backspace now delete a word in lists' searches too.

## 0.100.0 — Regular expressions in `/resume`'s search

### Added

- A search starting `re:` in `/resume` (and in `/model` and the other searched lists) is a case-insensitive regular expression, as in Scramjet's session search: `re:v\d+\.\d+` finds the sessions naming a version. Matches starting earlier come first; an empty or invalid one matches nothing.

## 0.99.3 — Thinking levels a model's map renames are sent as named

### Fixed

- A `thinkingLevelMap` that sends a level as a text of its own (`"off": "disabled"`, `"xhigh": "max"`) now sends that text for that level, in Responses, Messages and Chat Completions, as Scramjet does; before, `off` became the next level up and a renamed level could become a lower one. Shift+Tab, the footer and `/settings` show Scramjet's level names (`xhigh`), not the text sent.

## 0.99.2 — SIGTERM no longer leaves the editor behind

### Fixed

- SIGTERM while `$VISUAL` or `$EDITOR` has the terminal (Ctrl+G, or a `/settings` row) passes on to the editor and waits up to 5 seconds for it to end before exiting, so it can save and give the terminal back itself, rather than being left to stop in the background at its next read. The prompt's temporary file is removed, as after an edit.

## 0.99.1 — A full disk no longer empties a hard-linked file

### Fixed

- `write` and `edit` on a file with other hard links, or owned by someone else, which they write in place, now find room for the new text before cutting the old, so a full disk leaves the file as it was rather than empty.
- On Windows, `read` of a directory says it is a directory (use `ls`) rather than `Access is denied`, and `scramjet-rs remove` takes a `~\…` path, as `install` writes them and Windows' shells pass `~` on as typed.

## 0.99.0 — What another user left where scramjet-rs looks is left out

### Changed

- `CLAUDE.md` and `AGENTS.md` files in the project and the directories above it, the project's `.scramjet/SYSTEM.md`, `APPEND_SYSTEM.md`, `autonomy.yaml`, command sets and agents, and `.agents/skills` directories are now left out when a user other than you or root owns them, as Git refuses such repositories. A session started in `/tmp` no longer takes a `/tmp/AGENTS.md` another user put there. Each one left out is listed under `/settings` → Installed.

## 0.98.7 — MCP calls' arguments shown in full before approval

### Fixed

- With `--ask`, an MCP call whose arguments are too long for its call line (over 200 characters) now shows them in full above the approval question, so nothing past the cut is approved unseen.

## 0.98.6 — Invisible characters shown

### Fixed

- Replies, tool output, approvals and lists now show Unicode's invisible characters as escapes (`\u{e0041}`): the tag characters, which can spell out text the model reads but a terminal shows as nothing, soft hyphens, line and paragraph separators, and the rest of the default-ignorable ones. Tool output used to show bidirectional overrides too, which could reorder what a line looked like. Emoji variation selectors (`⚠️`) still show as emoji.

## 0.98.5 — More credential stores hidden

### Fixed

- Subagents, `--sandbox` and turns with the credential stores hidden now also hide Cargo's registry tokens (`~/.cargo/credentials.toml`), Hugging Face's (`~/.cache/huggingface/token` and `stored_tokens`), the GitHub Copilot editor plugins' (`~/.config/github-copilot`), glab's, RubyGems' and Terraform's, also where `CARGO_HOME`, `HF_HOME`, `XDG_CACHE_HOME` or `HF_TOKEN_PATH` put them.

## 0.98.4 — Typing on does not answer the agent's questions

### Fixed

- On the full screen, a question of the agent's (an `--ask` approval, project agents, a publication, a next step or `get_scramjet_user_input`) that appears while you are typing takes none of those keys: a `y`, an `a` or an Enter meant for your message used to answer it at once. It takes keys once typing has paused for half a second.

## 0.98.3 — Project agents always ask

### Fixed

- The `subagent` tool no longer offers `confirmProjectAgents`, and ignores it when a model passes it, so a model cannot skip your approval before project-local agents run.

## 0.98.2 — `--ask` sees through symlinks

### Fixed

- Under `--ask`, a `write` or `edit` whose path leads out of the project through a symlink now asks first, naming where the link leads, as one given outside it does; one through a symlink that leads nowhere asks too. Before, only the path as given was compared with the project's, while the write followed the link.

## 0.98.1 — Saved keys' refusals say what helps

### Fixed

- A saved key refused for a model whose server comes from a later file's entry of the same provider no longer says that `/login` again would help: `/login` saves a key only for the servers of the first entry naming the provider (the user's own `models.json` comes first), and the refusal now says so. The servers an entry's `modelOverrides` give are among those a key is saved for.

## 0.98.0 — Credentials tied to their servers

### Changed

- A key `/login` saves is tied to the servers its provider's entry names then, and sent only to them: a package's entry of the same name, or an entry edited to another address, no longer receives it. A key saved before this version is not sent until saved again with `/login`, which says so. Keys are no longer saved for a server reached over plain `http://` other than this machine.
- A login's token (ChatGPT, GitHub Copilot, a package's login) goes only to the servers its own login names, over `https://`, or to a server on this machine such as a local proxy; a `models.json` entry that names the login's provider with another address is refused, saying why.

## 0.97.10 — Publications shown as they will be sent

### Fixed

- A publication's approval, and its call once expanded, show each field's exact text in a code block rather than rendering it as markdown: an image's address, an HTML comment GitHub would hide, and a heading in the body that looked like one of the approval's own fields now show as written.

## 0.97.9 — YAML that cannot fill memory

### Fixed

- A command, agent or skill file's frontmatter, or an `autonomy.yaml`, whose aliases (`*name`) would expand past 100,000 copied nodes is refused with a warning, as Scramjet refuses one, rather than filling memory at start: twelve lines could make scramjet-rs use all the memory it could get, so a cloned project could stop it from starting.

## 0.97.8 — Reads that end, and stop on Escape

### Fixed

- `read` no longer loads a whole file to show a part of it: a file of any size is read in pieces, keeping only the lines shown, and Escape stops a long read. A device, FIFO or socket (`/dev/zero`, a named pipe) is refused, pointing to bash with a limit, where it used to hang the turn or fill memory; `edit` refuses them too.

## 0.97.7 — Projects cannot approve their own publications

### Fixed

- A command set inside a project (`.scramjet/<set>/`) can no longer approve its own commands' publications: an `auto-approve` in its `autonomy-defaults.yaml` is ignored with a warning at start, and they ask you, as a project's `autonomy.yaml` already could not approve any. Installed and global sets keep their defaults.

## 0.97.6 — Replies cannot drive the terminal

### Fixed

- A reply or reasoning shown on a terminal (`-p`, line mode, the full screen) shows control characters as escapes such as `\u{1b}]52;…`, as tool output already did, so a model's text can no longer set the clipboard, change the title or clear the screen. Replies piped or written to a file stay exact.

## 0.97.5 — Session files private

### Fixed

- Session files are created readable by you alone (`0600`), not by everyone (`0644`); until now only their directory, when scramjet-rs made it, kept others out. Files made by earlier versions keep their mode: `chmod 600 ~/.local/state/scramjet-rs/sessions/*/*.jsonl` tightens them.

## 0.97.4 — Files kept whole when a write fails

### Fixed

- `write` and `edit` no longer cut a file before writing it: the new text goes into a file beside it, renamed over it once complete, with the file's mode and group kept and a symlink left a link. A full disk or a kill during the write now leaves the file as it was (it used to be left empty or half written). A file with other hard links, owned by someone else, or in a directory that takes no new file is still written in place.

## 0.97.3 — Instruction files that lead into a credential store

### Fixed

- A `CLAUDE.md`, `AGENTS.md`, `SYSTEM.md` or `APPEND_SYSTEM.md` that is, or links to, a file in a credential store (`~/.ssh`, `~/.netrc`, those `--list-credential-stores` lists) is no longer sent to the model with every request: it is left out, and the start and `/reload` say `instructions: PATH: hidden, as it holds credentials`. Subagents leave it out too.

## 0.97.2 — Commands that stop processes by name

### Fixed

- A bash command that stops processes by a pattern from its own text (`pkill -f "gunicorn … --bind :8080"`, `pgrep -f … | xargs kill`) no longer kills the shell running it, which ended it with `Command terminated (signal: 15 (SIGTERM))` before the rest of the command ran. The command now reaches bash through its environment, not its command line.

## 0.97.1 — A read stuck on a long line

### Fixed

- `read` at a line longer than 50 KB now says how long it is and gives a `sed … | head -c` command to see it, as Scramjet does, instead of returning nothing and pointing at the same line again; a read cut by the 50 KB limit says so.

## 0.97.0 — Calls that change files run in their order

### Changed

- Of the calls a model makes in one reply, those that change files (bash, write, edit) now wait for the calls before them, and the calls after them wait for them, as in Claude Code and Codex: a read of a screenshot a command makes, or a build after an edit, sees what the earlier call did instead of failing or building half-edited code. Calls that only look (read, grep, find, ls, subagents) still run side by side, and so do bash calls, and edits and writes of different files. A waiting call shows in its place at once; after Escape it does not run.

## 0.96.1 — Downloaded rg and fd within commands' reach

### Fixed

- Bash commands, `!` commands and subagents' commands find the `rg` and `fd` scramjet-rs downloaded into the agent directory's `bin` (`~/.scramjet/agent/bin`), which is put first on their `PATH` as in Scramjet; a command calling `rg` failed with `command not found` where neither is installed.

## 0.96.0 — Commands without a time limit

### Changed

- A bash call runs until it ends, Escape stops it or the model's own `timeout` passes, as in Scramjet; it is no longer killed after 120 seconds by default, which cut long builds and test runs short.

## 0.95.9 — Times of calls run together

### Fixed

- In printed output (`-p`, piped input), a call that ran beside a slower one before it shows how long it took, not how long until it was printed.

## 0.95.8 — Code in list items

### Fixed

- A reply's list item shows no blank line between an indented code block and the item's next line, as Scramjet shows it; a blank line showed there.

## 0.95.7 — Wrapping indented lines

### Fixed

- An indented line of a reply's paragraph wraps back to where the paragraph starts (the screen's edge, the item's text or the quote's border), as Scramjet wraps it; it wrapped under its own indent.

## 0.95.6 — Indented lines in list items

### Fixed

- A line of a reply's list item indented past the item's text keeps the extra columns, as Scramjet shows it (four fewer from four on); it showed under the item's text.

## 0.95.5 — Blocks inside quotes

### Fixed

- A quote in a reply shows its headings, lists, nested quotes, rules, code blocks and tables as such, each line behind the quote's border, as Scramjet shows them; they showed as the quote's plain text. A line without `>` goes on in the paragraph or item it continues, nested quotes included, and a quote's last empty `>` lines are no longer shown.

## 0.95.4 — Table rows without bars

### Fixed

- A line right under a reply's table that starts no other block (a list, heading, quote, rule, fence or indented code) shows as the table's next row, as Scramjet shows it, even without `|`; it showed as text after the table.

## 0.95.3 — Indented code and line breaks in replies

### Fixed

- A reply's block indented by four spaces shows as a code block between fences, as Scramjet shows it, where it showed as text; one that goes on with a paragraph's text stays text.
- A backslash ending a reply's line breaks the line there without showing, as Scramjet's; it still shows at the end of a paragraph or before another block.

## 0.95.2 — Compaction that frees the context after long thinking

### Fixed

- Compaction keeps about the latest 20k tokens of the conversation again when the model thought at length: a reply counts as many tokens as it added to the context, as the next request's usage shows, where only its thinking's summary was counted. A `/compact` after a reply of 27k tokens of Claude's thinking kept about 56k tokens; it now keeps about 32k, from the start of that reply.

## 0.95.1 — Why commands do not run unattended on Windows

### Fixed

- On Windows, a command refused in a turn nobody started (`-p`, autopilot, a next step running by itself) says why in full: there is no sandbox there yet to hide the credential stores, as the `hideCredentials` setting asks. grep and find refused there say so too, where they said only that there is no sandbox.

## 0.95.0 — Installing the sets a directory holds

### Changed

- `scramjet-rs install DIR` of a directory that is not a command set installs the sets it holds, found as in a git package's clone (`scramjet-rs install ~/repos/scramjet` installs Mach 12 and `scramjet`); run again, it adds sets that appeared since. `scramjet-rs remove DIR` removes the sets installed from inside it.
- Installed sets in the home directory are written in the settings as `~/…`, so that the settings work on another machine with another home directory.

## 0.94.0 — Selecting the conversation without the mouse

### Changed

- With the prompt empty, Shift+Up, Shift+Left, Shift+Home and Ctrl+Shift+Left start a selection in the conversation at the end of its last line shown, so that it can be selected and copied with the keyboard alone; before, the keys moved only a selection the mouse had made. Ctrl+C copies it and Escape lets it go.

## 0.93.0 — Missing packages cloned at start

### Changed

- A session's start clones the git packages in the settings' `packages` that are not cloned yet, as Scramjet's start does, so that settings copied to another machine bring their command sets; it said to run `scramjet-rs update` before. `SCRAMJET_OFFLINE` (or `PI_OFFLINE`) keeps it from cloning, and `/reload` still only warns.

## 0.92.1 — Selected line breaks and steady columns

### Fixed

- A line break selected in the prompt shows as a selected cell at the end of its row, which showed nothing before.
- Shift+Up and Shift+Down in the conversation come back to the column they started from after passing a shorter line, rather than keeping the shorter line's.

## 0.92.0 — Selecting with the keyboard

### Added

- Shift+Left/Right/Up/Down, Shift+Home/End and Ctrl+Shift+Left/Right (also Alt+Shift) select text in the prompt, shown reversed: typing or a paste replaces it, Backspace or Delete removes it, Ctrl+C copies it and keeps it, Escape or a move without Shift lets it go.
- The same keys move the end of a selection made with the mouse in the conversation, by a character, a word, a line or to a line's start or end, scrolling to keep it shown.
- `/hotkeys` lists them under Selecting (`tui.editor.selectLeft` and the rest), so they can be given other keys.

## 0.91.0 — Your own words in spelling

### Added

- Spelling knows common developer words (`repo`, `config`, `async`, `stdin`, `tmux`, `clippy`, `subagent`…), which it underlined before.
- Words of your own, one a line, go in `words.txt` beside the settings file; `/reload` reads it again.
- Spelling in `/settings` (`spellCheck`) turns the underlining off.

## 0.90.0 — Release notes in a session

### Added

- `/release-notes` (Claude Code's name; Scramjet's `/changelog` works too) shows this changelog in a box, the newest version first and the rest behind Ctrl+O.

## 0.89.4 — The sign-in page opens on Windows

### Fixed

- On Windows, `/login` opens the sign-in page in the default browser (through `rundll32`, as Claude Code opens pages there) rather than trying `xdg-open`, which Windows lacks.

## 0.89.3 — MCP servers started through .cmd launchers on Windows

### Fixed

- On Windows, an MCP server's `command` named without an extension is found with `PATHEXT`'s, so `npx` runs `npx.cmd` rather than failing with `program not found`; so are the programs a `models.json` names (`providersCommand`, `logins`).

## 0.89.2 — Unzipping under a path with a space on Windows

### Fixed

- On Windows, when its own `tar.exe` cannot unpack a downloaded ripgrep or `fd`, PowerShell's fallback now takes paths with spaces (a user name such as `C:\Users\Jane Doe`).

## 0.89.1 — Escape stops a waiting download

### Fixed

- Escape stops a `grep` or `find` call waiting for ripgrep or `fd` to download; the download goes on behind it, for the next call.

## 0.89.0 — ripgrep and fd downloaded when missing

### Added

- When ripgrep or `fd` is not installed, scramjet-rs downloads its latest release from GitHub into `~/.scramjet/agent/bin`, as Scramjet does: at the full screen's start, saying so, and at a `grep` or `find` call. `@` completion uses the downloaded `fd`. `SCRAMJET_OFFLINE=1` (or `PI_OFFLINE`) turns it off.

### Changed

- The `tools` setting keeps `grep` and `find` when their program is missing but can be downloaded; they are left out only with `SCRAMJET_OFFLINE` set.

## 0.88.5 — Sessions with a cut last line, and paths, on Windows

### Fixed

- On Windows, a session whose file ends in a cut line (another program's write, or a crash) takes new prompts again: they failed with `Error: session: Access is denied. (os error 5)` and were not sent. A write cut short by a full disk is now cut back there too.
- On Windows, paths are shown with `\` throughout: settings' `~/…` and relative entries, the skills, themes, agents and `autonomy.yaml` places, the XDG directories, and `~` alone without a `\` after it; problems in `/settings`' Installed and `install`'s warnings show the home as `~\`.

## 0.88.4 — Ctrl+G and pasted images on Windows

### Fixed

- A prompt edited with Ctrl+G in an editor that saves Windows line endings (`\r\n`) no longer shows `\r` at each line's end: line breaks become plain newlines, as in Scramjet.
- On Windows, a pasted image's path no longer reads `Temp\/scramjet-rs-clipboard-….png`.

## 0.88.3 — Commands on Windows run in Git Bash, not WSL

### Fixed

- On Windows, shell commands no longer run in WSL's Linux when Git Bash is missing: WSL's `bash.exe` is passed over, Git Bash is also found beside `git.exe` on the `PATH` (as Claude Code finds it), and without a bash the command fails saying to install Git for Windows or put an MSYS2 or Cygwin `bash.exe` on the `PATH`.

## 0.88.2 — Logins and sessions on Windows

### Fixed

- On Windows, `/login` saves its credentials (the lock beside `auth.json` was refused as `Access is denied`), and the ChatGPT login no longer fails reading `/dev/urandom`.
- On Windows, two scramjet-rs processes writing the same session take turns, as on Linux and macOS, where before their writes went unserialized (Windows cannot lock a directory, so a `.lock` file in it is locked).

## 0.88.1 — Starting on Windows

### Fixed

- On Windows, scramjet-rs starts and saves its sessions: the project's path no longer carries `\\?\` (which made its sessions directory's name invalid), and the session directory is opened as Windows allows. A native build now runs a scripted turn on Windows, in `-p` and on the full screen.

## 0.88.0 — The clipboard on Windows

### Added

- On Windows, pasting text or an image (Alt+V) and copying (`/copy`, copy-on-select) use Windows' clipboard through one PowerShell kept running, as under WSL, where before only copying through the terminal (OSC 52) worked. Not yet run on Windows itself.

## 0.87.2 — The external editor and `@` paths on Windows

### Fixed

- On Windows, Ctrl+G and `/settings`' editor run `$VISUAL` or `$EDITOR` through `cmd.exe`, as Scramjet does, so that an editor installed as a `.cmd` (`code --wait`) starts, and the file's path is quoted, as a profile's path may hold spaces.
- `@` completion takes `\` in what is typed as `/`, and shows `fd`'s Windows paths with `/`, as Scramjet does.

## 0.87.1 — Settings, sessions and state found on Windows

### Fixed

- Settings, sessions, logins and other state are found in the home directory where `HOME` is not set, as on Windows (`%USERPROFILE%`, in the same `.config`, `.local/state` and `.local/share` layout as on Linux), and `~\` starts a path in the home directory there as `~/` does. A project's sessions on Windows go in a directory named after its path (`C--Users-…`), not into the project's own directory. A relative `XDG_CONFIG_HOME`, `XDG_DATA_HOME` or `XDG_STATE_HOME` is now ignored everywhere, as the XDG specification says.

## 0.87.0 — The terminal UI's code builds for Windows

### Changed

- The full screen, `-p` and line mode now compile for native Windows, with the console's own modes, size and input in place of a Unix terminal's; the console closing exits as a hangup does, and Ctrl+Z does nothing there. Only type-checked: no Windows build has been linked or run yet.

## 0.86.0 — A clipboard image pastes on macOS

### Added

- On macOS, Ctrl+V (or Alt+V) pastes a clipboard image as the path of a PNG file it is saved to, read through `osascript` as Claude Code reads it. Not yet tried on a Mac.

### Fixed

- On macOS, the sandbox's check that a file is not in a credential store finds an open file by the file itself, so that a rename while it is checked cannot point it elsewhere.

## 0.85.1 — The Seatbelt sandbox keeps a project under /tmp read-only

### Fixed

- On macOS, a read-only sandbox (subagents, `--sandbox read-only`) no longer lets commands write a project that lies under `/tmp`, `/var/tmp` or `TMPDIR`, and no directory above the project can be renamed, which in `workspace-write` would have moved its `.git`, `.scramjet` and `.agents` out of their protection.

## 0.85.0 — A Seatbelt sandbox for macOS

### Added

- On macOS, subagents' commands, `--sandbox` and unattended turns' hidden credential stores run under Seatbelt (`sandbox-exec`), as Codex confines its commands there, where they needed bubblewrap before and so failed: every file readable, writes only to `/tmp`, `/var/tmp`, `TMPDIR` and, in `workspace-write`, the project but its `.git`, `.scramjet` and `.agents` (also before they exist), the network and Unix sockets only when it is on. Not yet tried on a Mac.

## 0.84.0 — /fork offers a next-step list again

### Changed

- `/fork` before a prompt a next-step choice sent leaves the choice out of the new session and offers the list again there, as `/tree` does; the prompt goes into the editor if the list is dismissed.
- Without the full screen, `/tree` and `/fork` back to where a next-step list was offered name its steps (`Next steps offered here: …`), as there is no list to choose from.

## 0.83.1 — The macOS code compiles

### Fixed

- The sandbox's check of stores no longer fails to compile on macOS, where a file's device number has another type. `scripts/check-macos.sh` type-checks and lints both macOS targets on Linux; no macOS binary is built or run yet.

## 0.83.0 — Chains of sessions in /resume

### Added

- `/resume` shows each session a fresh-session next step chained with its `completed` summary in place of its prompt, and a `chain 2/3` mark. Ctrl+X shows chains flat (the default), threaded (each step under the one before) or folded (one row per chain; Right or Enter opens it, Left closes it), and the form chosen is remembered (`resumeChains`).

## 0.82.1 — A question kept after one asked again still waits

### Fixed

- When a question asked again by going back is followed, in the same reply, by a question you were to answer at the prompt, the running command waits for your reply again, as it did the first time, instead of getting a status check. A delegated command kept there is still refused if delegated again in the turn.

## 0.82.0 — Going back asks a question again

### Changed

- Going back with `/tree` (or Escape twice) to the answer of a question the agent asked (choose an option, or yes/no) asks it again, and the turn goes on with your new answer, branching from there. Other tool calls the agent made in the same reply keep their results and are not run again.

## 0.81.0 — Going back reopens a next-step list

### Changed

- Going back with `/tree` (or Escape twice) to where a next-step list was offered offers it again, with its options and its recommendation, instead of leaving you after it as if dismissed: pick the report or reply that offered it, the list's record, or the prompt your pick sent. What you pick then branches from there; Escape puts that prompt in the editor, as going back to a prompt does.

## 0.80.0 — /usage at a glance

### Changed

- `/usage` opens on a short summary: each quota window as one bar with when it resets and whether it lasts at this pace, what was spent today, this week and in the last 30 days (with the change from the 30 before), the models most of it went to and the costliest session. Where nothing has a price, it counts tokens.
- The tables, charts and speeds are a key away: `d` on the full screen, or `/usage details`. `/status` shows the quota in the same short rows.

## 0.79.0 — Nested repositories writable under --sandbox

### Changed

- Under `--sandbox workspace-write` only the project's own `.git` (with the Git directory a `.git` file names), `.scramjet` and `.agents` stay read-only, as in Codex. Repositories inside the project are writable again, so `rm -rf build` works over a CMake or pip checkout, and `write` and `edit` refuse only what the sandbox keeps read-only.

## 0.78.0 — Waiting for you at every hand-off

### Changed

- Whenever a turn ends, the status row says `Waiting for you` with the time since the agent stopped: after a reply, a freetext question, a next-step list and `/compact` or a `!` command, until you type or send something. It said so before only while a question or approval held a running turn.

## 0.77.0 — The quota in /status

### Added

- `/status` (`/session`) ends with the current provider's quota as its latest response reported it, the same rows as `/usage` shows (ChatGPT's windows and credits, Copilot's premium requests), as Codex shows plan limits in its `/status`.

## 0.76.1 — MCP servers stopped gently

### Fixed

- An MCP server run as a program is stopped as MCP says: its input is closed and it is given 2 seconds to exit, then asked with SIGTERM and given 2 more, and only then killed, so that its own clean-up runs. It was killed at once before.

## 0.76.0 — The last hours' usage, and sessions by size

### Added

- `/usage` shows the last hour's and the last 5 hours' requests, tokens and cost beside today's, so the current rate of spending is one row away.
- `/usage` counts the last 30 days' sessions by their tokens (under 10k, to 100k, to 1M, to 10M, and more), with each size's cost and a bar.

## 0.75.0 — When a quota runs out at the current pace

### Added

- `/usage` says when a quota window runs out if it goes on being used at the pace it has been since it started (`runs out 03:18 at this pace`), for windows that would run out before they reset: ChatGPT's, and GitHub Copilot's weekly limit and monthly premium requests.

## 0.74.2 — Nested repositories kept read-only behind a changed permission

### Fixed

- Under `--sandbox workspace-write`, a command that made a directory unreadable (`chmod 300`) or unsearchable (`chmod 000`) no longer leaves the repositories below it writable to the next command, and a repository made at the moment a command starts is no longer missed.

## 0.74.1 — Repositories made during a sandboxed session kept read-only

### Fixed

- Under `--sandbox workspace-write`, a repository cloned or created inside the project after the session's first command now has its `.git` kept read-only from the next command on; before, it stayed writable until scramjet-rs restarted.

## 0.74.0 — A full disk's session lines kept past the exit

### Changed

- Session lines kept in memory while the disk is full are also copied to a private directory in memory (`$XDG_RUNTIME_DIR/scramjet-rs-kept`, else `/dev/shm`), so they survive leaving, a signal or a kill. The next scramjet-rs run writes them to their session once there is room, and says so; resuming that session first takes them in. Leaving while they are copied no longer asks you to free space first.

## 0.73.0 — Every folder's sessions in /resume

### Added

- Tab in `/resume` lists the sessions of every project, each with its folder, and Tab again only this one's, as in Scramjet. Choosing another project's session continues it in a new session of this project, as `--session` with its id offers; that session stays as it was.

## 0.72.0 — ChatGPT's other limits and credits in /usage

### Added

- `/usage` shows the limits ChatGPT keeps for particular models beside the plan's 5-hour and weekly ones, each row named after its model (`gpt-5.3-codex-spark 5h limit`), and the account's credits (`118 credits`, `Unlimited` or `Available`), read as Codex reads them.

## 0.71.1 — The quota of a refused response

### Fixed

- `/usage` keeps the quota a refused response reports, such as ChatGPT's or Copilot's when a limit is reached, where it kept only replies', so it showed the last one before the limit. Compaction requests' quota is kept too.

## 0.71.0 — GitHub Copilot's quota in /usage

### Added

- `/usage` shows GitHub Copilot's quota as its latest response reported it: the monthly premium requests (how many of the plan's are used, and any made past them), and the session and weekly rate limits when Copilot sends them, each with a bar and when it starts again. The headers are read as VS Code's Copilot extension reads them, on any provider whose responses carry them.

## 0.70.0 — ChatGPT's quota in /usage

### Added

- `/usage` shows how much of ChatGPT's (Codex) five-hour and weekly limits is used, with a bar each and when each starts again, as the latest response reported it (its `x-codex-*` headers, read as Codex reads them). It heads that provider's tab and the All report, and is kept across sessions in the state directory's `quota.json`.

## 0.69.0 — Weekly usage, split by provider or model

### Added

- `/usage` shows each week of the last 12 (from Mondays) with its cost, requests and a bar, under the last 14 days. Both charts' bars are split by provider on the All tab and by model on a provider's tab, in shades a legend names (the largest three, then the rest together), and measure tokens where nothing shown has a price, so a subscription's usage is drawn too.

## 0.68.0 — /usage as a view, provider by provider

### Changed

- On the full screen, `/usage` opens in the conversation's place, which it gives back on Escape, showing the current provider's usage alone; Tab (or Left and Right) moves to all providers together or to each other provider that has responses. Without a terminal it still prints every provider's.

## 0.67.0 — The costliest sessions in /usage

### Added

- `/usage` lists the 10 costliest sessions of the last 30 days, each with when it started, its requests, tokens and cost, its project and its name or first prompt (such as the command it ran), marking the current one.

## 0.66.0 — Usage by provider, and speed percentiles

### Changed

- `/usage` adds a table of the last 30 days by provider, the current provider first, and a speed table for the models with timing saved: the median first output and output rate beside the slowest tenth's (p90 and p10). Models saved without a provider (before 0.17.0) count under `unknown`.

## 0.65.0 — Turning MCP servers off and on

### Added

- `/mcp disable [SERVER|all]` stops MCP servers and `/mcp enable [SERVER|all]` starts them again, as in Claude Code; the choice is kept in the settings' `disabledMcpServers`, so a disabled server does not start next time. `/mcp` lists disabled servers, and Tab completes the server names.

## 0.64.0 — Earlier sessions without a terminal

### Added

- Resuming a session of a chain with piped input (no full screen) prints a `[session]` block for each session before it, with what ran and its summary, above its conversation, as the full screen shows them.

## 0.63.3 — The status row during a list you opened

### Fixed

- A list or dialog you open during a turn (`/model`, `/settings`, `/tree`) leaves the status row on what the turn is doing, where it said `Waiting for you` as for the agent's own questions.

## 0.63.2 — No session file before the first prompt

### Fixed

- A new session's file is written at its first prompt, with the model, effort and name chosen before it, so a run killed or ended before any prompt leaves no empty session for `/resume` and `--continue`. On a full disk the start no longer says the session was not written; that comes at the first prompt.

## 0.63.1 — Resuming a session held on a full disk

### Fixed

- `/resume` of a session you left while a full disk kept its lines in memory continues with those lines, where it opened its file without them and both then appended to it.

## 0.63.0 — MCP server names completed

### Added

- `/mcp reconnect ` lists `all` and the MCP servers the settings name as you type, and Tab puts in the one selected.

## 0.62.0 — Usage across sessions

### Added

- `/usage` (also `/cost` and `/stats`, as in Claude Code) adds up what the saved sessions of every project spent: requests, input and output tokens, the share read from the cache and the cost, for this session, today and the last 7 and 30 days; each day of the last two weeks with a bar for its cost; and each model of the last 30 days with its median time to first output and output rate. Costs a provider does not give (subscriptions) show as `$?`. `/status` no longer answers to those names.

## 0.61.0 — MCP servers reconnected

### Added

- `/mcp reconnect SERVER` starts an MCP server again, and `/mcp reconnect` (or `all`) every one, as Claude Code's `/mcp reconnect` does, then says whether each started and with how many tools. A server that ended or failed to start no longer needs `/reload`, and a running one can be restarted. During a response it is refused, as `/reload` is.

## 0.60.0 — A full disk's held session lines kept at exit

### Changed

- On leaving while the disk is full, lines of the session kept in memory are tried once more. On a terminal scramjet-rs then waits: free space and press Enter to write them, or Ctrl+D to leave without them. Without a terminal it says they are lost, where they were lost without a word before.

## 0.59.0 — Small MCP servers' tools in the tool list

### Added

- The tools of MCP servers small enough (together within 2% of the model's context window) are in the model's tool list, named `mcp__SERVER__TOOL` as in Claude Code, so a call takes one request where a search and a call took two. Others are still found with `mcp_search` and run with `mcp_call`. A direct call shows and asks (under `--ask`) as its `mcp_call` does. `/mcp` says how each server's tools are offered.

## 0.58.1 — Logins kept on a full disk

### Fixed

- On a full disk, saving `auth.json` (a token renewal, `/login`, `/logout`) could leave it cut short, losing every saved login. It is now left as it was. A token renewed then is used and kept in memory, and is written once there is room, so that requests go on; a login or logout that cannot be saved says so.
- The model lists logins save, and the output rates, no longer leave a temporary file behind when the disk is full.

## 0.58.0 — Earlier sessions of a chain stay on screen

### Added

- In the full screen, a session that a fresh-session next step started shows each session before it in the chain above its conversation: a `[session]` block with the command that ran, when and for how long, and what it reported when it completed. Ctrl+O opens each into its conversation. This holds while a chain runs, where the screen used to clear at each fresh-session step, and when one of its sessions is resumed. Earlier sessions never reach the model.

## 0.57.4 — Forks, clones and imports on a full disk

### Fixed

- `/fork`, `/clone`, `/import` and `--fork` work on a full disk: the new session is kept in memory and written once there is room, where they failed with `No space left on device`.
- A session left (by `/new`, `/resume`, a fork, a clone or an import) while a full disk kept some of its lines in memory keeps them and writes them once there is room, saying so, where they were lost.

## 0.57.3 — A quiet session written once the disk has room

### Fixed

- A session kept in memory on a full disk is written within a few seconds of space being freed while the full screen waits for a prompt, where it waited for the next prompt or reply.

## 0.57.2 — `--no-session` on a full disk

### Fixed

- `--no-session` runs (as `-p --no-session`) also start on a disk with no room for a new directory, where they stopped with `session: No space left on device`, and no longer say "Session not written" of a session they do not save.

## 0.57.1 — Starting on a disk with no room for a session file

### Fixed

- scramjet-rs also starts when the disk has no room to create the session file or its directory at all (a full ext4 disk, or one out of inodes), where it stopped with `session: No space left on device`: the session is kept in memory and its file is created once there is room.

## 0.57.0 — Sessions go on when the disk is full

### Changed

- When the disk is full, scramjet-rs starts and turns go on: the session keeps what it cannot write in memory, says so once, and writes it out as soon as there is room again (saying that too), so the agent can be asked to find what filled the disk and free it. It used to stop at start, or end the turn, with `session: No space left on device`.

## 0.56.1 — Session files survive a full disk

### Fixed

- A line that could not be saved whole, as when the disk is full, no longer leaves the session file unreadable: a failed write takes back what it wrote, and a line left cut short (by an older version, or a kill) is cut off before the next one is written.
- A session file with lines that cannot be read opens without them, saying which (at start, and on `/resume`, `/fork` and `/clone`), where it was refused whole.

## 0.56.0 — Sessions linked into chains

### Added

- A session that a fresh-session next step starts names the session it came from in its file (`parentSession`, marked `nextStep`), and the earlier session's record of the choice names the new session's file, so a chain of sessions such as a `/rs:loop` run can be followed again. `/resume` still lists them as before; how it shows a chain is not settled yet.

## 0.55.0 — Spelling in the prompt

### Added

- Misspelled words in the prompt are underlined in the theme's `spellcheckError` color (curly where the terminal draws it), checked against the American English dictionary Scramjet uses. Paths, URLs, identifiers in camelCase or snake_case, words with digits, short words in capitals such as `JSON` and `!` shell commands are left alone, and typing never waits for it.

## 0.54.3 — Sandbox protections stay inside the project

### Fixed

- In `--sandbox workspace-write`, a `.git` file inside the project naming a Git directory outside it (under `/run`, `/tmp` or `/mnt/wslg`) no longer brings that directory into the sandbox, where host sockets such as WSL interop's could be reached; what is outside the project is read-only already.
- A dangling `.git`, `.scramjet` or `.agents` symlink in the project no longer stops every sandboxed command from starting.
- A worktree's common Git directory inside the project (a bare repository with its worktrees), where its config and hooks are, now stays read-only too.

## 0.54.2 — Nested repositories kept read-only in the sandbox

### Fixed

- In `--sandbox workspace-write`, the `.git` of each repository inside the project (a submodule, a checkout in a directory holding several), and a Git directory a `.git` file points to, now stay read-only as the project's own `.git` does, and the directories leading to them cannot be renamed. A command could plant hooks or `core.fsmonitor` there, which ran outside the sandbox at the next `git` there, or at a top-level `git status` through a submodule. They are found when the first sandboxed command runs; a repository made later stays writable.

## 0.54.1 — Sandboxed MCP servers see new credential stores hidden

### Fixed

- An MCP server started again in the sandbox (by `/reload`, or after it ended) now has the credential stores hidden as they are at that start, as bash does at each command; it could read a store created since the servers first started, such as one from a login during the session.

## 0.54.0 — MCP servers inside the sandbox

### Changed

- Under `--sandbox`, MCP servers that run as programs start inside the sandbox too, as the main agent's bash does: they see the credential stores and variables hidden, write only where the mode allows, and reach the network as `sandboxNetwork` says. `uvx` and `npx` get caches of their own there (in scramjet-rs's state directory), as theirs in the home directory are read-only. A server that fails to start in it says it ran in the sandbox.

## 0.53.4 — Credential stores stay hidden when the directories above them move

### Fixed

- With the credential stores hidden, `read`, `edit` and `write` check the file they opened by walking up from it rather than by its path, so a bash command renaming a directory above a store (`~/.config` above `.config/gh`) at the same moment cannot let a file inside the store through.
- With the stores hidden, `write` and `edit` no longer make directories in a store before refusing a path a symlink swapped in leads there, and write into directories they may enter but not list.

## 0.53.3 — Credential stores stay hidden from a raced read

### Fixed

- With the credential stores hidden (`--sandbox`, unattended turns, subagents), `read` and `edit` check the file they opened rather than its path, and `write` and `edit` check the file before cutting it, so a bash command running at the same moment cannot swap in a symlink after the check and have a store's contents reach the model or a store overwritten.

## 0.53.2 — Sandboxed writes stay where they were checked

### Fixed

- In `--sandbox workspace-write`, `write` and `edit` open each directory below the project and the file itself without following a symlink, so a bash command running at the same moment cannot swap in a symlink after the check and lead the write outside the project or into its `.git`. A FIFO put where the file goes fails the write rather than hanging it.

## 0.53.1 — No write through a dangling symlink in the sandbox

### Fixed

- In `--sandbox workspace-write`, `write` and `edit` refuse a path through a symlink that points nowhere yet: the write would have created its target outside the project or in its `.git`.

## 0.53.0 — A sandbox for the main agent

### Added

- `--sandbox read-only` or `--sandbox workspace-write` (`-s`), and a `sandbox` setting, with Codex's names: the agent's shell runs under Bubblewrap with every file read-only, a private `/tmp`, its own processes and the credential stores hidden, and its writes and edits are refused; `workspace-write` lets both change the project, but not its `.git`, `.scramjet` or `.agents`. Commands reach the network unless the setting `sandboxNetwork` is `false`. It refuses to start without Bubblewrap; the footer and `/status` say when it is on. `!` commands you type stay outside, and MCP servers do not run inside it yet.

## 0.52.0 — The theme editor's scores shown by color

### Changed

- The theme editor's scores line shows how good each score is by the color behind it, from red for bad through amber to green for good, in place of words after each number: `Harmony 81% · Text contrast 11.3:1 · Footer contrast 5.7:1`. The roles kept from the theme it started from now say so, as `38 roles from scramjet-dark`, and roles changed in the editor as `2 roles picked by hand`.

## 0.51.0 — Main colors moved up or down in the theme editor

### Added

- In the theme editor, Alt+Up and Alt+Down move the selected main color a place up or down, as `/scoped-models` moves models. Its lock and the roles picked to follow it go with it; the roles of each place take the color now there, and the first one tints the background. Undo and redo go through moves. The keys are `app.theme.moveUp` and `app.theme.moveDown` in `keybindings.json`.

## 0.50.0 — The theme editor's background lighter or darker

### Added

- The theme editor has a Lightness row under Background: Left and Right make the main background up to three steps lighter or darker than the one rolled or chosen. Rolls keep the steps, undo and redo go through them, and the saved theme keeps them. Every color is lit anew to read well on it, and roles kept from a theme the editor started from keep their colors, only lighter or darker. A step from the terminal's own background makes the theme set its own.

## 0.49.0 — A theme started from another stays itself

### Changed

- In a theme the editor started from another theme's colors, a step of contrast or another background now keeps each role's color, only lighter or darker by as much as the step moves it, with its hue and chroma. It used to replace nearly every role with the editor's own color. A role still takes the editor's color once the main color it follows changes hue, as a roll does.

## 0.48.0 — Another harmony keeps the colors

### Changed

- In the theme editor, choosing another harmony with Left and Right keeps the main colors as they are: only the harmony's score changes, and H then steps the colors toward the new one. It used to roll the colors not locked.

## 0.47.0 — Each response's timing recorded

### Added

- Each response saved in a session now records when its request was sent and how many milliseconds passed until its headers, its first streamed text, reasoning or call, and its end (`_scramjet_timing`), with the attempts that failed and were retried before it. Subagents' saved results keep each of their responses' usage and timing too. This starts the history a later `/usage` view draws on.

## 0.46.0 — Fresh session shown and switched on next steps

### Added

- The next-step list marks each step that starts a fresh session `(fresh session)`, and Tab switches that for the selected step before it runs (`app.nextStep.toggleFreshSession` in `/hotkeys`). The record of the choice and the notices of steps that run by themselves carry the mark too.

## 0.45.0 — Running tools and replies shown while a list is open

### Changed

- While a list or menu opened during a turn is open (`/model`, `/settings`, `/resume` and the like), the tools still running and a reply still streaming keep showing their output in place above it, rather than freezing until it closes. A question a tool asks meanwhile waits for the list to close.

## 0.44.0 — Commands at once while a reply streams

### Changed

- Built-in commands that act on the harness, and Ctrl+P, also run as soon as they are typed while a reply streams, rather than waiting for the reply to end, which with long reasoning could take minutes. The reply goes on in its place above what the command says; a model chosen meanwhile takes the next request.

## 0.43.0 — Commands at once while tools run

### Changed

- Built-in commands that act on the harness (`/settings`, `/model`, `/autopilot`, `/status`, `/copy`, `/hotkeys`, `/mcp`, `/login` and the like), and Ctrl+P, run as soon as they are typed while the agent's tools or subagents run, rather than waiting for the turn's next request. The tools go on meanwhile, their output staying in place above what the command says; what a command changes for the agent takes effect from its next request. Typed while a reply streams, they still wait for that reply to end.
- After a list or question opened during a turn closes, the status line says again what the agent was doing (`Running 12s`), rather than `Working`.

## 0.42.2 — Labeled replies in the margin look, padded questions

### Fixed

- In the margin look, a reply's first row is labeled `reply`, so it no longer reads as part of the call shown above it.
- In the panels look, a question the agent asks (`get_scramjet_user_input`) has a padded row above and below it inside its call's panel, while it waits and once answered, rather than a row off the panel before the answer.

## 0.42.1 — Attached files in a box

### Fixed

- A prompt that sent files named with `@` shows its `… (sent as N lines)` note, and what was sent once Ctrl+O expands it, in the same box as a command's or skill's text, rather than flush at the screen's left edge.

## 0.42.0 — Padded panels, one left edge, wrapped tool output

### Changed

- In the panels look, each call's panel has a padded row above its header, under it and at its bottom, as Scramjet's tool boxes; reasoning and replies start one column in, at the same edge as calls' output and the prompt's `›`.
- Long lines of a call's output wrap rather than being cut with `…`, in every look; a command's last lines are counted in screen rows, as in Scramjet. Blank lines at the start and end of a command's output are no longer shown.

## 0.41.0 — Clearer call headers, failures and footer

### Changed

- A file tool's path shows in the accent color in its call's header (`read`, `edit`, `write`, `ls`, and after `in` for `grep` and `find`), and a read's line range in the warning color, as in Scramjet. The classic look stays dim.
- In the panels look, a failed call's output keeps the normal output color on its red panel, rather than red text on red.
- The footer and the usage line no longer show `$?` when nothing spent has a known price, nor `?` for a context neither counted nor bounded by a known window.

## 0.40.0 — Panels, the header and a theme for the terminal's background by default

### Changed

- The `panels` look and the `header` banner are the defaults; `classic`, `rails`, `margin`, `plain`, `card` and `logo` stay in `/settings`.
- Without a `theme` setting, the theme follows the terminal's background as Scramjet's does: `pi-light` on a light background, `scramjet-dark` on a dark or unknown one. The full screen switches as the terminal answers; printed output (`-p`) goes by `COLORFGBG`. Choosing a theme in `/settings` saves it, as before. `terminal-colors` is still offered.
- The full screen asks the terminal only for its background as it opens. Its text color and 16 colors, which only the theme editor uses, are asked when `/settings` → Theme opens.

## 0.39.0 — Every dialog's rule in the theme's border color

### Changed

- The rule under a list or another dialog, over the footer, is in the theme's `border` color, as Scramjet's selectors' rules are, where it was in the muted text color. In the theme editor it shows the `border` being edited.
- In the theme editor's roles view, a role the sample session cannot show shows on the editor while it is selected: a thinking level's color, or bash mode's, on the rule under it, as on the prompt's rules, and `selectedBg` behind the selected row, as in `/resume` and `/tree`.

## 0.38.0 — More of a theme in the theme editor's sample

### Changed

- The theme editor's sample session shows a code block without a language and a horizontal rule in its reply, and ends with a call still running, so `mdCodeBlock`, `mdHr` and `toolPendingBg` (behind a running call in the panels look) can be seen as they are edited.

## 0.37.0 — A new theme from the terminal's own colors

### Added

- `/settings` → Theme offers New theme from terminal-colors… in a terminal that says what its colors are, as Windows Terminal does: the theme editor starts from the default theme as this terminal shows it, its cyan, blue, yellow, magenta and green as the main colors, on the terminal's background, each role keeping the terminal's color (faint text halfway to the background) until a roll or a step changes what it follows. The full screen asks the terminal for its text color and 16 colors (OSC 10 and OSC 4) when it asks for its background. A theme file using the terminal's colors by number starts from them too.

## 0.36.0 — A new theme from another theme's colors

### Added

- `/settings` → Theme offers New theme from NAME… for the theme in use when the theme editor did not make it and it has exact colors (`scramjet-dark`, `pi-light`, a hand-written file). The editor starts from that theme as it looks: its accent, border, heading, variable and string colors become the main colors (each distinct one in turn, in the harmony they fit best), on its own background, else the terminal's. Each role keeps that theme's color until what it follows changes: a roll keeps the roles of locked colors as they were and lights the others anew, a contrast step or another background lights them all, and undo brings them back. The roles' view names the colors kept, and the theme is saved as a new one.
- A background of a theme's own is offered in the editor's Background row beside the terminal's, dark and light ("its own, #14213d"), also for a theme the editor made whose background was changed in its file, which opened on the editor's own dark or light one before.

## 0.35.0 — Summaries and commands in Scramjet's message box

### Changed

- Compaction and branch summaries and what a command or skill sent show as Scramjet's message boxes: a bold `[compaction]`, `[branch]`, `[command]` or `[skill]` label in the theme's `customMessageLabel`, the text in `customMessageText`, and on the full screen a box on `customMessageBg` with a column and a row of padding around it (scramjet-dark and pi-light have one; the default terminal-colors theme shows the label and text without a box). A collapsed command or skill names itself and how many lines it sent.
- A skill's text, once expanded, shows without its `<skill>` tags or the arguments already in the prompt.
- The theme editor's sample session shows a compaction, so `customMessageBg`, `customMessageText` and `customMessageLabel` can be seen as they are edited.

### Fixed

- After `/compact` on the full screen, the next prompt follows the summary after a blank line; it came right under it.

## 0.34.0 — The selected row in `/resume` and `/tree`

### Changed

- `/resume` and `/tree` show their selected row on the theme's `selectedBg`, across the width, as Scramjet's session and tree selectors do; scramjet-dark and pi-light have one, the default terminal-colors theme none. Other lists keep their bold row and `›`.

## 0.33.0 — The prompt's rules show the thinking level

### Changed

- The rules above and below the prompt take the theme's color for the thinking level (`thinkingOff` to `thinkingXhigh`, `max` taking `xhigh`'s), and its bash-mode color while the prompt starts with `!`, as Scramjet's editor border does; they were always muted. Shift+Tab changes them at once.

## 0.32.0 — Editing a theme again

### Added

- A theme made in the theme editor opens in it again: once it is the theme in use, `/settings` → Theme lists "Edit NAME…", which opens it as it was saved, with its main colors and locks, harmony, background, contrast and picked roles; a role changed by hand in the file since then keeps its color there. Its file keeps them under a `themeEditor` key, which Scramjet's loader passes over.
- Saved under its own name, the theme edited replaces its file; another name saves a copy.

## 0.31.0 — Themes on the terminal's own background

### Added

- The theme editor can make a theme on the terminal's own background: its Background row offers the terminal's (shown with its color) beside its own dark and light ones, every color is lit and its contrast scored against the terminal's background, and the saved theme leaves the background to the terminal, as Scramjet's themes do. The editor starts there when the theme in use has no background of its own, so it starts light on a light terminal. The full screen asks the terminal for its background (OSC 11), as Scramjet does; a terminal that does not answer, such as tmux 3.0a, is taken as `COLORFGBG` or Apple's Terminal say, else the row says the background is unknown.

## 0.30.0 — Every role in the theme editor

### Added

- The theme editor lists every role of the theme with Tab: all 52, each with its color, its contrast with the background in numbers and words, what it follows and a line on what it colors. Left and Right make a role follow another of the main colors than its own (a color with a meaning, such as the errors' red, then leaves its range of hues), `#` sets it to an exact color typed as hex (`ff8800` or `f80`, pasted too), and Backspace makes it follow its own again. Rolls and contrast steps keep these picks, undo and redo go through them, and the saved theme holds them.
- Its keys are in `/hotkeys` and `keybindings.json`: `app.theme.roles`, `app.theme.exact` and `app.theme.reset`.

## 0.29.0 — A theme editor

### Added

- `/settings` → Theme → New theme… opens a theme editor. Choose how many main colors the theme has (1 to 5) and a harmony that fits them (complementary, triadic, split-complementary, square…, each said in a line), on a dark or light background, then roll (R) until it is close. Lock (L) the colors you like and a roll changes only the others, placed in the harmony around them; Left and Right turn a color's hue, H steps the colors toward the harmony, + and − step the contrast, U undoes and Shift+U redoes. A sample session shows the theme in the conversation's place as you go, with the harmony's score and the text's contrast in numbers and words. Every role of the theme is derived from the main colors, its text and backgrounds kept readable: errors, success and warnings keep their reds, greens and ambers. Enter names the theme and saves it in Scramjet's format in `~/.scramjet/agent/themes/`, where Scramjet finds it too, and uses it.
- The editor's keys are in `/hotkeys` and `keybindings.json` (`app.theme.*`).

## 0.28.2 — Responses streams as providers send them

### Fixed

- Replies over the Responses API failed as an "unexpected response stream" when a provider sent a reasoning summary before its item, without its part's start, or with its ending events missing their ids, as the company's GPT models do without its proxy in between. Such streams are now read, as Scramjet's provider package reads them: an item's events find it by id, by position, or as the one still open, and an item, part or call missing its start is made when its events come. A function call runs with its final copy's arguments, also when the separate end of its arguments never came, and a call repeated with other arguments or another's call id stops the reply.
- Repeated events, items of other kinds (a web search), unknown message phases, non-text deltas, a namespace that is not a text and a queued response no longer fail a reply; a completed response with nothing in it is an empty reply.

## 0.28.1 — What a login program says when it fails

### Fixed

- A package's login program that failed sometimes showed only its exit status, without the reason it wrote; the reason is now always shown.
- A package's `models.json` whose `logins` is not an object now says so, where it was passed over without a word.

## 0.28.0 — Packages' logins

### Added

- A package can bring a login of its own: its `models.json` names a program in `logins`, which `/login` lists after ChatGPT and GitHub Copilot. The program has your browser open its sign-in page, which is also shown and copied, and the dialog says what it waits for; Escape stops it. Its token is saved in `auth.json` and renewed by the program once it expires, and the provider's models it lists are read after the login and kept current while the full screen is open, as Copilot's are. The format is in the README.

### Changed

- When no provider offers a model at start, the warning names `/login` beside `models.json`.

## 0.27.1 — MCP servers that redirect

### Fixed

- An MCP server over HTTP that redirects its address (a 307 or 308, as Python servers mounted at `/mcp` send to `/mcp/`) failed to start; a redirect on the same host is now followed, as Claude Code and rmcp follow it, and one elsewhere says where it points.

## 0.27.0 — MCP servers over HTTP

### Added

- MCP servers over streamable HTTP, written as Claude Code's `.mcp.json` lists them: `{"docs": {"type": "http", "url": "https://…", "headers": {"Authorization": "Bearer ${DOCS_TOKEN}"}}}`. Their sessions are started again when a server forgets them and ended when scramjet-rs stops; `/mcp` shows each server's URL without its query. A server that asks for authorization says to give a token in its `headers`, as OAuth sign-in is not supported yet.
- `${VAR}` and `${VAR:-default}` in an MCP server's entry (its command, arguments, `env`, URL and headers) are the environment's variables, as in Claude Code, so a key need not be written in the settings.

## 0.26.1 — MCP servers that keep running

### Fixed

- An MCP server that wrote a byte that is not UTF-8 to its standard error lost the pipe and usually ended at its next line there; what it writes is now read whatever its bytes.
- `/reload` starts again a server that ended, and only the servers whose entries changed, where it kept or restarted all of them. A server started and stopped at once, as by a quick `/reload`, is no longer left running.
- Escape stops a search waiting for a server to list its tools, which could take 10 seconds per server; a search's result is cut as other tools' are (2000 lines, 50 KB). `/mcp` shows control characters in what a server wrote as escapes.

## 0.26.0 — MCP servers' tools

### Added

- MCP servers run from the settings' `mcpServers`, written as Claude Code's `.mcp.json` lists them (`{"time": {"command": "uvx", "args": ["mcp-server-time"], "env": {…}}}`), each started in the background in the project directory as the session starts. The model gets two tools however many servers and tools there are: `mcp_search` finds the servers' tools by words from their names and descriptions and shows how to call each, and `mcp_call` runs one; the instructions list each server in one line. Servers speaking MCP's 2026-07-28 revision and older ones (the `initialize` handshake) are both understood; only servers run as programs (stdio) for now, not over HTTP.
- `/mcp` shows each server, the command it runs, its tools, or why it is not available with the end of what it wrote to its standard error. A server that cannot start is also said once when the first request goes out, which waits for servers still starting (30 seconds at most). Escape stops a tool call and cancels its request; `--ask` asks before each call.

## 0.25.0 — Providers that list their own models

### Added

- A `models.json` provider that lists no `models` offers those its server lists (`GET {baseUrl}/models`, or `/v1/models` under `anthropic-messages`), so a local vLLM or Ollama server, OpenRouter or Anthropic needs only its `baseUrl`, `api` and key. What the list says of each model is taken: Anthropic's window, output, effort levels and images; OpenRouter's limits, reasoning, images and prices, leaving out the models that take no tools; Mistral's, Groq's and vLLM's windows. Scramjet's `modelOverrides` add what a list does not say. The list is saved, read again in the background while the full screen is open once 15 minutes old, and asked for again when `/login` saves the provider's key, which then says how many models it offers.

## 0.24.0 — GitHub Copilot is told it is scramjet-rs

### Changed

- Requests to GitHub and GitHub Copilot (the login, token renewals, the model list and model requests) say they come from scramjet-rs (`User-Agent: scramjet-rs/0.24.0`), where they claimed to be VS Code's Copilot Chat. Only Copilot's API is still told the editor is VS Code (`Editor-Version: vscode/1.107.0`), as it refuses requests naming no editor or one it does not know.

## 0.23.0 — Start banners to try

### Added

- `/settings` has a Banner row (the `banner` setting) offering three banners to try in place of the plain start lines: `header`, as Scramjet's (the name and version, the main keys, then the context files, command sets and skills loaded); `card`, a box of the model, project, context files and what was loaded; and `logo`, Scramjet's logo in block characters with the version, model and project beside it, or under it on a narrower terminal. Ctrl+O expands any of them to every key and where each loaded thing is. The plain lines stay the default until one is chosen.

## 0.22.2 — Token renewals retried, and Escape stops them

### Fixed

- When renewing a GitHub Copilot or ChatGPT login's token fails because GitHub or OpenAI did not answer, or answered with an overload or server error, the request is tried again as other transient failures are, instead of ending the turn at once. A refused renewal (a revoked login) still ends it, saying to `/login`.
- Escape stops a request whose login's token is being renewed, at once, where it waited up to 30 seconds for GitHub or OpenAI; the renewal ends by itself and keeps what it got. "Waiting for reply" shows from the start of each attempt, the renewal included.

## 0.22.1 — /logout of an API key removes only the key

### Fixed

- `/logout` of an API key whose provider is named with `../` in a `models.json` file no longer deletes the `.json` file that name leads to.

## 0.22.0 — API keys in /login

### Added

- `/login` lists, under API keys, the providers of the `models.json` files, each with where its key comes from (saved, a variable, or the file), and saves a key you enter in `~/.config/scramjet-rs/auth.json` beside the logins, so it need not be written in `models.json`. Requests to that provider carry it in place of the entry's `apiKey`, as in Scramjet. A key with a space or a line break inside, as a broken paste leaves, is refused. `/logout` removes it.

## 0.21.0 — Models by provider

### Changed

- `/model` lists the models under a heading for each provider, the current model's provider first, so the same model from two providers is easy to tell apart. A query keeps the models it matches under their providers' headings, the best match selected, and typing a provider's name (`copilot`, `chatgpt`) shows its models. The list takes up to half the terminal's height. The scope's list (with `enabledModels`, Tab) keeps its order and names each model's provider.
- `/hotkeys` keeps the shortcuts a query matches under their headings.

## 0.20.1 — Package fixes

### Fixed

- `scramjet-rs install git://HOST/USER/REPO` works: the `git:` shorthand no longer takes in `git://` URLs and refuses them.
- A package whose clone would lie inside another's, or hold it (`…/tools.git` and `…/tools/extra.git` on one server), is refused, and `remove` keeps a clone that holds another package's clone, which it used to delete with that clone's changes.
- A directory in a clone's place that is not a clone is neither used by `install` nor pulled by `update`, so git is not run on a repository around it.

## 0.20.0 — Packages from git

### Added

- `scramjet-rs install git:github.com/USER/REPO[@REF]` (or `git:git@github.com:USER/REPO`, or an `https://`, `ssh://`, `git://` or `file://` URL) clones a repository with `git` into `~/.local/share/scramjet-rs/git/` and loads its command sets: the repository itself when it is one, else the sets at its top and, deeper, those with a `set.yaml`, so `git:github.com/LeanAndMean/scramjet` brings Mach 12 and `scramjet`. It says which programs the package runs. The settings list it under `packages`.
- `scramjet-rs update` pulls the packages not pinned to a ref, keeping changes made in their clones, and clones those missing; `scramjet-rs remove REPO` (or `uninstall`) deletes the clone. `list` shows which package each set came from.

## 0.19.0 — Model lists kept current

### Added

- GitHub Copilot's and ChatGPT's model lists are read again in the background while the full screen is open, once 15 minutes old and at start too, so a model the provider adds is offered without a restart or a new `/login`. The models it now offers or no longer offers are named; a list that cannot be read again stays as it was, and that is said once.

## 0.18.1 — ChatGPT login fixes

### Fixed

- At ChatGPT's login, a pasted query (`?code=…&state=…`) or an address without `http://` (`localhost:1455/auth/callback?…`) is taken, as in Scramjet, rather than ending the login.
- Pressing Escape at ChatGPT's login after its tokens were saved now says you are logged in but the model list was cancelled, rather than "Login cancelled".

## 0.18.0 — ChatGPT (Codex) login

### Added

- `/login` logs in to a ChatGPT Plus or Pro subscription (Codex): your browser opens OpenAI's login page, and the answer comes back to scramjet-rs by itself. The page's address is shown and copied, so you can open it in another browser or a private window, or paste the address the browser ends on.
- ChatGPT's Codex models for your account are offered as ChatGPT lists them at login, with their context windows and effort levels, including models newer than any list kept by hand. Their requests go to ChatGPT's Codex backend, and the token is renewed when it expires.
- Reaching a ChatGPT usage limit ends the turn at once, saying which plan and when to try again, rather than retrying.
- A `models.json` provider may use `"api": "openai-codex-responses"`, as in Scramjet.

## 0.17.0 — Models named by provider and id

### Changed

- A model is named by its provider and id, `provider/id`, in sessions, `enabledModels`, the model chosen last and output rates, as in Scramjet. Two providers may now offer the same id: GitHub Copilot's `gpt-6-luna`, `claude-opus-5` and others are listed beside the same ids from your `models.json` providers, and the start-up warning about them is gone. An id alone, as in sessions and settings saved before, names the first provider's model.
- The model chosen last is saved as Scramjet saves it, `defaultProvider` and `defaultModel`.
- `/model`'s completion shows each model's id with its provider and puts in `provider/id`. With models of several providers, the start line and "Model set to" name the provider, as the footer does: `(github-copilot) gpt-6-luna`.
- After `/reload`, a session whose model's provider is gone keeps that model (its requests fail, saying so) instead of moving to another provider's model of the same id.

## 0.16.1 — Credentials stay hidden while a login changes

### Fixed

- Saving or renewing a login no longer shows `~/.config/scramjet-rs/auth.json` to the agent's commands that are already running, such as a tmux server it started; before, each renewal of GitHub Copilot's short-lived token did. The file is now made, without logins, before the agent's first command, so a first `/login` stays hidden from those too.
- A practice run under `scripts/without-credentials.sh` no longer warns at start that the hidden `auth.json` is not JSON.

## 0.16.0 — GitHub Copilot login

### Added

- `/login` logs in to GitHub Copilot with GitHub's device login, for github.com or a GitHub Enterprise domain. Your account's Copilot models are offered from then on, with the context, input and output limits, effort levels and token prices Copilot lists, so the footer shows their cost. `/logout` removes the login.
- The login is saved in `~/.config/scramjet-rs/auth.json`, readable by you only and hidden from the agent's tools as other credential stores are. Its short-lived Copilot token is renewed when it expires.
- A model's `maxInputTokens`, as in Scramjet: automatic compaction also runs once the context passes it.

### Fixed

- Messages streams that end with `data: [DONE]` (GitHub Copilot's) are read, and Responses streams whose events each name new ids (GitHub Copilot's) too.

## 0.15.0 — Chat Completions providers

### Added

- A provider's `api` may be `openai-completions`, Chat Completions, which vLLM, Ollama, llama.cpp and many hosted services serve. Tool calls, images, reasoning (`reasoning_content` and the like), usage with cached tokens, and replies cut at the output limit work as with the other APIs.
- What such a server accepts is told from the provider's name and URL as Scramjet tells it (DeepSeek, Together, z.ai, OpenRouter and others), and a provider's or model's `compat` says otherwise with Scramjet's fields.

## 0.14.0 — HTTPS providers

### Added

- A provider's `baseUrl` may be `https://`. Its certificate is checked against the system's trusted certificates, or against those `SSL_CERT_FILE` and `SSL_CERT_DIR` name, so a company's inspection CA in the system's store works. An untrusted certificate fails at once, without retries, and says where trust comes from.

## 0.13.1 — Stores stay hidden across /reload

### Fixed

- A package's credential stores stay hidden after `/reload`, or after a change in the settings menu, while its `models.json` cannot be read. Before, they showed to subagents and hidden turns until the file was fixed.

## 0.13.0 — Packages name their credential stores

### Added

- A `models.json`, the user's or a package's, may list in `credentialFiles` the files and directories that hold its providers' credentials. The agent's tools do not see them wherever they hide the common stores: in subagents always, and in the agent's own turns as `hideCredentials` says. A store inside another hidden directory no longer stops commands from starting.
- `--list-credential-stores` lists the stores hidden from the agent's tools.

### Changed

- The company's local proxy's credential directories are no longer hidden by scramjet-rs itself; its private package names them.
- `scripts/without-credentials.sh` hides the stores that the scramjet-rs built beside it lists. Without such a build it hides the common ones and says so.

## 0.12.1 — Provider programs and models fixed

### Fixed

- A `providersCommand` program is held to its 2 seconds even when it leaves a process running on its output, and the processes it started end with it when it runs out of time. One that writes much to its error output is no longer cut off.
- A model whose `thinkingLevelMap` sends two levels as one (as Scramjet's maps for GPT-5 do) no longer stops Shift+Tab at that level.
- A Responses model without `reasoning: true` is no longer sent reasoning settings, as in Scramjet.
- After `/reload` or a change of model, a model removed from files read without problems is no longer sent requests at its old address; one whose program failed still is.

## 0.12.0 — Providers from models.json

### Changed

- Models come from the providers listed in `models.json`, in Scramjet's format: the one beside the settings (`~/.config/scramjet-rs/models.json`), then one in each installed command set. Each provider has a `baseUrl` (plain `http://` for now), an `api` (`openai-responses` or `anthropic-messages`), an `apiKey` (an environment variable's name, or the key itself) and its `models`, each with its limits, thinking levels, whether it takes images and its prices. `--help` and the README say how. `--endpoint` is gone.
- The company's local proxy's route comes from a private package, installed with `scramjet-rs install`, instead of being built in.
- `/model` and `/scoped-models` name every model's provider, as Scramjet's do, and list the models by provider.

### Added

- A `models.json` may name a program in `providersCommand` whose output adds providers, as a package that learns its models at run time does.
- `scramjet-rs install` takes a directory that has only a `models.json`.
- A model's `cost` may give `longContext` rates for responses whose input is over a number of tokens, and rates by the value of a response header (`header`, `byHeader`), such as the backend that served it.
- What is wrong in the `models.json` files is said at start, by `/reload` and by `--list-models`.

## 0.11.0 — Three new looks to try

### Added

- `/settings` has a Look row: Enter changes how the conversation shows prompts, reasoning, tool calls and replies, at once. `classic` is the look so far; `rails` puts a colored rail beside each block, `panels` puts prompts and calls on the theme's backgrounds (scramjet-dark has them), and `margin` labels each block in a column at the left. In the new looks, a call's line says how it went (✓, ✗, or ○ while it runs) and how long a command took. One of them is to become the default once picked; printed output (`-p`) keeps the classic look.

## 0.10.0 — A theme's own background

### Added

- A theme may color the main background, with `background` among its `colors` (a color or a name from its `vars`, beyond Scramjet's format). The full screen then shows everything on it, dialogs and the footer included, with the theme's `text` color as the color of plain text; a theme without one keeps the terminal's own background, as before.

## 0.9.0 — Themes show as you edit them

### Added

- The theme in use is read again each time its file is saved, and everything shows in it at once, as in Scramjet. A save that is no theme says why above the prompt, and the colors stay as they were until the file is mended.
- The `themes` setting and `--theme PATH` (repeatable) add theme files, or directories of them, to those `/settings` offers, as in Scramjet; `--no-themes` leaves only the built-in themes and those `--theme` names.

### Changed

- `/settings`' list of themes reads their files as it opens, so a theme file added meanwhile is offered without `/reload`.

## 0.8.1 — /hotkeys keeps your search

### Fixed

- After a change, `/hotkeys` shows again with the search you typed, its matches and the action you changed selected, rather than the whole list.
- The last texts naming default keys name yours: Installed's notes (`Enter opens …`, `Enter removes it once you confirm`, `Enter opens it or forgets the approval`), `/scoped-models`' description in the command list (`Ctrl+P cycling`) and the Escape twice setting's description.

## 0.8.0 — Change keys in /hotkeys

### Added

- `/hotkeys` (or Codex's name, `/keymap`) lists every key on the full screen, to search as you type; Enter on an action offers to press a new key for it, add another, remove one or restore its default. Before taking a key, it says what else that key already does where the action works, such as Ctrl+K deleting to the end of the line. The change is saved in `keybindings.json` at once and used at once. With piped input, `/hotkeys` prints the list as before.
- `/keybindings`, as in Claude Code, opens `keybindings.json` in your editor and reads it again when the editor exits, saying what is wrong in it.
- `/settings`' Installed lists `keybindings.json` among the settings files.

## 0.7.1 — Hints name your keys

### Fixed

- The hints name the keys `keybindings.json` gives: those of the lists, `/tree`, `/resume`, `/scoped-models` and `/settings`, `Esc to interrupt`, the queue's `Alt+Up to edit`, `Ctrl+O to expand`, the exit's `Ctrl+C again`, and the settings' descriptions. A hint leaves out an action without keys. `--help` says its keys are the defaults.

### Changed

- Hints write keys alike together, as `Ctrl+A/X` and `←→`, and the exit's hint `Ctrl+C`, not `Ctrl-C`. With piped input, `/scoped-models` says `Models for Ctrl+P: …`.

## 0.7.0 — Keys of your own

### Added

- Keys can be changed: `~/.config/scramjet-rs/keybindings.json`, in Scramjet's format and with its action ids, gives an action other keys, for example `{"app.message.followUp": "ctrl+q"}` where the terminal keeps Alt+Enter, as Windows Terminal does. `[]` leaves an action without keys. It is read at start and by `/reload`; what is wrong in it is said at start and listed in `/settings`' Installed.
- `/hotkeys` lists every action with the keys it has now, those of `/resume`, `/scoped-models`, `/tree` and the lists included, and names the file that changes them.

### Changed

- Ctrl+Up, Shift+Up and other arrows with a modifier no key uses no longer act as the plain arrow, as in Scramjet; Alt+Up and Alt+Down are no longer Up and Down in a dialog's text. Tab no longer adds a space to a list's search.
- Keys the terminal reports in the kitty or modifyOtherKeys forms are all read, not only some, as are F1–F12, Insert, and rxvt's Shift and Ctrl forms.

## 0.6.0 — The terminal's paste key

### Changed

- When the clipboard cannot be read (in a remote session, or under WSL when PowerShell cannot start), the first failed right-click paste names the key that pastes through the terminal itself: Ctrl+Shift+V in Windows Terminal and most others, Command+V on a Mac, Shift+Insert in xterm, which pastes only selected text. Later failures give only the cause.

### Added

- [docs/TERMINALS.md](docs/TERMINALS.md): what each terminal does with copying, pasting and the keys scramjet-rs uses, such as Windows Terminal keeping Alt+Enter for full screen.

## 0.5.0 — Copy on select

### Added

- Copy on select, in `/settings` (`copyOnSelect` in the settings file): text selected with the mouse is copied as soon as the button is let go, or at a double or triple click, so Command+V or Ctrl+V pastes it anywhere at once. It is on by default on macOS only, whose terminals keep Command+C to themselves; a right click or Ctrl+C still copies a selection either way.

### Fixed

- A copy that ends after a new selection was made no longer takes that new selection away.

## 0.4.0 — Copy under WSL inside tmux

### Changed

- Under WSL, a mouse selection and `/copy` go to Windows' clipboard through the PowerShell process that already serves pastes, in 30–200 ms. Copying now works inside tmux, whose default settings drop the terminal's copy sequence (OSC 52), so copying there used to fail silently. Copied text is no longer limited to OSC 52's 75 KB. When PowerShell fails, the copy still goes through the terminal.

## 0.3.0 — Copy on Linux without xclip

### Added

- On Linux with an X server (`DISPLAY`), a mouse selection and `/copy` are copied through the X server itself, so `xclip` and `xsel` are no longer needed for copying either, and copying works in terminals without OSC 52 (GNOME Terminal and other VTE terminals, such as Raspberry Pi OS's). The copy stays pasteable after scramjet-rs exits, held by a small `scramjet-rs` process that ends once another program copies, as `xclip` does. Under Wayland, `wl-copy` is still tried first when it is installed. WSL keeps copying through the terminal.

## 0.2.0 — Paste on Linux without xclip

### Added

- On Linux with an X server (`DISPLAY`), a right-click paste and Ctrl+V or Alt+V's image read the clipboard from the X server itself, in about 1 ms. `xclip`, `xsel` and `wl-paste` are no longer needed for pasting, though they are still tried after it. Under Wayland, this goes through XWayland. Copying still uses the tools or the terminal.
- A paste with no text on the clipboard, as when it holds only an image, says "No text on the clipboard".

## 0.1.1 — Quicker paste under WSL

### Fixed

- Under WSL, a right-click paste takes about 0.1 s instead of 0.7 s, and Alt+V's image about 0.15 s instead of 0.6 s. One PowerShell process, started with the full screen, now reads Windows' clipboard for every paste. It compiles no code and leaves no files in Windows' `%TEMP%`.
- A failed image paste under WSL says why, instead of "No image on the clipboard".

## 0.1.0

Everything before this file began; the Git history has the details.
