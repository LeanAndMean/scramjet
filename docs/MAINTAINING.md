# Maintaining

What keeps the guides, tests and fixtures true, and how releases, other platforms and tools are reached from this machine. Read the section a change touches. Moved out of [TASKS.md](TASKS.md) on 2026-11-29, so that it holds pending work only; [ISSUES.md](ISSUES.md) holds the known issues and the gaps that wait for a need. Item numbers are those the commits name.

## Guides and what they promise (item 99)

- The guides are in `docs/guide/` (getting started, troubleshooting, install's files and uninstalling, privacy, `SECURITY.md`, concepts with its tutorial set `ship`, compatibility), each followed once as a new user (2.340.0–2.342.3). Keep true: the privacy note and `SECURITY.md` when a request, a reach or a store changes; concepts' four `ship` files linting clean and its claims (project-agent approval, the list's keys, `chain`).
- The compatibility promise is kept by `tests/compatibility/2.335`, read by `the_files_of_earlier_versions_are_read_as_they_were` (`tests/agent_cli.rs`) and the `earlier_versions_*` unit tests (`settings.rs`, `keymap.rs`, `autonomy.rs`, `providers.rs`): a change to one of those formats adds `tests/compatibility/VERSION` with the new form and keeps the old; a fixture's settings and `models.json` keys must each be one the reader takes (those tests give each a wrong type and expect a warning). Not in a fixture: a package's themes, `release`, `providersCommand`.
- Troubleshooting's AppArmor profile (the `text` block after `/etc/apparmor.d/bwrap`) is loaded by `release.yml`'s Linux jobs on Ubuntu 24.04: keep that block's form, or change the step with it.
- A key added to the settings reader goes in `KEYS` (`src/agent_cli/settings.rs`) too.
- Follow a guide again when a step's keys or screens change. Hints: Linux sandbox scenarios need `TMPDIR` outside `/tmp` and a `project`; `scripts/screens.py` always passes `--model` (try `defaultModel` with `-p` in a scratch config); `screens.serve` sends no `total_tokens` unless given a total, and without it ACP sends no `usage_update`.
- Kept true by tests: the short `--help` and `--help-all` (`HELP_ALL`, `src/agent_cli/args.rs`; `the_short_help_names_each_option_the_full_one_describes` makes a new option go in both); the settings reference `docs/guide/settings.md` (`the_settings_reference_lists_what_is_read`, `src/agent_cli/settings.rs`: each key its tables list must be warned of when mistyped, each literal of the reader, `apply`, `apply_sandbox`, `apply_subagents`, `apply_retry`, `mcp_server`, `LAYOUT_KEYS`, and each enum's names in its code; a new key read elsewhere in that file needs its function added there).

## Tests, screens and counts

- The `scramjet` set (item 47) is in `sets/scramjet`, built into the program (`src/agent/builtin.rs`; a release writes it under `~/.local/share/scramjet/builtin/`; an installed set named `scramjet` replaces it). A file added to `sets/scramjet` must be added to `builtin::SET` (a test says so); each new skill also adds a `/skill:` command, which changes counts in `tests/agent_editor_pty.py` (the `/` list, `/settings`' Installed row, the banner's wrapped `[Skills]`).
- `tests/agent_editor_pty.py` pins `panels` and `pi` (`PINNED`) for the journeys written against them; `defaults_shown` checks a fresh setup (item 86).
- In a sandboxed session `protected_names_reached_in_other_case_are_found_on_a_drive_that_ignores_case` needs `/mnt/c/Users/Public` writable: grant it with `request_permissions` when it must run.
- ACP (item 38): rerun ACP's TCK (`scripts/try-acp-tck.py`, v0.2.0 passes) after changing `acp.rs`, and with a newer TCK tag. What works in Zed and PyCharm, and how, is in [RPC.md](RPC.md) section 13.
- Wayland's clipboard (item 19): its test runs when `SCRAMJET_RS_TEST_WAYLAND` names a scratch compositor's socket (headless sway 1.9 and 1.12 in Docker), never a desktop's (one clipboard per seat).
- A full disk (item 29): verify with a full tmpfs (`unshare -r -m`, `mount -t tmpfs -o size=256k`, filled with `dd`) as `XDG_STATE_HOME`, on the release build, through `scripts/screens.py --binary` a wrapper.
- The looks and bottoms (items 83, 86): the list of signals is in [THEMES.md](THEMES.md); `uv run scripts/gallery.py OUTDIR` captures `scripts/screens/signals.json` in every look under `scramjet-dark`, `scramjet-light`, `pi-light` and `terminal-colors` (about a minute; `--looks` picks some, `OUTDIR/index.html` shows them); `--scenario scripts/screens/bottom.json --looks panels --bottoms all` captures the bottoms in each theme kind. A new bottom is added to `BOTTOMS` in `scripts/gallery.py`, keeping what THEMES.md lists as never dropped.
- To compare a display with Scramjet's: `scripts/screens.py --binary "$(which scramjet)"` once it also writes Scramjet's `models.json` (each provider with an `apiKey`) and `settings.json` into `SCRAMJET_CODING_AGENT_DIR` and passes `--model screens/MODEL`.

## Dependencies and advisories

- `cargo audit` is not installed; OSV's `querybatch` over `Cargo.lock`'s registry crates checks the lock instead (item 121).

## Releases (items 42, 51)

- A GitHub release only for a version the user asks for; its notes are the `CHANGELOG.md` sections since the release before (`scripts/release-notes.sh`). Built: `scramjet update self`, `scripts/package.sh`, `.github/workflows/release.yml` (a tag `vX.Y.Z` publishes, by hand it rehearses), `scripts/build-linux.sh` (glibc 2.31 at most), `scripts/smoke.py`; Linux x86_64 and aarch64 (only the Pi shows its 16 KB-page kernel), macOS arm64 and x86_64, Windows x86_64.
- Before each release, check `.github/workflows/release.yml`'s pinned actions for updates (`gh api repos/OWNER/ACTION/releases/latest`; `dtolnay/rust-toolchain` has no releases: its `stable` branch's head, `gh api repos/dtolnay/rust-toolchain/commits/stable`), and pin a newer one to its full commit SHA with its version as a comment (item 132; no Dependabot, as no workflow runs on pull requests).
- Rehearse with `-f windows-tests=true` before each release, as the unit tests run on Windows nowhere else.
- Just before tagging, read `git log` and `docs/TASKS.md` again: a steer in another session can change what the release holds while a rehearsal runs (v2.466.4 went out without the item that 2026-12-03's third steer put in it). The `commit-msg` hook refuses a closing keyword before an issue number, as pushing `main` would close the issue.
- A release is tagged `vX.Y.Z` on `main` and pushed to `public` only, never to `origin` (`CLAUDE.md`). Run `scripts/private-terms.py --history` just before each push: it fails on three old commits already public, be3304e, 5dd5a70 and 7a1a5b0, a test's provider name that was the remote server's, left as they are (user, steer of 2026-11-23), so check that the commits after `public/main` and the tree (`--tree`) hold none.
- `gh run view RUN -R LeanAndMean/scramjet --log-failed` reads a failed run (logs only once the whole run ends); if a tag's run fails on a flake, rerun its failed jobs (`gh run rerun RUN --failed`) rather than moving the tag.
- Once a release is published, comment on and close the issues it fixes (`CLAUDE.md`).
- The README's Status section, which `scripts/release-notes.sh` puts at the top of each release's notes, says what each platform has seen and how to report; keep it true as platforms get tried (its links are absolute, for the notes).
- `install.sh` and `install.ps1` reach users from the public `main`. On the user's Windows, run `install.ps1` without `SCRAMJET_NO_MODIFY_PATH` only with their go-ahead (it changes their user `Path`).

## Other platforms

- **macOS (item 35):** `scripts/check-macos.sh` runs Clippy for both Apple targets after code under a `cfg` for macOS or Unix changes. What to try on a Mac (Seatbelt's policy and reach through `scripts/try-sandbox.py`, offline without a sandbox, the hidden-directory listing, clipboard images through `osascript`, `pbcopy`/`pbpaste`, keys, mouse, colors) and what each check expects is in item 35 of `git show bf481318:docs/TASKS.md`; keep `LeanAndMean/scramjet#2`'s checklist true as these change. CI on GitHub's macOS runners runs with each release.
- **Windows (item 36):** `scripts/check-windows.sh` runs after code for Windows, Unix or `src/os.rs` changes. Platform code is in `src/os.rs` and `src/agent_cli/console.rs`. Tools: `scripts/build-windows.sh` (MinGW in Docker), `scripts/try-windows.py` with `scripts/try-windows*.json` (`scripts/try-windows-shells*.json` play the `powershell` and `cmd` tools), `scripts/test-windows.sh [FILTER]`. Subagents' shells run at Windows' low integrity level (`os::low_integrity`); `--sandbox` is refused. Where the user's `.exe` and `models.json` are: item 36 of `git show bf481318:docs/TASKS.md`; running the tests on this machine's Windows: item 51 of `git show bfbbe45e:docs/TASKS.md`; driving this machine's Windows git, gh and uv from WSL: item 44 of `git show bf481318:docs/TASKS.md`; PowerShell 7's run here: item 49 of `git show bf481318:docs/TASKS.md`.
- **Local models (item 59):** the reference model is Qwen 3.8 27B on Ollama (`qwen3.8:27b`, 17 GB, both GPUs; 2026-11-12); each other model needs the user's approval, and vLLM has none here now. Where the runtimes and models are here and how to start them: item 59 of `git show bfbbe45e:docs/TASKS.md`. Stop a runtime the loop started once done, and unload the model.

## Flightdeck (item 61)

- `~/repos/flightdeck`'s `scripts/try.py browser` plays a journey in headless Chromium (`FLIGHTDECK_CHROMIUM=~/.cache/ms-playwright/chromium-1234/chrome-linux64/chrome`). What Flightdeck finds missing in `scramjet acp` is under "Needs Scramjet" in its `docs/TASKS.md`; its `docs/DESIGN.md` holds its decisions and threat model.
