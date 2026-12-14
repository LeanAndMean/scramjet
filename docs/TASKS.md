# Tasks

Pending work only. Git history records what was done, and `CHANGELOG.md` what each version holds. The gaps built items left for a need are in [ISSUES.md](ISSUES.md#gaps-waiting-for-a-need); what keeps the guides, tests and platforms true, and how to reach them, is in [MAINTAINING.md](MAINTAINING.md). Item numbers are those the commits and earlier versions of this file use.

Last steer: 5557e370

## Current state (2026-12-11)

- The latest release is `v2.509.0` (2026-12-11, at the user's ask after that day's steer: 2.490.0–2.509.0, items 160–164: MCP sign-in, hooks, `${CLAUDE_PLUGIN_ROOT}`; `LeanAndMean/scramjet#21`–`#24` and `#27` commented on and closed with it; `#25`, `#26` and `#28` agreed at the steer of 2026-12-14 as items 165, 166 and 167), after `v2.489.0` (2026-12-10: items 158 and 159), after `v2.487.0` (2026-12-09: item 157, orbit the default animation), `v2.486.0` (2026-12-07: 2.472.0–2.486.0, items 146–155), `v2.471.0` (2026-12-04: items 143–145; `LeanAndMean/scramjet#20` commented on and closed with it), `v2.468.1` and `v2.449.0`, the first stable one. Mach 12 is at `v0.3.0`. Every agreed item up to 164 is built and released; the user tried 164's paste flow on the remote server at the steer of 2026-12-14 (`scramjet mcp login --no-browser`, the pasted address, `/mcp` and a tool call all worked). #20 says 46 tests fail on an unmodified `main` on macOS: untrusted, unchecked; ask #2's tester rather than chase it without a Mac. Earlier rehearsals were held up by the Ubuntu archive timing out in the glibc 2.31 and MinGW images and by macOS runners not acquired, both passing on a rerun; GitHub's degraded Actions delayed v2.468.1's tag run by about 20 minutes. On WSL the user's `scramjet` is `~/.cargo/bin/scramjet` (2.509.0 on 2026-12-11, through `update self`); Scramjet 1 stays at its nvm path. The user's Windows `scramjet` is 2.290.0 (2026-11-23).
- Development runs on Darkstar since 2026-11-29. The user's settings load `~/repos/darkstar` (v0.3.0), `~/repos/mach12` and `sets/scramjet` from their working trees, so an edit there changes this project's development at once. `.scramjet/autonomy.yaml`, untracked since the steer of 2026-12-01 (its `darkstar` edges showed "4 problems" in every clone, `LeanAndMean/scramjet#2`), pauses develop → steer and steer → develop, also under `/autopilot on`; `/settings` → Next steps rewrites it (an edge reset there once dropped the steer → develop pause); the other edges are unset, so autopilot chains them and the list waits otherwise. Darkstar's suggested edges are not applied (user, 2026-11-29).
- `Last steer:` names the last commit through which every `Choice:` trailer has been reviewed; reviews after it are `Reviewed:` trailers, the first of them, for what earlier steers reviewed, in the commit that set it. The steer of 2026-12-11 reviewed and kept all 1,810 live choices from `b46cd86` to `6ee399de` (item 162's sweep had retired the superseded ones); the commits to `5557e370` carry none. `scripts/choices.py` lists those after `Last steer:` for the next steer.
- The user's settings have `sandbox.network: true` (changed after 2.326.0's network-off without a sandbox cut an instance off Docker).
- Kept until the user says: on Windows the old `.config\scramjet-rs` and `.local\state\scramjet-rs`; on WSL `~/.local/state/scramjet.after-move-2026-11-10`; Scramjet 1's links `~/.scramjet/agent/agents/mach12:*.md` and `scramjet:*.md` (unread since 0.138.0), until the user stops using Scramjet 1.
- The built-in API-key providers (Anthropic, OpenRouter, OpenAI, Google Gemini; item 99) were tried with fake keys only (Gemini checks fields before the key). The user has no key for any of them (second steer of 2026-11-25): they ship so, the README's Status saying so, and alpha users' reports show whether they work; don't ask for keys again.
- Flightdeck (`~/repos/flightdeck`, item 61) is developed with Darkstar under its own `CLAUDE.md`, `CHANGELOG.md` and SemVer; no remote or push without the user's ask; bound to `127.0.0.1` or scratch containers until the user says otherwise. What it finds missing in `scramjet acp` becomes work here (what it found so far is fixed).
- Tailscale is not installed here (it needs `sudo`).

## Current focus

Agreed at the steer of 2026-12-14, in this order ([design](DESIGN.md#sign-in-pages-over-ssh-the-sandbox-on-diskless-machines-and-site-packages-steer-of-2026-12-14)); items 160–164 are built and released (`v2.509.0`; their commits hold them):

1. **Item 165, sign-in pages over SSH** (`LeanAndMean/scramjet#25`): in a remote session (`clipboard::remote()`, `src/agent_cli/clipboard.rs`), the dialogs in `src/agent_cli/login.rs` (the package's `Said::Open`, ChatGPT's browser login, the full screen's `/mcp login`, the device code's copy) copy through OSC 52 written through the screen (`clipboard::copy(_, true)`, as a mouse selection's), skip `open_in_browser`, say e.g. "Open this page in your browser (copied):", and show the page as an OSC 8 hyperlink. `scramjet mcp login --no-browser` already says no browser opened. Verify with scripted screens and, by hand, over `ssh` to the remote server (CLAUDE.md, Authorization).
2. **Item 166, the sandbox where `/` is the initial ramfs** (`LeanAndMean/scramjet#26`): first the warning (bwrap's `pivot_root: Invalid argument`, or bwrap missing) names `sandbox.launcher`, and `docs/guide/configuration.md` gives the issue's launcher recipe (user and mount namespace, `/` rbound and moved over itself, chroot, `setpriv` dropping capabilities, then bwrap); then Scramjet does it itself when `findmnt`'s `/` is `rootfs` and no launcher is set. The built-in path gets a `/darkstar:review` and is tried on the remote server's login node and in an interactive job (this machine's `/` is no ramfs). The issue's script was tested with bubblewrap 0.6.3 on RHEL 9.
3. **Item 167, packages a site offers** (`LeanAndMean/scramjet#28`): `SCRAMJET_PACKAGES`, directories separated as in `PATH`, each read as an installed local package (`local_packages` in `src/agent_cli/settings.rs`) with its programs in place, as an unpacked archive's (nothing downloaded, no `gh`); a directory that cannot be read is a warning; a package the user installed under the same name wins; `scramjet update` and `scramjet remove` leave them alone (`remove` saying the site's environment brings it); `scramjet list` and `/settings` mark them "(site)"; a new `disabledPackages` setting, by name, turns one off. No system settings layer.

Left from 161: SubagentStop's `agent_transcript_path` should children get transcripts (a need, not scheduled).

New product scope comes only from a steer (`CLAUDE.md`, When to stop for the user; [design](DESIGN.md#scope-reset-steer-of-2026-11-27)): fix, test and document within agreed items, or recommend `/darkstar:steer`, rather than inventing work. Releases after the stable one are normal releases, for a version the user asks for (51).

Item 156 is done: `LeanAndMean/scramjet-workflows` is public at `v0.1.0` (2026-12-09; later pushes need the user's ask), all seven sets (`gsd`, `archon`, `superpowers`, `speckit`, `ce`, `opsx`, `agile`) built, tried and labelled ([design](COMMAND-SETS.md#other-tools-workflows-as-command-sets-steer-of-2026-12-07); the `docs: item 156` commits have the runs, the sets' commits in `~/repos/workflows` their choices, all reviewed and kept up to `1555d38`, later ones the loop's). Of the harness gaps it found, the set-root variable is built (item 163, 2.509.0); the rest are not built (design).

## Next candidates

83 and 86 are settled (the fourth steer of 2026-12-04): every look, bottom and banner stays under its name, the five after their models as they are; Flightdeck draws no other look for the time being. 87 of 2.472.0–2.484.0's 101 `Choice:` trailers wait for a later steer (the sixth steer of 2026-12-04 reviewed 10, the steer of 2026-12-05 four of 2.483.0's and 2.484.0's), with the older ones; 2.485.0's three, 2.486.0's one and 2.487.0's two were reviewed at the third steer of 2026-12-09; 2.488.0's four wait.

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
