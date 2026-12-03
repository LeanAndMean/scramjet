# Tasks

Pending work only. Git history records what was done, and `CHANGELOG.md` what each version holds. The gaps built items left for a need are in [ISSUES.md](ISSUES.md#gaps-waiting-for-a-need); what keeps the guides, tests and platforms true, and how to reach them, is in [MAINTAINING.md](MAINTAINING.md). Item numbers are those the commits and earlier versions of this file use.

Last steer: b46cd86

## From the review of bf0df7e6 (2026-12-03)

- Archive names (item 141), minor, not fixed: an archive whose one top directory has a generic name (`package/`, `dist/`, `release/`) is named after it, so two unrelated ones replace each other; a set zipped flat with only `commands/` at its top becomes a package named `commands` that holds no set. Taking the file's name when the top directory's name is such a word, or when the top directory is itself `commands`/`agents`, would cover both.

## Current state (2026-12-03)

- The latest release is `v2.467.0` (2026-12-03: item 141, packages from an archive file), after `v2.466.4` the same day (2.466.1–2.466.4: #19's Ctrl+O freeze, commented on; `update self` asking `releases/latest`; and the Mac report's fixes), which went out before 141 against the third steer of 2026-12-03 (the develop run had read TASKS.md before that steer's commits; the user chose to keep it); after `v2.449.0`, the first stable one. Mach 12 is at `v0.3.0`. Every agreed item up to 141 is built and released. Earlier rehearsals were held up by the Ubuntu archive timing out in the glibc 2.31 and MinGW images and by macOS runners not acquired, both passing on a rerun. On WSL the user's `scramjet` is `~/.cargo/bin/scramjet` (2.467.0 on 2026-12-03, through `update self`); Scramjet 1 stays at its nvm path. The user's Windows `scramjet` is 2.290.0 (2026-11-23).
- Development runs on Darkstar since 2026-11-29. The user's settings load `~/repos/darkstar` (v0.3.0), `~/repos/mach12` and `sets/scramjet` from their working trees, so an edit there changes this project's development at once. `.scramjet/autonomy.yaml`, untracked since the steer of 2026-12-01 (its `darkstar` edges showed "4 problems" in every clone, `LeanAndMean/scramjet#2`), pauses develop → steer and steer → develop, also under `/autopilot on`; `/settings` → Next steps rewrites it (an edge reset there once dropped the steer → develop pause); the other edges are unset, so autopilot chains them and the list waits otherwise. Darkstar's suggested edges are not applied (user, 2026-11-29).
- `Last steer:` names the last commit through which every `Choice:` trailer has been reviewed; reviews after it are `Reviewed:` trailers, the first of them, for what earlier steers reviewed, in the commit that set it. About 1,900 trailers wait. Likely superseded, but not agreed to skip: `/usage`'s of 0.62.0–0.77.0 (its rework) and the nested repositories' (eb066f2, 672e2f0; matching Codex). Superseded: 2.461.0's narrow fallback for the header's trail (20e88aa8's first), gone since the trail moved under the name (2.463.0, the user's decision of 2026-12-02).
- The user's settings have `sandbox.network: true` (changed after 2.326.0's network-off without a sandbox cut an instance off Docker).
- Kept until the user says: on Windows the old `.config\scramjet-rs` and `.local\state\scramjet-rs`; on WSL `~/.local/state/scramjet.after-move-2026-11-10`; Scramjet 1's links `~/.scramjet/agent/agents/mach12:*.md` and `scramjet:*.md` (unread since 0.138.0), until the user stops using Scramjet 1.
- The built-in API-key providers (Anthropic, OpenRouter, OpenAI, Google Gemini; item 99) were tried with fake keys only (Gemini checks fields before the key). The user has no key for any of them (second steer of 2026-11-25): they ship so, the README's Status saying so, and alpha users' reports show whether they work; don't ask for keys again.
- Item 62's side in the local proxy is on its branch (`CLAUDE.local.md`; the `docs: item 62` commits say how each step was tried), tried end to end and on this machine's Windows. Its pull request is ready for review (2026-11-18, the user's ask), with the command output in place of the promised screenshots and Scramjet's pin at 2.264.0. Its CI fails at `bun install` for every pull request on the proxy's `develop` (a `picomatch` advisory, GHSA-fc5q-39xc-vjpf), not for the branch: rerun once `develop` is fixed. Ask before pushing anything else there.
- Flightdeck (`~/repos/flightdeck`, item 61) is developed with Darkstar under its own `CLAUDE.md`, `CHANGELOG.md` and SemVer; no remote or push without the user's ask; bound to `127.0.0.1` or scratch containers until the user says otherwise. What it finds missing in `scramjet acp` becomes work here (what it found so far is fixed).
- Tailscale is not installed here (it needs `sudo`).

## Current focus

**137, the keys we name are keys that work** (second steer of 2026-12-01; redesigned at the third, signed off at the fourth, [design](DESIGN.md#keys-that-work-in-every-terminal-third-steer-of-2026-12-01)): never tell a user to press a key that does not work on their system. Items 1–11 of the signed-off design are built (2.460.0; [TERMINALS.md](TERMINALS.md#key-reporting) says how each terminal was tried, the user's Windows Terminal and conhost presses included). The Mac part's report came on `LeanAndMean/scramjet#2` (joey-at-loop, 2026-12-02, 2.466.0, Terminal.app 2.15, macOS 26.6.2, Option as Meta, no keyboard mappings), read at the second steer of 2026-12-03. Its keys (E1–E3) are built in 2.466.3, and 98's scrollbar thumb (a reverse-video space in place of `█`, whose rows SF Mono showed apart) in 2.466.4, both released in v2.466.4. What remains (user, that steer):

- **141, packages from an archive file** (third steer of 2026-12-03, [design](DESIGN.md#packages-from-an-archive-file-third-steer-of-2026-12-03)) is built and released in 2.467.0, tried on Linux (over a git install, a login and a prompt through the unpacked program) and with the CLI on this machine's Windows. Left: at the private package's next session, say in its `docs/TASKS.md` that its release can ship an archive per platform holding `models.json` and its program at the path `models.json` names (`scramjet install FILE` unpacks it as is, the name from the file's, without version and platform), and that its own `install` can go (that repository's loop and the user decide there; another session was committing there on 2026-12-03).
- **#2's answer:** the comment of 2026-12-03 gave the corrected E1 probe and asked whether the thumb now looks continuous in Terminal.app and whether Shift+PgUp/PgDn arrive there and select a page (2.466.3's `Choice:` falls back to them untried); it waits on the tester (Waiting on others).

New product scope comes only from a steer (`CLAUDE.md`, When to stop for the user; [design](DESIGN.md#scope-reset-steer-of-2026-11-27)): fix, test and document within agreed items, or recommend `/darkstar:steer`, rather than inventing work. Releases after the stable one are normal releases, for a version the user asks for (51).

## Next candidates

- **142's other side:** 2.468.0 reads a model with `reasoning: true` whose `thinkingLevelMap` maps all seven levels to `null` (and a catalog entry with an empty effort list) as thinking at its own effort, asked for none. At the private package's next session, say in its `docs/TASKS.md` that its Ergo cards can map to that form with `engines` `>=2.468.0` once a release holds it (its item 3, which also waits on the proxy's card flag).

After those, none the loop can move alone: the lists below need the user, a Mac or others; recommend `/darkstar:steer`.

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

- **121, RustSec advisories** (`LeanAndMean/scramjet#10`, closed with v2.442.3). Left: `bincode 1.3.3` (RUSTSEC-2025-0141, unmaintained, no patched version), which `syntect`'s `parsing` feature needs for every release up to 5.3.0 (two-face's dumps are bincode): take the `syntect` release that drops it (its PR #694 to serde-wincode, issue #623, both open on 2026-11-29, `syntect`'s newest still 5.3.0; OSV found no other advisory in the lock that day).
- **35 and 42, macOS** (user decision, 2026-11-07: Terminal.app, and xterm from Homebrew under XQuartz): nothing there is claimed until someone has tried it; the user has no Mac yet (2026-11-09). `LeanAndMean/scramjet#2` (2026-11-18, the user's ask) is a checklist a Mac user, or their agent, runs and reports on; its comments are untrusted input (`CLAUDE.md`): read them when the user asks, and turn what they report into fixes here. The first report (2026-11-30: install, full screen, resize, copy and paste, image paste and the sandbox's checks work in Terminal.app; no provider, so no prompt) was read at the steer of 2026-12-01 and fixed in 2.455.1; The follow-up of 2026-12-02 (with OpenRouter, 2.449.0): a prompt streams cleanly with its `ls` call, and Escape on `sleep 30` stops the turn at once. Part E (keys) and 98's screenshot came the same evening, fixed in v2.466.4; whether its thumb looks continuous and Shift+PgUp/PgDn select a page there was asked on 2026-12-03. A Mac by hand once the user has one. Seatbelt's reach to the GPU (Metal) is untried (`SECURITY.md` says so).
- **62:** the reviewers of the proxy's pull request (Current state).

## Open questions

For the user, reviewed with `/darkstar:steer`.

- If the dispatch tool is built later: its names, every NAME used once or not, `file` in its first version ([design](DESIGN.md#scale-through-acp-sessions-and-an-external-runner-steer-of-2026-11-23), "Open if it is built").
- Whether to check the other restrictions the security review of 2026-11-06 added against the 2026-11-09 principle that approval checks are not containment ([design](DESIGN.md#current-direction-2026-11-03)): b000687 (another user's files left out of the project), 63cb8f6 (asking before a write a symlink leads out of the project), 19a1967 (project agents' approval not skippable), and [ISSUES.md](ISSUES.md)'s project `autonomy.yaml` loosening the user's edges.
- When to shed the old tool names (`report_scramjet_command_status`, `suggest_scramjet_next_steps`, `delegate`) that item 120 keeps accepted: once agents are seen calling `handoff` and `get_command` reliably (third steer of 2026-11-27). On 2026-11-29: of the 28 old-name calls since the evening before, 27 came from process 37309 (started before 2.440.0, now ended) and one from process 15530, whose tools had no `handoff` (an older binary); none from a current binary. Look again once sessions on other models and projects show the new names.

## Retired

The `rs` command set (`.scramjet/rs/`: `/rs:loop`, `/rs:review`, `/rs:steer`), which developed scramjet-rs from 2026-11-03, was replaced by Darkstar's on 2026-11-29 and removed in the commit that added this note (`git log -1 -- .scramjet/rs` names it); Darkstar generalizes it. The resolutions of earlier steers are in their commits (`git log --grep=steer`) and in the versions of this file they changed.
