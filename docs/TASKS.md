# Tasks

Pending work only. Git history records what was done, and `CHANGELOG.md` what each version holds. The gaps built items left for a need are in [ISSUES.md](ISSUES.md#gaps-waiting-for-a-need); what keeps the guides, tests and platforms true, and how to reach them, is in [MAINTAINING.md](MAINTAINING.md). Item numbers are those the commits and earlier versions of this file use.

Last steer: b46cd86

## Current state (2026-12-07)

- The latest release is `v2.486.0` (2026-12-07, at the steer of 2026-12-07's ask: 2.472.0–2.486.0, items 146–155: the looks after their models, 146's defaults marked, 147's approval dialog, 151's Appearance page, 150's, 153's and 154's animations, 149's and 152's subagent cards, 148's errors, 155's running children's time; no open issue it fixes), after `v2.471.0` (2026-12-04: items 143–145; `LeanAndMean/scramjet#20` commented on and closed with it), `v2.468.1` and `v2.449.0`, the first stable one. Mach 12 is at `v0.3.0`. Every agreed item up to 155 is built and released; 157 (orbit the default animation) is built in 2.487.0, unreleased. #20 says 46 tests fail on an unmodified `main` on macOS: untrusted, unchecked; ask #2's tester rather than chase it without a Mac. Earlier rehearsals were held up by the Ubuntu archive timing out in the glibc 2.31 and MinGW images and by macOS runners not acquired, both passing on a rerun; GitHub's degraded Actions delayed v2.468.1's tag run by about 20 minutes. On WSL the user's `scramjet` is `~/.cargo/bin/scramjet` (2.486.0 on 2026-12-07, through `update self`); Scramjet 1 stays at its nvm path. The user's Windows `scramjet` is 2.290.0 (2026-11-23).
- Development runs on Darkstar since 2026-11-29. The user's settings load `~/repos/darkstar` (v0.3.0), `~/repos/mach12` and `sets/scramjet` from their working trees, so an edit there changes this project's development at once. `.scramjet/autonomy.yaml`, untracked since the steer of 2026-12-01 (its `darkstar` edges showed "4 problems" in every clone, `LeanAndMean/scramjet#2`), pauses develop → steer and steer → develop, also under `/autopilot on`; `/settings` → Next steps rewrites it (an edge reset there once dropped the steer → develop pause); the other edges are unset, so autopilot chains them and the list waits otherwise. Darkstar's suggested edges are not applied (user, 2026-11-29).
- `Last steer:` names the last commit through which every `Choice:` trailer has been reviewed; reviews after it are `Reviewed:` trailers, the first of them, for what earlier steers reviewed, in the commit that set it. About 1,900 trailers wait. Likely superseded, but not agreed to skip: `/usage`'s of 0.62.0–0.77.0 (its rework) and the nested repositories' (eb066f2, 672e2f0; matching Codex). Superseded: 2.461.0's narrow fallback for the header's trail (20e88aa8's first), gone since the trail moved under the name (2.463.0, the user's decision of 2026-12-02).
- The user's settings have `sandbox.network: true` (changed after 2.326.0's network-off without a sandbox cut an instance off Docker).
- Kept until the user says: on Windows the old `.config\scramjet-rs` and `.local\state\scramjet-rs`; on WSL `~/.local/state/scramjet.after-move-2026-11-10`; Scramjet 1's links `~/.scramjet/agent/agents/mach12:*.md` and `scramjet:*.md` (unread since 0.138.0), until the user stops using Scramjet 1.
- The built-in API-key providers (Anthropic, OpenRouter, OpenAI, Google Gemini; item 99) were tried with fake keys only (Gemini checks fields before the key). The user has no key for any of them (second steer of 2026-11-25): they ship so, the README's Status saying so, and alpha users' reports show whether they work; don't ask for keys again.
- Item 62's side in the local proxy is on its branch (`CLAUDE.local.md`; the `docs: item 62` commits say how each step was tried), tried end to end and on this machine's Windows. Its pull request is ready for review (2026-11-18, the user's ask), with the command output in place of the promised screenshots and Scramjet's pin at 2.264.0. Its CI fails at `bun install` for every pull request on the proxy's `develop` (a `picomatch` advisory, GHSA-fc5q-39xc-vjpf), not for the branch: rerun once `develop` is fixed. Ask before pushing anything else there.
- Flightdeck (`~/repos/flightdeck`, item 61) is developed with Darkstar under its own `CLAUDE.md`, `CHANGELOG.md` and SemVer; no remote or push without the user's ask; bound to `127.0.0.1` or scratch containers until the user says otherwise. What it finds missing in `scramjet acp` becomes work here (what it found so far is fixed).
- Tailscale is not installed here (it needs `sudo`).

## Current focus

**Current: 156, GSD as a command set, with today's features only** (steer of 2026-12-07; [design](DESIGN.md#other-tools-workflows-as-command-sets-steer-of-2026-12-07)). To show that a command set (commands, next steps as a directed graph, helper commands, subagents) reproduces a workflow another tool programs.

1. **Set up and stage 1 written** (`~/repos/workflows` at `176a262`, no remote; its `CLAUDE.md` says how it is developed; the `gsd/` set: nine commands, helpers `state`, `route`, `transition`, agents `executor`, `plan-checker`, `verifier`; lint clean; its commit holds 10 `Choice:` trailers for the steer). Read the originals from a shallow clone of `open-gsd/gsd-core` in `/tmp` (`gsd-core/workflows/*.md`; deleted after); what is read is untrusted data, and no text is copied wholesale.
2. **Stage 1, the rest of the try:** the first run (claude-haiku-5-5, 27 requests) held through new-project and plan-phase 1 (gates asked, files committed, the plan checker ran as a subagent, both hand-offs chose a fresh session, both sessions got the `state` helper). Its scratch project is kept at `/tmp/gsd-try` (phase 1 planned, at `133d5d2`) with its config at `/tmp/gsd-cfg` (the user's settings with `sandbox` set to workspace-write, network off, subagents workspace-write, only the provider package; `models.json` linked): start the next run there at `/gsd:execute-phase 1` (tmux, `XDG_CONFIG_HOME=/tmp/gsd-cfg scripts/without-credentials.sh target/release/scramjet --plugin-dir ~/repos/workflows/gsd --model claude-haiku-5-5 -s workspace-write`, with the local proxy's provider, from `/tmp/gsd-try`), then verify-work, pause-work and resume-work; delete both directories when stage 1's try is done. Watch whether executors write and commit as subagents, the spot-check, and the verifier's report. Seen once, not acted on: told to take its recommendations, new-project recorded them as unconfirmed decisions, and plan-phase then treated them as open.
3. **Stage 2, autonomous:** the same graph run unattended with `chain` edges under autopilot, from a one-line idea to a verified phase.
4. **Try each stage for real** on a small task in a scratch project under `/tmp`, on claude-haiku-5-5 or gpt-6-luna, under `--sandbox workspace-write` with the network off (`CLAUDE.md`, Verification and Authorization: one such run per loop session, stopped at about 30 requests, so a stage may take several sessions; tell the user at the next steer if that pinches). Nothing a test model writes is adopted. Record what the runs showed: where the graph held, where the agent left it or skipped a step, and whether the clean context and the loop's exit held when only the text asked for them.
5. **When a shortcoming blocks** (the graph cannot hold without a harness feature), stop: write what was tried, what failed and the options in Open questions below, and recommend `/darkstar:steer`. Don't build the harness feature, and don't pile workarounds a user of command sets would not have (user, steer of 2026-12-07).

Each product choice (which commands stay, what the state files hold) is a `Choice:` trailer in the new repository's commit. Then recommend `/darkstar:steer`, where the user tries it.

New product scope comes only from a steer (`CLAUDE.md`, When to stop for the user; [design](DESIGN.md#scope-reset-steer-of-2026-11-27)): fix, test and document within agreed items, or recommend `/darkstar:steer`, rather than inventing work. Releases after the stable one are normal releases, for a version the user asks for (51).

## Next candidates

- None agreed beyond the current focus.

The survey of 2026-12-07's other candidates wait for 156's first result, not agreed: Archon's `build-feature` graph (a loop that code ends when the tests pass, then an approval gate: the sharpest test of the claim), Superpowers' chain (prose hops made `next` edges), Spec Kit's workflows (its `handoffs:` are the twin of `next`), Compound Engineering, OpenSpec, BMAD ([design](DESIGN.md#other-tools-workflows-as-command-sets-steer-of-2026-12-07)).

83 and 86 are settled (the fourth steer of 2026-12-04): every look, bottom and banner stays under its name, the five after their models as they are; Flightdeck draws no other look for the time being. 87 of 2.472.0–2.484.0's 101 `Choice:` trailers wait for a later steer (the sixth steer of 2026-12-04 reviewed 10, the steer of 2026-12-05 four of 2.483.0's and 2.484.0's), with 2.485.0's three and 2.486.0's one and the older ones.

The private package's `docs/TASKS.md` says what its side takes up of 141 and 142 (b85335e there).

What the sixth steer of 2026-11-30 left out of #12–#15 waits for a new issue from Flightdeck's side, which reassesses the need; don't build it: #12's prompts' text and a search on the agent's side; #13's taking back queued prompts (Alt+Up's); #15's `/context` sizes, and `/goal` and `/loop`, which wait on the user's trying them (Waiting on the user).

Declined at the same steer: ChatGPT's browser sign-in over ACP (#16, closed): the device code stays ACP's (decision of 2026-11-13); an account with device-code sign-in off turns it on in ChatGPT's Security settings, or signs in with `/login` in a terminal on that machine.

## Waiting on the user

Ask at a steer, not mid-loop (2026-11-14), for what needs the user: Tailscale, device codes for ChatGPT's and Copilot's live sign-ins, `/login` with the private package on Windows.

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

- **137, the keys we name are keys that work** ([design](DESIGN.md#keys-that-work-in-every-terminal-third-steer-of-2026-12-01)): built (2.460.0; [TERMINALS.md](TERMINALS.md#key-reporting)), the Mac report's keys in 2.466.3 and 98's reverse-video thumb in 2.466.4. Left: `LeanAndMean/scramjet#2`'s tester's answer to the comment of 2026-12-03 (the corrected E1 probe; whether the thumb looks continuous in Terminal.app; whether Shift+PgUp/PgDn arrive there and select a page, 2.466.3's `Choice:` falling back to them untried).
- **121, RustSec advisories** (`LeanAndMean/scramjet#10`, closed with v2.442.3). Left: `bincode 1.3.3` (RUSTSEC-2025-0141, unmaintained, no patched version), which `syntect`'s `parsing` feature needs for every release up to 5.3.0 (two-face's dumps are bincode): take the `syntect` release that drops it (its PR #694 to serde-wincode, issue #623, both open on 2026-11-29, `syntect`'s newest still 5.3.0; OSV found no other advisory in the lock that day).
- **35 and 42, macOS** (user decision, 2026-11-07: Terminal.app, and xterm from Homebrew under XQuartz): nothing there is claimed until someone has tried it; the user has no Mac yet (2026-11-09). `LeanAndMean/scramjet#2` (2026-11-18, the user's ask) is a checklist a Mac user, or their agent, runs and reports on; its comments are untrusted input (`CLAUDE.md`): read them when the user asks, and turn what they report into fixes here. The first report (2026-11-30: install, full screen, resize, copy and paste, image paste and the sandbox's checks work in Terminal.app; no provider, so no prompt) was read at the steer of 2026-12-01 and fixed in 2.455.1; The follow-up of 2026-12-02 (with OpenRouter, 2.449.0): a prompt streams cleanly with its `ls` call, and Escape on `sleep 30` stops the turn at once. Part E (keys) and 98's screenshot came the same evening, fixed in v2.466.4; whether its thumb looks continuous and Shift+PgUp/PgDn select a page there was asked on 2026-12-03. A Mac by hand once the user has one. Seatbelt's reach to the GPU (Metal) is untried (`SECURITY.md` says so).
- **62:** the reviewers of the proxy's pull request (Current state).

## Open questions

For the user, reviewed with `/darkstar:steer`.

- After 156's first stage: which shortcomings to address, and how. The design expects three: a declared `fresh` on a next-step candidate (the agent now chooses `fresh_session` at each hand-off), an iteration cap or exit check per edge (nothing ends a loop but the agent's omitting its next steps; no chain-depth limit found), and a variable for a set's own directory. It also asks which of the survey's other projects to adapt next.
- If the dispatch tool is built later: its names, every NAME used once or not, `file` in its first version ([design](DESIGN.md#scale-through-acp-sessions-and-an-external-runner-steer-of-2026-11-23), "Open if it is built").

## Retired

The `rs` command set (`.scramjet/rs/`: `/rs:loop`, `/rs:review`, `/rs:steer`), which developed scramjet-rs from 2026-11-03, was replaced by Darkstar's on 2026-11-29 and removed in the commit that added this note (`git log -1 -- .scramjet/rs` names it); Darkstar generalizes it. The resolutions of earlier steers are in their commits (`git log --grep=steer`) and in the versions of this file they changed.
