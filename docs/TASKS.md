# Tasks

Pending work only. Git history records what was done, and `CHANGELOG.md` what each version holds. The gaps built items left for a need are in [ISSUES.md](ISSUES.md#gaps-waiting-for-a-need); what keeps the guides, tests and platforms true, and how to reach them, is in [MAINTAINING.md](MAINTAINING.md). Item numbers are those the commits and earlier versions of this file use.

Last steer: 3a40dce9

## Current state (2026-12-16)

- The latest release is `v2.512.1` (2026-12-16, at the user's ask at the steer of 2026-12-15: 2.510.0–2.512.1, items 165–167: sign-in pages over SSH, the sandbox on diskless machines, site packages; `LeanAndMean/scramjet#25`, `#26` and `#28` commented on and closed with it), after `v2.509.0` (2026-12-11: 2.490.0–2.509.0, items 160–164: MCP sign-in, hooks, `${CLAUDE_PLUGIN_ROOT}`; `#21`–`#24` and `#27` closed with it), `v2.489.0` (2026-12-10: items 158 and 159), `v2.487.0` (2026-12-09: item 157), `v2.486.0` (2026-12-07: items 146–155), `v2.471.0` (2026-12-04: items 143–145; `#20` closed with it), `v2.468.1` and `v2.449.0`, the first stable one. Mach 12 is at `v0.3.0`. Every agreed item up to 167 is built and released. #20 says 46 tests fail on an unmodified `main` on macOS: untrusted, unchecked; ask #2's tester rather than chase it without a Mac. Earlier rehearsals were held up by the Ubuntu archive timing out in the glibc 2.31 and MinGW images and by macOS runners not acquired, both passing on a rerun; GitHub's degraded Actions delayed v2.468.1's tag run by about 20 minutes. On WSL the user's `scramjet` is `~/.cargo/bin/scramjet` (2.512.1 on 2026-12-16, through `update self`); Scramjet 1 stays at its nvm path. The user's Windows `scramjet` is 2.486.0 (`C:\Users\…\AppData\Local\Programs\scramjet\scramjet.exe`, read 2026-12-16).
- Development runs on Darkstar since 2026-11-29. The user's settings load `~/repos/darkstar` (v0.3.0), `~/repos/mach12` and `sets/scramjet` from their working trees, so an edit there changes this project's development at once. `.scramjet/autonomy.yaml`, untracked since the steer of 2026-12-01 (its `darkstar` edges showed "4 problems" in every clone, `LeanAndMean/scramjet#2`), pauses develop → steer and steer → develop, also under `/autopilot on`; `/settings` → Next steps rewrites it (an edge reset there once dropped the steer → develop pause); the other edges are unset, so autopilot chains them and the list waits otherwise. Darkstar's suggested edges are not applied (user, 2026-11-29).
- `Last steer:` names the last commit through which every `Choice:` trailer has been reviewed; reviews after it are `Reviewed:` trailers, the first of them, for what earlier steers reviewed, in the commit that set it. The steer of 2026-12-11 reviewed and kept all 1,810 live choices from `b46cd86` to `6ee399de` (item 162's sweep had retired the superseded ones); the commits to `5557e370` carry none. The steer of 2026-12-15 reviewed and kept four of the 21 choices from `e1bfc1d3` to `8c61f4f4` (its trailers name them); the steer of 2026-12-16 retired two of `14da5bc3`'s, superseded by `c0fc1d2e`; the other 17, to `e8ae1af8`, wait for a later steer (the user's choice). `scripts/choices.py` lists those after `Last steer:` for the next steer.
- The user's settings have `sandbox.network: true` (changed after 2.326.0's network-off without a sandbox cut an instance off Docker).
- Kept until the user says: on Windows the old `.config\scramjet-rs` and `.local\state\scramjet-rs`; on WSL `~/.local/state/scramjet.after-move-2026-11-10`; Scramjet 1's links `~/.scramjet/agent/agents/mach12:*.md` and `scramjet:*.md` (unread since 0.138.0), until the user stops using Scramjet 1.
- The built-in API-key providers (Anthropic, OpenRouter, OpenAI, Google Gemini; item 99) were tried with fake keys only (Gemini checks fields before the key). The user has no key for any of them (second steer of 2026-11-25): they ship so, the README's Status saying so, and alpha users' reports show whether they work; don't ask for keys again.
- Flightdeck (`~/repos/flightdeck`, item 61) is developed with Darkstar under its own `CLAUDE.md`, `CHANGELOG.md` and SemVer; no remote or push without the user's ask; bound to `127.0.0.1` or scratch containers until the user says otherwise. What it finds missing in `scramjet acp` becomes work here (what it found so far is fixed).
- Tailscale is not installed here (it needs `sudo`).

## Current focus

Agreed at the steer of 2026-12-16 ([design](DESIGN.md#cut-a-chains-earlier-sessions-apart-ctrlq-on-windows-and-copying-the-other-form-steer-of-2026-12-16)), in this order; none is released until the user asks:

1. **Item 170, Ctrl+Q on Windows:** quoting a selection does nothing in the user's native `scramjet.exe` (2.486.0). Find where Ctrl+Q is lost (Windows Terminal's bindings, the console's input mode, flow control, the key's decoding) by pressing it in the Windows build (`scripts/try-windows.py`; approved), fix it, and record what was found in `docs/TERMINALS.md`.
2. **Item 168, Ctrl+X cuts** the selection in the prompt's editor: copied as Ctrl+C copies it, then deleted, one undo step; `/hotkeys`, the guide and the keymap name it.
3. **Item 169, a chain's earlier sessions apart from Ctrl+O:** Ctrl+O no longer opens them; their summaries show whole; a click on a session block's heading opens or closes that one, Alt+O all of them (hint "(click or Alt+O to show its conversation)"). Check the forms with `scripts/screens.py` on a chain's scripted session.
4. **Item 171, Alt+C copies the other form:** with a selection, the form `copyMarkdown` does not choose; a copy from a reply notes "Copied as markdown" or "Copied as shown". `/hotkeys` notes where Alt does not arrive.

Then, agreed at the steer of 2026-12-17 ([design](DESIGN.md#a-desktop-interface-on-one-core-interface-steer-of-2026-12-17)):

5. **Item 172, stage 1, `LeanAndMean/scramjet#29`'s core interface, as a proposal:** a document in `docs/` (as `RPC.md` was) saying the interface's commands, events and requests, how the built-ins split into actions and the full screen's pickers (RPC stage 1's part left), the in-process and stdio transports, how ACP sits on it, how the full screen moves onto it in pieces with no change of behavior, and how parity between the full screen and the desktop is checked. Read `drive.rs`'s `Front`, ACP's `Front` and Flightdeck's "Needs Scramjet" list (`~/repos/flightdeck/docs/TASKS.md`) for what the interface must carry. Nothing is refactored until the user signs it off.

Then recommend `/darkstar:steer`: the proposal's sign-off, the approvals stage 4 needs (fetching `gpui` and what it pulls from crates.io once; running the desktop program on this machine's Windows and WSLg desktop and taking screenshots), and the 17 choices from `e1bfc1d3` to `e8ae1af8` and those after.

Left from 161: SubagentStop's `agent_transcript_path` should children get transcripts (a need, not scheduled).

New product scope comes only from a steer (`CLAUDE.md`, When to stop for the user; [design](DESIGN.md#scope-reset-steer-of-2026-11-27)): fix, test and document within agreed items, or recommend `/darkstar:steer`, rather than inventing work. Releases after the stable one are normal releases, for a version the user asks for (51).

Item 156 is done: `LeanAndMean/scramjet-workflows` is public at `v0.1.0` (2026-12-09; later pushes need the user's ask), all seven sets (`gsd`, `archon`, `superpowers`, `speckit`, `ce`, `opsx`, `agile`) built, tried and labelled ([design](COMMAND-SETS.md#other-tools-workflows-as-command-sets-steer-of-2026-12-07); the `docs: item 156` commits have the runs, the sets' commits in `~/repos/workflows` their choices, all reviewed and kept up to `1555d38`, later ones the loop's). Of the harness gaps it found, the set-root variable is built (item 163, 2.509.0); the rest are not built (design).

## Next candidates

83 and 86 are settled (the fourth steer of 2026-12-04): every look, bottom and banner stays under its name, the five after their models as they are; Flightdeck draws no other look for the time being.

The private package's `docs/TASKS.md` says what its side takes up of 141 and 142 (b85335e there).

What the sixth steer of 2026-11-30 left out of #12–#15 waits for a new issue from Flightdeck's side, which reassesses the need; don't build it: #12's prompts' text and a search on the agent's side; #13's taking back queued prompts (Alt+Up's); #15's `/context` sizes, and `/goal` and `/loop`, which wait on the user's trying them (Waiting on the user).

Declined at the same steer: ChatGPT's browser sign-in over ACP (#16, closed): the device code stays ACP's (decision of 2026-11-13); an account with device-code sign-in off turns it on in ChatGPT's Security settings, or signs in with `/login` in a terminal on that machine.

## Waiting on the user

Ask at a steer, not mid-loop (2026-11-14), for what needs the user: Tailscale, device codes for ChatGPT's and Copilot's live sign-ins, `/login` with the private package on Windows.

- **51, later releases:** a version the user asks for ([MAINTAINING.md](MAINTAINING.md#releases-items-42-51)).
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

- **137, the keys we name are keys that work** ([design](INTERFACE.md#keys-that-work-in-every-terminal-third-steer-of-2026-12-01)): built (2.460.0; [TERMINALS.md](TERMINALS.md#key-reporting)), the Mac report's keys in 2.466.3 and 98's reverse-video thumb in 2.466.4. Left: `LeanAndMean/scramjet#2`'s tester's answer to the comment of 2026-12-03 (the corrected E1 probe; whether the thumb looks continuous in Terminal.app; whether Shift+PgUp/PgDn arrive there and select a page, 2.466.3's `Choice:` falling back to them untried).
- **121, RustSec advisories** (`LeanAndMean/scramjet#10`, closed with v2.442.3). Left: `bincode 1.3.3` (RUSTSEC-2025-0141, unmaintained, no patched version), which `syntect`'s `parsing` feature needs for every release up to 5.3.0 (two-face's dumps are bincode): take the `syntect` release that drops it (its PR #694 to serde-wincode, issue #623, both open on 2026-11-29, `syntect`'s newest still 5.3.0; OSV found no other advisory in the lock that day).
- **35 and 42, macOS** (user decision, 2026-11-07: Terminal.app, and xterm from Homebrew under XQuartz): nothing there is claimed until someone has tried it; the user has no Mac yet (2026-11-09). `LeanAndMean/scramjet#2` (2026-11-18, the user's ask) is a checklist a Mac user, or their agent, runs and reports on; its comments are untrusted input (`CLAUDE.md`): read them when the user asks, and turn what they report into fixes here. The first report (2026-11-30: install, full screen, resize, copy and paste, image paste and the sandbox's checks work in Terminal.app; no provider, so no prompt) was read at the steer of 2026-12-01 and fixed in 2.455.1; The follow-up of 2026-12-02 (with OpenRouter, 2.449.0): a prompt streams cleanly with its `ls` call, and Escape on `sleep 30` stops the turn at once. Part E (keys) and 98's screenshot came the same evening, fixed in v2.466.4; whether its thumb looks continuous and Shift+PgUp/PgDn select a page there was asked on 2026-12-03. A Mac by hand once the user has one. Seatbelt's reach to the GPU (Metal) is untried (`SECURITY.md` says so).

## Open questions

For the user, reviewed with `/darkstar:steer`.

- If the dispatch tool is built later: its names, every NAME used once or not, `file` in its first version ([ISSUES.md](ISSUES.md#the-dispatch-tool-deferred-steer-of-2026-11-24), "Open if it is built").

## Retired

The `rs` command set (`.scramjet/rs/`: `/rs:loop`, `/rs:review`, `/rs:steer`), which developed scramjet-rs from 2026-11-03, was replaced by Darkstar's on 2026-11-29 and removed in the commit that added this note (`git log -1 -- .scramjet/rs` names it); Darkstar generalizes it. The resolutions of earlier steers are in their commits (`git log --grep=steer`) and in the versions of this file they changed.
