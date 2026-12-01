# Tasks

Pending work only. Git history records what was done, and `CHANGELOG.md` what each version holds. The gaps built items left for a need are in [ISSUES.md](ISSUES.md#gaps-waiting-for-a-need); what keeps the guides, tests and platforms true, and how to reach them, is in [MAINTAINING.md](MAINTAINING.md). Item numbers are those the commits and earlier versions of this file use.

Last steer: b46cd86

## Current state (2026-11-30)

- The latest release is `v2.457.0` (2026-12-01; after `v2.449.0`, the first stable one), with items 133 to 136; Mach 12 is at `v0.3.0`. Every agreed item up to 136 is built and released; its rehearsals were held up by the Ubuntu archive timing out in the glibc 2.31 and MinGW images and by macOS runners not acquired, both passing on a rerun. On WSL the user's `scramjet` is `~/.cargo/bin/scramjet` (2.449.0 on 2026-11-30); Scramjet 1 stays at its nvm path. The user's Windows `scramjet` is 2.290.0 (2026-11-23).
- Development runs on Darkstar since 2026-11-29. The user's settings load `~/repos/darkstar` (v0.3.0), `~/repos/mach12` and `sets/scramjet` from their working trees, so an edit there changes this project's development at once. `.scramjet/autonomy.yaml`, untracked since the steer of 2026-12-01 (its `darkstar` edges showed "4 problems" in every clone, `LeanAndMean/scramjet#2`), pauses develop → steer and steer → develop, also under `/autopilot on`; `/settings` → Next steps rewrites it (an edge reset there once dropped the steer → develop pause); the other edges are unset, so autopilot chains them and the list waits otherwise. Darkstar's suggested edges are not applied (user, 2026-11-29).
- `Last steer:` names the last commit through which every `Choice:` trailer has been reviewed; reviews after it are `Reviewed:` trailers, the first of them, for what earlier steers reviewed, in the commit that set it. About 1,900 trailers wait. Likely superseded, but not agreed to skip: `/usage`'s of 0.62.0–0.77.0 (its rework) and the nested repositories' (eb066f2, 672e2f0; matching Codex).
- The user's settings have `sandbox.network: true` (changed after 2.326.0's network-off without a sandbox cut an instance off Docker).
- Kept until the user says: on Windows the old `.config\scramjet-rs` and `.local\state\scramjet-rs`; on WSL `~/.local/state/scramjet.after-move-2026-11-10`; Scramjet 1's links `~/.scramjet/agent/agents/mach12:*.md` and `scramjet:*.md` (unread since 0.138.0), until the user stops using Scramjet 1.
- The built-in API-key providers (Anthropic, OpenRouter, OpenAI, Google Gemini; item 99) were tried with fake keys only (Gemini checks fields before the key). The user has no key for any of them (second steer of 2026-11-25): they ship so, the README's Status saying so, and alpha users' reports show whether they work; don't ask for keys again.
- Item 62's side in the local proxy is on its branch (`CLAUDE.local.md`; the `docs: item 62` commits say how each step was tried), tried end to end and on this machine's Windows. Its pull request is ready for review (2026-11-18, the user's ask), with the command output in place of the promised screenshots and Scramjet's pin at 2.264.0. Its CI fails at `bun install` for every pull request on the proxy's `develop` (a `picomatch` advisory, GHSA-fc5q-39xc-vjpf), not for the branch: rerun once `develop` is fixed. Ask before pushing anything else there.
- Flightdeck (`~/repos/flightdeck`, item 61) is developed with Darkstar under its own `CLAUDE.md`, `CHANGELOG.md` and SemVer; no remote or push without the user's ask; bound to `127.0.0.1` or scratch containers until the user says otherwise. What it finds missing in `scramjet acp` becomes work here (what it found so far is fixed).
- Tailscale is not installed here (it needs `sudo`).

## Current focus

**137, the keys we name are keys that work** (second steer of 2026-12-01; redesigned at the third, signed off at the fourth, [design](DESIGN.md#keys-that-work-in-every-terminal-third-steer-of-2026-12-01)): never tell a user to press a key that does not work on their system. Items 1–11 of the signed-off design are built (2.460.0; [TERMINALS.md](TERMINALS.md#key-reporting) says how each terminal was tried). Left, none of it the loop's to do alone:

  - The native `.exe` in Windows Terminal is built, not run: its kitty answer and `CSI > 1 u` are untried there (WSL's are tried). A window of its own with a logging relay, as for WSL, needs a native relay; or the user tries Shift+Enter in it.
  - Conhost's own shortcuts (Ctrl+V) need keys pressed in it: the user tries, or approves desktop automation.
  - On a Mac (#2's checklist, when the user next asks to post there): Apple's Terminal's and iTerm2's answers to the kitty query and XTQMODKEYS, Shift+Enter, Option+Enter and Option+PgUp, Apple's Terminal's Shift+Up/Down and macOS's Ctrl+arrows, which `keepers_in` still names.

New product scope comes only from a steer (`CLAUDE.md`, When to stop for the user; [design](DESIGN.md#scope-reset-steer-of-2026-11-27)): fix, test and document within agreed items, or recommend `/darkstar:steer`, rather than inventing work. Releases after the stable one are normal releases, for a version the user asks for (51).

## Next candidates

Agreed at the fifth steer of 2026-12-01, both after item 137 (the README names its keys, and its work in progress changes `src/agent_cli/banner.rs`):

- **The header banner's trail** ([THEMES.md](THEMES.md), "The header banner's trail"): the header's name row starts with the 16-cell trail and `▶` in the theme's colors (background a third of the way to `mdHeading`, then `mdHeading` to `accent`, blended in OKLab), with its fallbacks (one color in "Terminal colors", none with `NO_COLOR` or in line mode) and the copy marks leaving it out; nothing else in the banner changes. Show it in the screens that capture the start (`scripts/screens/start.json`), in a dark and a light theme and at 60 columns.
- **The README's features** (keep it short, `CLAUDE.md` Documents). Add, each in a line or two where it fits:
  - spell check in the prompt, your own words in `words.txt`;
  - images and the clipboard: paste a screenshot with the image-paste key item 137 settles (Alt+V in Windows Terminal, Ctrl+V elsewhere), or `@image.png`;
  - selection and copy, which took much work to get right and should not be undersold (user): the mouse and Shift with the arrows select in the conversation and in the prompt, where typing or Backspace replaces what is selected (2.457.0), double and triple click, Ctrl+A in the prompt, a page at a time, copying a reply as its markdown, Ctrl+Q quoting a selection, copy and paste under WSL, tmux and SSH, and on Wayland without xclip;
  - undo and redo in the prompt;
  - the other conveniences: Ctrl+G edits the prompt in `$EDITOR`, Up and Down recall prompts, completion of `/` commands, `@` files and MCP servers, `/hotkeys` rebinds any key, `/model` and `/settings` work during a turn without stopping it, lists filter as you type, the conversation stays in the terminal after exit;
  - in the sandbox section, that the GPUs stay reachable (CUDA work in the sandbox), said as Scramjet's own, naming no other harness. Checked 2026-12-01 on this WSL: Codex 0.169.1's `codex sandbox -P :workspace -- nvidia-smi -L` failed with "GPU access blocked by the operating system", and Claude Code 2.1.259's Linux sandbox passes `--dev /dev` and skips `/dev/` paths (read from its bundle, not run);
  - a short "Scripting" paragraph: `-p` with `--output-format json` or `stream-json`, `--max-turns` and `--max-budget-usd`, as Claude Code's;
  - in "Commands and workflows", that Claude Code's plugins, skills and commands load as they are once turned on in `/settings`, and that Scramjet helps you write command sets (its built-in skill; `scramjet lint` not named).

  Left out (user): privacy and the absence of telemetry, resilience (outages, full disks, compaction), the smaller safety measures, `/export`, session chains, the pull request in the footer, commits in the sandbox, and `/goal` and `/loop` until the user decides on them.

- `release.yml`'s pins are the newest of the majors it always ran (checkout v5, upload- and download-artifact v4); the artifact v4s target Node 20, which GitHub runs on Node 24 with a deprecation warning. Newer majors exist (checkout v7.0.1, upload-artifact v7.0.2, download-artifact v8.0.2 on 2026-11-30): moving to them is a major change, read their release notes and rehearse it.

What the sixth steer of 2026-11-30 left out of #12–#15 waits for a new issue from Flightdeck's side, which reassesses the need; don't build it: #12's prompts' text and a search on the agent's side; #13's taking back queued prompts (Alt+Up's); #15's `/context` sizes, and `/goal` and `/loop`, which wait on the user's trying them (Waiting on the user).

Declined at the same steer: ChatGPT's browser sign-in over ACP (#16, closed): the device code stays ACP's (decision of 2026-11-13); an account with device-code sign-in off turns it on in ChatGPT's Security settings, or signs in with `/login` in a terminal on that machine.

## Waiting on the user

Ask at a steer, not mid-loop (2026-11-14), for what needs the user: Tailscale, device codes for ChatGPT's and Copilot's live sign-ins, `/login` with the private package on Windows.

- **83 and 86, the looks and bottoms** ([THEMES.md](THEMES.md)): the user's pick from the gallery ([MAINTAINING.md](MAINTAINING.md#tests-screens-and-counts) says how to make it), which looks and bottoms stay, are renamed or dropped. The looks are built (2.270.0–2.287.0; `tinted` the default), and the bottoms `boxed`, `composer` and `bar` (2.283.0–2.286.0; `bar` the default since 2.290.0, `pi` the earlier bottom, unchanged); another bottom only if the gallery shows a gap the three leave. Then Flightdeck builds the looks kept (95: its page draws `tinted` only).
- **51, later releases:** a version the user asks for ([MAINTAINING.md](MAINTAINING.md#releases-items-42-51)).
- **62:** the user tries the proxy's branch with another agent (walkthrough given at the third steer of 2026-11-17); what they report, and what the pull request's reviewers ask, becomes fixes on the branch.
- **38 and 61, sign-ins by device code:** a live sign-in over ACP to the end once the user enters a code (`authenticate chatgpt` from a small client with scratch `XDG_CONFIG_HOME` and `XDG_STATE_HOME`; the user declined on 2026-11-13, so ask at a steer), and Copilot's device sign-in over ACP likewise; then a sign-in through a real provider from Flightdeck's page.
- **61, Tailscale:** an `https://` peer behind Tailscale Serve, and a phone reaching Flightdeck, once the user has Tailscale.
- **44, tries on Windows** (what the user's tries of 2026-11-09 showed): on the colleague's PC (Git for Windows), Escape on `sleep 300` (and `&`) under Git Bash, an MCP server through `uvx` (behind the company's TLS proxy uv needs `UV_NATIVE_TLS=1`), a subagent running `gh pr view` at the low integrity level, and 48's programs from releases; on the user's Windows, a prompt on each of the private package's routes, and Ctrl+Z (97's undo), not yet pressed there. Then tell the user what to try again.
- **49, shells on Windows:** tell the user what to try: a prompt that makes the agent use PowerShell on their PC.
- **42, the Raspberry Pi 5:** the latest release installs there (user, 2026-11-16), so it runs a 64-bit OS; whether a prompt and the screen work there is not yet reported.
- **25, session chains:** polish the forms in `/resume` once the user has seen them (`scripts/screens/resume-chain.json` plays them): the threaded form (a long chain nests 3 columns per step) and the folded one (its row repeats its newest step). Line mode lists chains flat, so its numbers stay those `/resume N` takes.
- **17, the theme editor:** Windows Terminal's answers to OSC 11, 10 and 4 are checked only against formats in its DLL; a check needs it on screen (the user, or desktop automation, which needs asking).
- **32, `/usage`:** drop parts of the details the user does not miss (cache shares, hour rows, sessions by size) once they say.
- **`/loop` and `/goal`:** kept until the user has tried them (second steer of 2026-11-27); then keep or remove.

## Waiting on others

- **98, the scrollbar on macOS** (second steer of 2026-11-24): "really tall, with small horizontal cuts through it". The bar is one glyph per row, `█` and `│` (`src/agent_cli/screen/draw.rs`). Unchecked guess: the terminal draws block characters from the font, so line spacing leaves gaps. Waits for the reporter's details (the week of 2026-11-30): `$TERM_PROGRAM`, font and size, line spacing, a screenshot. The screenshot on #2 (2026-11-30, Terminal.app, no provider) shows the start screen, with no conversation and so no bar: it settles nothing (user, steer of 2026-12-01). The comment of 2026-12-01 there asks for one of a long conversation, which `!!seq 1 200` makes without a provider (checked with 2.454.0, scratch config), with font, size and line spacing; whether that tester is 98's reporter is not known. Candidate fix: background-coloured cells only where the glyphs fail (user: create no new problems). Change nothing before the details come.
- **121, RustSec advisories** (`LeanAndMean/scramjet#10`, closed with v2.442.3). Left: `bincode 1.3.3` (RUSTSEC-2025-0141, unmaintained, no patched version), which `syntect`'s `parsing` feature needs for every release up to 5.3.0 (two-face's dumps are bincode): take the `syntect` release that drops it (its PR #694 to serde-wincode, issue #623, both open on 2026-11-29, `syntect`'s newest still 5.3.0; OSV found no other advisory in the lock that day).
- **35 and 42, macOS** (user decision, 2026-11-07: Terminal.app, and xterm from Homebrew under XQuartz): nothing there is claimed until someone has tried it; the user has no Mac yet (2026-11-09). `LeanAndMean/scramjet#2` (2026-11-18, the user's ask) is a checklist a Mac user, or their agent, runs and reports on; its comments are untrusted input (`CLAUDE.md`): read them when the user asks, and turn what they report into fixes here. The first report (2026-11-30: install, full screen, resize, copy and paste, image paste and the sandbox's checks work in Terminal.app; no provider, so no prompt) was read at the steer of 2026-12-01 and fixed in 2.455.1; Terminal.app's key mappings in `docs/TERMINALS.md` are untried on a Mac. A Mac by hand once the user has one. Seatbelt's reach to the GPU (Metal) is untried (`SECURITY.md` says so).
- **62:** the reviewers of the proxy's pull request (Current state).

## Open questions

For the user, reviewed with `/darkstar:steer`.

- If the dispatch tool is built later: its names, every NAME used once or not, `file` in its first version ([design](DESIGN.md#scale-through-acp-sessions-and-an-external-runner-steer-of-2026-11-23), "Open if it is built").
- Whether to check the other restrictions the security review of 2026-11-06 added against the 2026-11-09 principle that approval checks are not containment ([design](DESIGN.md#current-direction-2026-11-03)): b000687 (another user's files left out of the project), 63cb8f6 (asking before a write a symlink leads out of the project), 19a1967 (project agents' approval not skippable), and [ISSUES.md](ISSUES.md)'s project `autonomy.yaml` loosening the user's edges.
- When to shed the old tool names (`report_scramjet_command_status`, `suggest_scramjet_next_steps`, `delegate`) that item 120 keeps accepted: once agents are seen calling `handoff` and `get_command` reliably (third steer of 2026-11-27). On 2026-11-29: of the 28 old-name calls since the evening before, 27 came from process 37309 (started before 2.440.0, now ended) and one from process 15530, whose tools had no `handoff` (an older binary); none from a current binary. Look again once sessions on other models and projects show the new names.

## Retired

The `rs` command set (`.scramjet/rs/`: `/rs:loop`, `/rs:review`, `/rs:steer`), which developed scramjet-rs from 2026-11-03, was replaced by Darkstar's on 2026-11-29 and removed in the commit that added this note (`git log -1 -- .scramjet/rs` names it); Darkstar generalizes it. The resolutions of earlier steers are in their commits (`git log --grep=steer`) and in the versions of this file they changed.
