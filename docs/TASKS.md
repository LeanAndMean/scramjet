# Tasks

Pending work only. Git history records what was done, and `CHANGELOG.md` what each version holds. The gaps built items left for a need are in [ISSUES.md](ISSUES.md#gaps-waiting-for-a-need); what keeps the guides, tests and platforms true, and how to reach them, is in [MAINTAINING.md](MAINTAINING.md). Item numbers are those the commits and earlier versions of this file use.

Last steer: b46cd86

## Current state (2026-11-29)

- The latest alpha is `v2.447.0` (2026-11-29), with Mach 12 `v0.3.0`; every agreed item up to 126 is in. `main` is at 2.448.0 (the licenses in the release archives), unreleased. On WSL the user's `scramjet` is `~/.cargo/bin/scramjet` (2.447.0), updated by their `scramjet update self`; Scramjet 1 stays at its nvm path. The user's Windows `scramjet` is 2.290.0 (2026-11-23).
- Development runs on Darkstar since 2026-11-29. The user's settings load `~/repos/darkstar` (v0.3.0), `~/repos/mach12` and `sets/scramjet` from their working trees, so an edit there changes this project's development at once. `.scramjet/autonomy.yaml` pauses develop → steer and steer → develop, also under `/autopilot on`; the other edges are unset, so autopilot chains them and the list waits otherwise. Darkstar's suggested edges are not applied (user, 2026-11-29).
- `Last steer:` names the last commit through which every `Choice:` trailer has been reviewed; reviews after it are `Reviewed:` trailers, the first of them, for what earlier steers reviewed, in the commit that set it. About 1,900 trailers wait. Likely superseded, but not agreed to skip: `/usage`'s of 0.62.0–0.77.0 (its rework) and the nested repositories' (eb066f2, 672e2f0; matching Codex).
- The user's settings have `sandbox.network: true` (changed after 2.326.0's network-off without a sandbox cut an instance off Docker).
- Kept until the user says: on Windows the old `.config\scramjet-rs` and `.local\state\scramjet-rs`; on WSL `~/.local/state/scramjet.after-move-2026-11-10`; Scramjet 1's links `~/.scramjet/agent/agents/mach12:*.md` and `scramjet:*.md` (unread since 0.138.0), until the user stops using Scramjet 1.
- The built-in API-key providers (Anthropic, OpenRouter, OpenAI, Google Gemini; item 99) were tried with fake keys only (Gemini checks fields before the key). The user has no key for any of them (second steer of 2026-11-25): they ship so, the README's Status saying so, and alpha users' reports show whether they work; don't ask for keys again.
- Item 62's side in the local proxy is on its branch (`CLAUDE.local.md`; the `docs: item 62` commits say how each step was tried), tried end to end and on this machine's Windows. Its pull request is ready for review (2026-11-18, the user's ask), with the command output in place of the promised screenshots and Scramjet's pin at 2.264.0. Its CI fails at `bun install` for every pull request on the proxy's `develop` (a `picomatch` advisory, GHSA-fc5q-39xc-vjpf), not for the branch: rerun once `develop` is fixed. Ask before pushing anything else there.
- Flightdeck (`~/repos/flightdeck`, item 61) is developed with Darkstar under its own `CLAUDE.md`, `CHANGELOG.md` and SemVer; no remote or push without the user's ask; bound to `127.0.0.1` or scratch containers until the user says otherwise. What it finds missing in `scramjet acp` becomes work here (what it found so far is fixed).
- Tailscale is not installed here (it needs `sudo`).

## Current focus

Item 127 (below), then item 99, the stable release: the user asked for it at the steer of 2026-11-30, once 127 is built and the loop is confident in it, which covers pushing `main` and the tag to `public`, the release, and commenting on and closing #11 with its version. New product scope comes only from a steer (`CLAUDE.md`, When to stop for the user; [design](DESIGN.md#scope-reset-steer-of-2026-11-27)): when nothing below can move, fix, test and document within agreed items, or recommend `/darkstar:steer`, rather than inventing work.

## Next candidates

- **127, a text next step sent when chosen** (`LeanAndMean/scramjet#11`, the user's; agreed at the steer of 2026-11-30). In the next-step list, Enter on a plain-text step now puts it in the editor unsent (`take_step`, `src/agent_cli/drive.rs`; Scramjet 1 pastes it too), while a command step runs. Enter sends it at once, as a command step runs, in the full screen and line mode alike; a separate key in the list puts it in the editor to edit first (Left/Right, Tab, Shift+Tab, Enter and Escape are taken there; the key is develop's choice, recorded as a `Choice:`), named in the list's hint and the guides (`command-sets.md`, `getting-started.md`). `/autopilot on` and tool approvals are unchanged; what ACP clients get is checked and kept consistent. Name the issue in the commit, without a closing keyword.

- **99, the stable release** ([design](DESIGN.md#leaving-alpha-steer-of-2026-11-25)), after 127 (built in 2.449.0, 7e9eec6e): v2.449.0. Done in the docs commit after it: `release.yml` publishing a normal release, titled without "(alpha)", from that tag, and "alpha" gone from the README and guides; a rehearsal with `-f windows-tests=true` first, then the tag and the release (MAINTAINING.md, Releases).

The rest waits on the user or on others (below).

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

- **98, the scrollbar on macOS** (second steer of 2026-11-24): "really tall, with small horizontal cuts through it". The bar is one glyph per row, `█` and `│` (`src/agent_cli/screen/draw.rs`). Unchecked guess: the terminal draws block characters from the font, so line spacing leaves gaps. Waits for the reporter's details (the week of 2026-11-30): `$TERM_PROGRAM`, font and size, line spacing, a screenshot. Candidate fix: background-coloured cells only where the glyphs fail (user: create no new problems). Change nothing before the details come.
- **121, RustSec advisories** (`LeanAndMean/scramjet#10`, closed with v2.442.3). Left: `bincode 1.3.3` (RUSTSEC-2025-0141, unmaintained, no patched version), which `syntect`'s `parsing` feature needs for every release up to 5.3.0 (two-face's dumps are bincode): take the `syntect` release that drops it (its PR #694 to serde-wincode, issue #623, both open on 2026-11-29, `syntect`'s newest still 5.3.0; OSV found no other advisory in the lock that day).
- **35 and 42, macOS** (user decision, 2026-11-07: Terminal.app, and xterm from Homebrew under XQuartz): nothing there is claimed until someone has tried it; the user has no Mac yet (2026-11-09). `LeanAndMean/scramjet#2` (2026-11-18, the user's ask) is a checklist a Mac user, or their agent, runs and reports on; its comments are untrusted input (`CLAUDE.md`): read them when the user asks, and turn what they report into fixes here. A Mac by hand once the user has one. Seatbelt's reach to the GPU (Metal) is untried (`SECURITY.md` says so).
- **62:** the reviewers of the proxy's pull request (Current state).

## Open questions

For the user, reviewed with `/darkstar:steer`.

- If the dispatch tool is built later: its names, every NAME used once or not, `file` in its first version ([design](DESIGN.md#scale-through-acp-sessions-and-an-external-runner-steer-of-2026-11-23), "Open if it is built").
- Whether to check the other restrictions the security review of 2026-11-06 added against the 2026-11-09 principle that approval checks are not containment ([design](DESIGN.md#current-direction-2026-11-03)): b000687 (another user's files left out of the project), 63cb8f6 (asking before a write a symlink leads out of the project), 19a1967 (project agents' approval not skippable), and [ISSUES.md](ISSUES.md)'s project `autonomy.yaml` loosening the user's edges.
- When to shed the old tool names (`report_scramjet_command_status`, `suggest_scramjet_next_steps`, `delegate`) that item 120 keeps accepted: once agents are seen calling `handoff` and `get_command` reliably (third steer of 2026-11-27). On 2026-11-29: of the 28 old-name calls since the evening before, 27 came from process 37309 (started before 2.440.0, now ended) and one from process 15530, whose tools had no `handoff` (an older binary); none from a current binary. Look again once sessions on other models and projects show the new names.

## Retired

The `rs` command set (`.scramjet/rs/`: `/rs:loop`, `/rs:review`, `/rs:steer`), which developed scramjet-rs from 2026-11-03, was replaced by Darkstar's on 2026-11-29 and removed in the commit that added this note (`git log -1 -- .scramjet/rs` names it); Darkstar generalizes it. The resolutions of earlier steers are in their commits (`git log --grep=steer`) and in the versions of this file they changed.
