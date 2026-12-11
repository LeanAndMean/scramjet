# Choices awaiting review

The digest item 162 prepared for the next `/darkstar:steer`: the `Choice:` trailers since `Last steer:` (`b46cd86`) that no `Reviewed:` trailer covers, 1,805 on 2026-12-11, grouped by area, the most consequential areas and choices first. Choices that are gone, were decided by a later steer or concern a state that no longer exists have been retired; every one here is still in the product, though some only partly (marked *partly changed*).

`python3 scripts/choices.py` lists them all by area (`--counts`, `--area WORD`); `--trailers OUTCOME` prints a `Reviewed:` trailer for each listed choice, so an area or a cluster the user keeps as it is can be recorded in one docs-only commit. A choice the user wants changed becomes a task. Remove this file once the steer has gone through it.

Each entry: the commit, the choice and its alternative, and why it matters.

## 1. Sandbox, approvals and credentials (148)

- `3302beae` In workspace-write `.scramjet` and `.agents` stay read-only besides `.git`, as Codex keeps `.codex`; a sandbox that stops working later makes commands fail rather than run unconfined; `off` is accepted beside `danger-full-access`. Every sandboxed turn meets this.
- `5c1adc31`, `be882f0f` All of `.claude` is writable in the sandbox, though Claude Code's skills, commands and hooks load from it when turned on; the alternative keeps it read-only while they are on. An agent can rewrite what loads next time.
- `3880d4f8` `.git` is writable but its hooks and config (the user's decision of 2026-11-27); submodules' Git directories under `.git/modules` are not protected. The alternative finds their hooks too.
- `47e16c30` `request_permissions`' selector has Allow first and preselected; the alternative is Deny first.
- `54c30cae` "Always for this project" becomes a project `allowWrite` row (so Ctrl+S can take it into every project's default), written when the turn ends: a session killed mid-turn loses it.
- `b7c717e7` `/sandbox off` turns the sandbox off for the session without asking; the alternative refuses turning it off while working.
- `15ab0781` Every `/sandbox` change is remembered for the project (mode, network, removals); only `/add-dir` and `/sandbox add` last the session alone.
- `67fe420b`, `be0a8ce8` `sandbox.network false` and the read limit hold without a sandbox too, and commands fail where they cannot be enforced; on Windows turning the network off is refused.
- `110fc479`, `ca6ed8af` The project-only reach takes Claude Code's `blockReadsOutsideWorkingDirectories`, with a `"minimal"` value of Scramjet's own; macOS also hides `/Users` and `/Volumes`; `~/AGENTS.md` and `~/CLAUDE.md` still load.
- `5ae8d883` Every tool and `!` command runs without the terminal, so `ssh` and `sudo` prompts fail at once rather than hang; subagents keep their hidden stores and no network.
- `aa4ecbcd`, `3b1cda96` On Linux each agent and subagent run has a private `/tmp` kept between its commands, unseen by the file tools; macOS's is shared. Models meet the difference.
- `61b2fbc6`, `8348a6e7`, `df47c58d` Publishing is GitHub only; in `-p` or piped input its approval is asked on stdin (empty line cancels), where Scramjet 1 refused; a project's own set cannot approve its own publications.

Clusters to accept together: macOS Seatbelt details (`3b1cda96`, `0e6b3e2c`, `f3b0931d`; ~9); Windows confinement (`f2d91e0b`, `ebd5e17e`; ~6); `/sandbox` and `/settings` screen wording, marks and keys (`86438809`, `dee54b94`, `cb5eeaef`, `ab31a6f7`, `4c6f1640`, `61a46cf8`; ~20); the approval dialog's look (`db2e6ed6`; 4); tmux and `/tmp` plumbing (`a623f1c3`, `f153e5ee`, `3184868d`, `0e828160`, `30acd76b`; ~6); credential-store hiding and redaction (`b2c5777d`, `fc4999d7`, `a9f4f561`, `1c9f4d5e`, `994d6b48`, `69fc0d7c`; ~12); grant edge cases (`1d3de5d8`, `84bb3ab1`, `f730e644`, `1d2a10cd`, `67ccc412`, `4e1f9a78`, `0eac2086`, `3ace6d3c`; ~20). Partly changed: `6275a5d3`'s grants (now `allowWrite` rows), `86438809`'s list (one screen since `ab31a6f7`), `3302beae`'s footer mark (Sandbox rows in `/settings` since).

## 2. Claude Code compatibility and command-line options (145)

- `d468bb68` All of Claude Code's files (instructions, skills, commands, agents, plugins, memory, settings keys) are off until turned on, under one `claudeCode` setting; the alternative loads them by default. Decides whether a Claude Code user's setup works at once.
- `7f422cba` A Claude Code command's `` !`cmd` `` lines run without asking unless `--ask`, whatever its `allowed-tools`; Claude Code asks for commands it does not allow.
- `c76e1825` An `@import` in a project's CLAUDE.md that points outside the project is read without asking (credential stores still hidden); Claude Code asks once per project.
- `6b797590` `--bare` keeps the configured sets, skills and MCP servers, where Claude Code's drops nearly all configuration; `--ephemeral` still saves renewed tokens.
- `c5f1a40e` `/branch` is accepted for `/clone`; `/fork` and `/import` keep Scramjet 1's meanings, which differ from Claude Code's and Codex's; `/rewind` is not accepted for `/tree`.
- `ba93b137` Claude Code's `model` setting is matched by pattern (`opusplan` as `opus`) and saved as provider/id, which Claude Code cannot read back; the project's last model wins over it.
- `4aff6d5c`, `77b77a4b` `--output-format json` and `stream-json` leave out several of Claude Code's fields; stream-json needs no `--verbose`. Scripts written for Claude Code may break.
- `60629148` A helper marked `user-invocable: false` still runs when typed in full; Claude Code refuses it.
- `a5ac115f`, `c107382f` `--api-key` goes only to the starting model's provider, without refusing a remote `http://` server.
- `0bdf3b91` `--no-session` keeps sessions in a private temporary directory removed at exit and refuses `-c`, `-r` and `--session`.

Clusters: output-format and `--max-turns` fields (`c3f54c1e`, `4aff6d5c`, `77b77a4b`; ~15); plugin, command and agent naming and warnings (`b35ec583`, `ae4fe68a`, `23edefd4`, `c98f4ded`, `30027bb9`, `935fc4b5`, `7082305b`; ~15); settings keys (`ff016ca9`, `83ee673c`, `553d1421`; ~10); the order of instructions, rules, skills and memory (`d1eb5a79`, `d3f6e1f5`, `7a1a0b76`, `03423baa`, `bf481318`; ~12); Scramjet 1's options carried over (`164b7711`, `e6dedd40`, `e8b014d1`, `10533f0c`; ~12); help text and wording (`3f55b2dd`, `3fa3e88e`, `b544acb6`, `72241d74`, `81320a3e`; ~15); the classic look (`6f4e4221`; 11). Partly changed: `be882f0f`, `bf481318`, `d1eb5a79`, `c76e1825`, `d3f6e1f5`, `23edefd4` were made when Claude Code's files loaded by default (off since `d468bb68`).

## 3. MCP (48)

- `8418962e` Tools reached through `mcp_search` and `mcp_call`; servers configured in Scramjet's `settings.json` in Claude Code's entry format, `.mcp.json` and Claude Code's or Codex's files not read; servers run outside any sandbox with the whole environment, unattended turns too; no time limit on a call.
- `87a656c7` A server's tools are offered directly (`mcp__SERVER__TOOL`) when they fit in 2% of the window (Claude Code searches past 10%); a model with no known window gets none directly.
- `7497515d` The older `"type": "sse"` transport is refused.
- `af7670dd` Sign-in tokens kept in `auth.json`, tied to their URL; logout does not revoke them; each sign-in registers a new client; an `http://` authorization server is refused unless on this machine.
- `830a3cfd` `disabledMcpServers` is one global list; Claude Code keeps one per project.
- `1790cd2d` A server that failed to start is tried again at its next use, a minute or more later (up to 30 s per use).
- `ab258d43`, `6c3c0a4c` A bad `--mcp-config` stops the run; a bad `SCRAMJET_MCP_CONFIG` only warns.
- `7e41ac51` On Windows, launchers are found on PATH only, not the current directory first as `cmd.exe` would.

Clusters: `/mcp` subcommands and completion (`cc1df160`, `fa7c0bc3`; ~3); search scoring, stderr and the startup wait (~4); shutdown, arguments before approval (`4dc8bbda`, `ea3bca0d`; ~3); unset variables (`4d416c9a`; 2); sign-in's smaller points (~4). Partly changed: `e0bf500c` (stdio servers no longer sandboxed since `e5cfdb7c`; HTTP ones still not limited by the network setting).

## 4. Hooks (77)

- `ecf63ca1` Hooks in `~/.claude/settings.json` run without asking behind the Claude Code toggle; project files need approval; `disableAllHooks` drops only its own file's hooks, unlike Claude Code.
- `55abbad4` One approval covers all of a project's hook files; it hashes the hook files, not the scripts they call, so a changed script runs unasked; approval only in the full screen.
- `a052a509` Scramjet's own harness tools (`handoff`, `create_pr`, …) run no hooks; under `--ask` Scramjet's question comes before PreToolUse; `if` rules run the hook when in doubt; output not capped at Claude Code's 10,000 characters.
- `e94dac21` What a hook tells the model is appended to the call's result, not sent as a message of its own as Claude Code does.
- `ab9347bd` SessionStart runs at the first prompt, not at program start, so a session never prompted runs neither SessionStart nor SessionEnd.
- `d8441235` Notification hooks fire on the full screen only; every wait for the user counts as `permission_prompt`.
- `640d8c0f` `/hooks` is a flat list and Enter opens the defining file (Approve first for an unapproved project hook); Claude Code's is read-only menus.
- `3e78275f` Claude Code plugins' `CLAUDE_PLUGIN_DATA` is Claude Code's own directory, shared.

Clusters: wording and placement after Claude Code's reference (`8cd194ab`, `b23d4f90`, `fd153103`, `77de4344`; ~18); fields left out or fixed (`a99d4e3d`, `489763f7`; ~10); output and display (`14eed084`, `f5b570b4`, `7a93873b`, `34c7e442`; ~9); `/hooks` details (~5).

## 5. Providers, models, sign-in and requests (214)

- `966c7e48` Anthropic and OpenRouter are not set up from `ANTHROPIC_API_KEY` or `OPENROUTER_API_KEY` alone (unlike Scramjet 1), since such a variable may be another program's; typing the variable's name in `/login` uses it.
- `e89fab7d`, `5024a735`, `729f80c8` 10 retries (Claude Code's count) from a 2 s base, about 2.7 minutes, ±10% jitter, rather than Scramjet's 3.
- `df2d973f`, `28682b7d`, `17b5189c` A Retry-After wait is shared per endpoint and model across processes; held requests start 250 ms apart.
- `5dd5a701` A model's missing window, output limit or price stays unknown rather than Scramjet's defaults (128,000, 16,384, free).
- `8f10760c` Models are named provider/id; a bare id takes the first provider's, where Scramjet refused an id several providers offer.
- `73e9f01b`, `b812c877` TLS trusts the system's store, not a bundled set; `HTTPS_PROXY` takes `http://` proxies only; servers on this machine never go through one.
- `7752c75a` A login's token may also go to a server on this machine (a local proxy); a package can never widen where a saved key goes.
- `c2f7b5d1` A key typed in `/login` shows in plain view, as in Scramjet 1; the alternative masks it.
- `eca80e4c`, `e05ab8a5`, `05dcb18d` Copilot lists only its own picker's models; subagent and summary requests are marked agent-initiated, as VS Code marks them (premium-request billing).
- `69fa03b3` ChatGPT (Codex) gets the larger window; "ultra" effort not offered; a usage limit is not retried.
- `a8e88376`, `7c58afe0` OpenAI and Gemini models described by models.dev; an OpenAI model it lacks is not offered; Gemini through its OpenAI-compatible route, its thinking not shown.
- `c8367735` The fallback cut of an overflowing request applies to every provider, not local runtimes alone.

Clusters: local runtimes' detection, windows and levels (`92028d58` through `581cbbab`, `0327bdcf`, `098e134a`, `bb8a95dc`; ~35); screen choices filed here (`e6fd5cb0`, `1b64b62c`, `f08c99ef`, `1e4c8f87`, `153c661f`, `e8ae57e2`, `0f565bc9`, `3bb594f3`; ~40, best reviewed with section 15); `/model` and `/scoped-models` (`1996c662`, `a41651e6`, `48715d87`, `62c5eb09`, `08575827`; ~15); stream parsing (`a0cdf067`, `7da6dab0`, `2619b714`, `88d3c89c`, `d8c992c1`; ~12); package logins and catalogs (`88b464c8`, `b497c798`, `f883f0fb`, `bd1c4b31`, `25eac18a`, `e61f33c4`, `34b06244`; ~25); timeouts and renewals (`cd267853`, `72599693`, `e8c6fb77`; ~6).

## 6. Commands, command sets, next steps and skills (168)

- `f299bb19` A step autopilot picks runs unattended, as a chained step, with the credential stores' default for unattended turns.
- `68467ed4` `/settings` writes the `autonomy.yaml` files Scramjet 1 uses, and lists every next step in plain words.
- `39f2c7b5` `/goal`'s check asks the session's own model (cached), where Claude Code uses a separate evaluator; lost on resume; no cap on continuing (Escape stops it). Waits on the user's trying it anyway.
- `3a5563b6` `/loop` keeps the timer itself, every 10 minutes by default, one loop at a time, full screen only; Claude Code lets the model schedule several.
- `00a2e475` The next-step record reaches the model as a `<system-reminder>` note, not Scramjet 1's call and result, so models stop copying it.
- `81d184e7` A command's file is read again each time it runs; Scramjet 1 keeps what it loaded until `/reload`.
- `b185ee80` The built-in `scramjet` set always loads, replaced only by an installed set of that name; Mach 12 is not built in.
- `6103bb0c` A long command's full output stays in the temporary directory until the system clears it (64 MB each).
- `a5b894b8` A command word after options (`scramjet -p list`) is refused; Claude Code runs it.
- `a3b838cc` `/resume`, `/fork` and `/tree` typed during a turn stop it first; Scramjet 1's `/tree` does not.
- `3b9b978c` The built-in `explore` and `general-purpose` agents have a fixed tool list with `bash`.

Clusters: next-step list details (`eb191574`, `c1ca026d`, `1442ac97`, `88862336`, `7c28f890`, `158f1bd7`, `b69a9780`, `6f53aebe`, `7e9eec6e`; ~30); how commands, summaries and boxes look (`fdbbdd3d`, `794b64c4`, `f041e3c2`, `efe03a52`, `7d363806`, `502f3c4d`, `77c36f4d`; ~20); lint and the set format (`43174eba`, `46b46297`, `c20c2112`, `7d446fde`, `04c5b3e0`; ~20); installing and updating sets (`a834a7dc`, `0e4d65e4`, `446d20fa`, `f2cd7a32`, `06095f84`; ~12); the command lifecycle and `get_command` (`d164e085`, `7eadcaca`; ~12); completion (`7ad0c4bb`, `0fcdaebc`, `62009fea`; ~8); repository housekeeping (`ac52fb19`, `71518a09`, `e9bd65aa`, `f12076b3`, `b85f76b4`, `6e61a056`; ~10). Partly changed: `68f44ed9` and `88862336` (the record's shape, `00a2e475`), `f9af239b` (its "no public tracker" reason, though `/bug` now drafts issues), `9ab560ad` ("global" sets, gone since `0e4d65e4`), `80acfa75` (narrowed by `a5b894b8`), `fdbbdd3d` (the box since `794b64c4`).

## 7. Sessions, compaction and disk (131)

- `a153a94f` A new session's file is written at the first prompt, not the first reply.
- `82df11bd` The unsent prompt is saved 3 s after a change, in `drafts/`; it comes back only into an empty prompt.
- `ebf4941d` A session open in another terminal is forked (asked at start, at once from `/resume`), rather than refused or opened read-only.
- `d4dc0c57`, `83f9fc1c` A dead run's worktree without changes is removed at the next start (Claude Code waits 30 days), ignored files with it, named to the agent.
- `8fa96415` On a full disk, held session lines go to `$XDG_RUNTIME_DIR` or `/dev/shm` and the next run writes them; a reboot first loses them.
- `701a3b13` Session files made before then keep their old permissions.
- `b625fed7` A second Ctrl+C in a turn exits with 0 once the turn ends, not at once with 130.
- `b5a692c9` Continuing another folder's session from `/resume` moves there without confirming.
- `9e413c17`, `52b688ed`, `a11f8d47` Compaction counts the provider's reported tokens, checks within a turn on every model, retries up to 3 times per turn.
- `cd326ce7` The terminal title is set and cleared on exit, with no setting to turn it off (Claude Code has one).

Clusters: `/resume`'s look and keys (`4e3a432c`, `012e2061`, `a26c53bb`, `cad8a019`, `2e40b7b5`, `05d387e2`, `e8d2fe19`; ~25) and speed (`c45531ec`, `66af830a`; ~5); `/tree` (`ae10aed7`, `10b9124b`; ~6); the full disk (`a06e71ba`, `31236881`, `d38576cf`, `466e580a`; ~9); Windows (`ac514118`, `b1dba806`, `7efbc71a`, `80849ab1`; ~8); local models' compaction (`a4fccdc9`, `4b3517bc`, `a4ad81d6`, `e3dacc11`, `023ad548`; ~6); `/context` and `/system-prompt` (`5b2c884d`, `3b069783`; ~11); chains (`20e40ff4`, `453e70c4`; ~5); smaller ones (`9bdbbe78`, `81503b4d`, `2cb3ad06`, `d544eab6`, `3c74bbea`, `b3912fd7`, `5f4362aa`, `d78efa92`; ~25). Partly changed: `a55f9028` (the wait at exit only without a memory copy, `8fa96415`).

## 8. Tools and shells (131)

- `2eb7a312` A file written is replaced in one step without forcing it to disk (no fsync); a power cut can still lose the new text.
- `87e908ce`, `c4fb0ccd` A fuzzy edit changes only the matched text and keeps each line's ending; look-alike characters (`…` for `...`) do not match; text matched ignoring indentation is written as given (Codex's way); several matches are refused (Claude Code's).
- `27e86410` Every model's edit gets "replace every occurrence", as Claude Code's `replace_all`.
- `ed850ff9` On Windows settings and sessions live in home dot-folders (`~/.config`, `~/.local`), as Claude Code and Codex, not `%APPDATA%`.
- `376b0ee6`, `20247493` On Windows `!` commands fall back to PowerShell without Git Bash; WSL's `bash.exe` is never used.
- `3ebc60fe` The file tools refuse every process's `/proc` directory, not only Scramjet's.
- `5c71f6b5`, `6fa3768e` A key fetched by a command has its stderr dropped and is kept 5 minutes (`SCRAMJET_KEY_COMMAND_TTL_MS`), fetched again once on a 401.
- `c011287e` A tool output too large for a local model's window is cut in the request only, the session keeping it whole.
- `1385e646` On Windows programs a command left running outlive Scramjet, as on Unix.
- `65f6d577`, `622e8d7c` Copying under WSL and on Windows goes through PowerShell before OSC 52; line ends stay `\n`.

Clusters: how `!` commands and running tools show (`f8abc7b7`, `c5197414`, `ef5b4d7a`, `00557bbe`, `c1d5ede4`, `3b28ed76`, `25602cd2`, `c5f18a98`; ~18); gpt-oss's tool calls (`8b261ec0`, `a2091443`, `c1c8cb72`; ~6; one model's quirks, which `CLAUDE.md` now says not to add code for); failure notes (`62a228d3`, `b536da5e`, `36548ce9`, `ff35d698`, `56360408`, `1fe3da1f`, `c49979b4`; ~13); tool renames and the lint (`ed61777b`, `714d2d08`, `171b7e2a`, `f2416783`, `3da54102`; ~11); grep and find (`9f994e60`, `7c6be89f`, `52ef2368`; ~8); reads and images (`5d375440`, `413074fd`, `c11d754e`; ~7); paths (`6129e625`, `ffd1ef3f`, `21aafc7f`; ~7). Partly changed: `0c42fed8` (the `tools` table, `401b8a13`), `42116fc1` (`delegate` became `get_command`).

## 9. Subagents (46)

- `1bd4cd63` Worktrees live under the state directory, not in the project (Claude Code: `.claude/worktrees/`), branch from the local HEAD, and come back uncommitted.
- `0d1546db` Only an agent whose file lists write or edit gets them; one listing no tools gets the read-only ones (Claude Code gives all); `sandbox.subagents.mode "off"` is refused; parallel writers without worktrees share a directory.
- `ffa60f63` A chain's steps share one worktree.
- `6a31fcb2` A reply's bash, write and edit calls run in order, as Claude Code orders them.
- `f8c91898` At most 8 children at once per process.
- `a5f4d8cc` Claude Code's `.claude/agents` are project agents, approved once; `tools: "*"` gives the read-only tools; `permissionMode`, `hooks`, `mcpServers` and `maxTurns` are ignored silently.
- `c06f54d7` Subagents cannot switch model.
- `9d562b07` Children load their context files even with `--no-context-files`.

Clusters: cards' look and wording (`7b4d63ed`, `fbd48f96`; ~17); kept worktrees' note and title (`118322f3`, `3d303621`; ~3). Partly changed: `a632cb91` (the rows, now cards).

## 10. ACP, RPC and editors (165)

- `4fc0012b` ACP v1 as `scramjet acp`, several sessions per connection; Scramjet's own tools run every call rather than the editor's file and terminal services (edits bypass unsaved buffers).
- `c8617454` An MCP server the editor supplies replaces the user's of the same name and runs even if disabled.
- `77f9bdee` Opening a session is refused when the default model needs a missing login, so the editor cannot pick another model first.
- `b542f613`, `5fafdef8` ChatGPT's sign-in over ACP is by device code only.
- `f3638b41` A session profile's reach drops the user's allowed and granted directories, keeping their deny rules; resumed on the full screen, the user's settings apply.
- `bc5f3839` A profile's model and level win again at every resume over what was chosen in the session.
- `a608d3ec`, `3b238b1a` Watching a terminal's session is read-only, polled every 300 ms; a session another client holds is forked or refused.
- `05e8d827` Resuming in another folder over ACP continues the session, where the full screen's `/resume` forks it.
- `04ec3c69` A prompt cancelled before any reply is taken back only for clients declaring Scramjet's extension.

Clusters: the proposal's protocol details (`4fc0012b`; ~8); stage 2 (2.199.0–2.210.0, `6ccdb72b` … `ff449e70`; ~30); session methods (2.211.0–2.230.0, `49f85c18` … `2a7c6621`; ~50); Zed and JetBrains display (`501d7d00`, `60baed48`, `8a2a5859`, `8d1e8b68`, `2e4283b7`, `53b9cb3b`; ~12); what the full screen shows sent to editors (`818700cb`, `690a3b0f`, `3b0ebb03`, `89e24936`, `ec86c2d7`, `e13dc0bc`, `9f9b1bcf`; ~25); the sandbox over ACP (`734b9a6d`, `01dbaf9a`; ~6). Partly changed: `4fc0012b`'s launch options (the sandbox changes over ACP since `01dbaf9a`).

## 11. Install, update, packages and platforms (75)

- `9eb0608c` The installer and `update self` on Linux and macOS overwrite the earlier Scramjet 2 and print how to go back, rather than keeping a copy.
- `b07f4b82` A downloaded update must run and report its version before it replaces the program.
- `ad7564d3` Importing Scramjet 1 copies the ChatGPT login, warning that a renewal by either breaks the other's copy.
- `4da68a4b` The update check is turned off only by `SCRAMJET_OFFLINE`, no setting (Codex has one).
- `855c5346` `install` refuses a package needing a newer Scramjet; only `>=X.Y.Z` is read.
- `0c6447f0` The stable promise covers files (settings, key ids, formats), not option or command names, nor drafts.
- `bf0df7e6` A package from an archive replaces any installed package bringing a set of the same name; archives with links are refused; `https://` only.
- `fae1f679` The troubleshooting guide gives an AppArmor profile that lets programs make namespaces through bubblewrap.
- `f62d94fa` On Windows commands run in Git Bash, else the PATH's `bash.exe`.
- `24a99698` A managed install without an update hint: `update self` exits 0 without updating.

Clusters: CI and release mechanics (`a8087db5`, `a09d1290`, `2abb3db4`, `6f6dcf81`, `34aedff5`, `1e4caaa4`, `c9d92749`; ~12); Windows console and processes (`758d1a99`, `06095f84`; ~6); `/settings`' Installed rows (`371c4a6a`, `7ab99d8d`; ~7); changelog and documentation layout (`31b4b9bb`, `99892303`, `6851f91f`; ~5); downloading a package's program (`4ccad165`, `3ffbc421`; ~8); the import (`1d132f60`, `84728475`; ~6). Partly changed: `afc979f0` (its `/login` half reversed by `3ffbc421`).

## 12. Editor, keys, clipboard and selection (141)

- `91ffb6b9` During a turn Ctrl+C clears typed text and interrupts only an empty prompt, as Claude Code and Codex.
- `bdb3d6e8` Ctrl+Z undoes and Ctrl+Y redoes; suspending has no default key.
- `0aa307e3` A message sent as a turn ends goes out as the next prompt; after a failed turn queued ones return to the editor.
- `68991cb8` Going back takes back any prompt; a stopped turn's prompt stays in the session file as a branch left behind.
- `eac12704`, `8f034830` A copy outlives Scramjet's exit; the built-in X11 and Wayland routes come before xclip and wl-clipboard.
- `145c48c4` A remote session copies through the terminal (OSC 52) alone; terminals without it lose remote copies.
- `218c2884` On a termination signal the external editor gets 5 s, and the prompt's temporary file is deleted.
- `8c9194a3` Keys typed just as a question appears are dropped.
- `e21a5eec` Alt+V pastes an image; under WSL only Windows' clipboard is read.
- `5029db53`, `b8f7e96c` Spell checking is on by default, the main prompt only.
- `c75cb03f` Yank and the kill ring are gone.
- `28751afc` One global settings file, no project file (Claude Code and Codex have one).

Clusters: markdown rendering (`bbc4a027`, `6804e09d`, `01a3ced1`, `1623ef54`, `2f63a94d`; ~10); selection keys (`573b6783`, `48d7b407`, `ee0b5fa2`, `ab5ab5b4`, `44bea0ef`; ~20); copy as markdown (`49fbb73b`; 5); `/hotkeys` and the keymap (`611912b0`, `780afac3`, `f40ee97c`, `2f32b506`, `9ce19a97`, `668d6a1f`; ~20); paste hints (`3fd23ca1`, `07dde7ac`, `89ad69fc`; ~8); Windows editor details (`a6fcf3ad`, `84143ed3`; ~4); composer and list looks (`01fa6e1f`, `aad5378d`, `397a2bd6`, `57448ca8`, `cc3cafd9`; ~8); mouse (`9b003682`, `d5a7652d`, `3a58242e`, `3a589632`; ~4). Partly changed: `28751afc`'s lock (`54a1062d`) and `--effort` reason, `17edf8f1`'s redo keys (Ctrl+Y added), `4fd824af` (suspend now unbound by default), `89ad69fc` and `eac12704` (the Wayland order, `8f034830`).

## 13. Usage and cost (58)

- `be3304ea` Costs come from the local proxy's price cards per backend, not the model cards' flat prices (about 10% lower); an unknown cost shows as `+?` rather than being left out of the sum; `/session` includes the subagents'.
- `53f61058` `--max-budget-usd` does not count responses of unknown cost; it is checked before each request, so the reply that went over still runs its calls, and subagents are not refused (Claude Code stops after that reply).
- `e1631dbd` `/cost` and `/stats` open `/usage`; history covers every project's sessions, read again on each open.
- `6f78e30f`, `3c38d891` The latest quota is kept across sessions in `quota.json`; quota headers are read from every response.
- `8f00ddee`, `096fd518` An hour's cache writes cost twice the input rate whatever the card says.
- `cf87897e` `/usage` opens on a summary, `d` for the tables (not remappable); models grouped by id across providers; the week starts Monday.
- `472d848d` An unknown `--effort` stops startup.

Clusters: `/usage`'s presentation (`f86ca1f1`, `ed020499`, `bdc187f3`, `3ba014fd`, `f3555374`, `593174b5`, `efb40ce4`; ~25); quotas (~6); summaries' cost (`a72e5e9d`; 2). Partly changed: `9c82d57c` (`/status`' quota rows, `cf87897e`).

## 14. Settings (20)

- `9278f8cc` Each change in `/settings` is saved and applied at once, mid-turn too, with no confirm step.
- `f28e69b7` bash no longer gets Scramjet 1's `bin` first on PATH, so a model's `rg` fails where ripgrep is not installed.
- `556b1bc2` `modelOverrides` patterns take `*` only, the least specific applied first.
- `66c750ac` Turning image resizing off also sends MCP tools' images at full size.
- `94a07472` Search in `/settings` matches words, not letters in order as `/model` and `/resume` do.
- `54a1062d`, `778b22e6`, `d4453a85` The settings lock file, YAML's alias cap, the Appearance page replacing the look rows.

## 15. Full screen, looks and display (134)

- `a9523ad4` Tinted and bar are the default look and bottom, rather than classic (Claude Code's).
- `e1548337` With the inline renderer removed, a question in `-p` on a terminal is answered by a numbered line.
- `381f4ce2` A crash of the screen stops the turn and exits 1, rather than letting it finish unseen.
- `ae83ae81` Approvals of calls running together are asked in the order they arrive.
- `4e28039e` The boxed bottom drops the token counts and `auto` from the footer.
- `e08d4307`, `4d31fa3f` The terminal's progress indicator is off inside tmux; Scramjet's key wins over Claude Code's.
- `41339578` Text about to be published is shown exactly as sent, in code blocks, not rendered.
- `ac512d1b` Provider errors are reformatted; copying any line copies the whole original.
- `2d36ade5` The banner keeps a red "RS" beside the Scramjet wordmark, though users now see the product as Scramjet (steer of 2026-11-25).

Clusters: each look's glyphs and colors (`fae1493c`, `a8cc2a4f`, `e45cb9c4`, `78a33498`, `2f13c9e1`, `c7d5fbf0`, `d45531d7`, `52fdcaaf`, `c1a661e2`; ~45); animation frames (`bf525e2c`, `9f57c417`; ~10); markdown and code blocks (`a2615de9`, `a7b494fc`, `8ab0001e`, `0fd25d32`; ~9); the bottom and footer (`511a6914`, `96dcd905`; ~12); the banner's trail (`ca60dff5`, `08b5f40d`, `ce227911`; ~9); the README's images (`a6c7c3b9`, `3182b742`; 6). Partly changed: `413dac44` (Scramjet's spinner, now the animation setting), `6255467a` (journeys now pin panels).

## 16. Themes and the theme editor (81)

- `c1711502` Themes in Scramjet 1's JSON format, so its theme files load as they are; built-ins terminal-colors, scramjet-dark, pi-light (scramjet-light since `56f2efd6`).
- `02b92e92`, `d4620458` The screen always asks the terminal for its background, the answer beating `COLORFGBG`.
- `02b92e92`, `600a490e` No "follow the terminal" row: once a theme is chosen, the way back is deleting `theme` from the settings file.
- `a520d961` A theme setting naming a missing theme is reported (Scramjet 1 falls back silently); a user file with a built-in's name is skipped.
- `14f6141c` Installing a directory records one package and moves sets already listed into it.
- `75aa1598` The editor scores contrast by WCAG 2 ratios in bands per kind of text, not APCA.
- `5682deb5` scramjet-light's accents on filled blocks sit at 3.6–4.4:1, below 4.5.
- `3f09ad97` A running command whose file is no longer installed ends its turn with a notice.

Clusters: the editor's internals (`75aa1598` through `a7977f53`; ~45); importing the terminal's colors (`5e33c1f3`, `d4620458`; ~6); rendering details (`f316524a`, `40eed76b`, `0394e54e`, `7273d893`, `e0389e53`, `85652c0f`; ~10); the Appearance page (`d4453a85`; 4).

## 17. Documents, guides, tests and the rest (23)

- `5bbbfab6` Going back with `/tree` changes only the conversation, files left to Git; nothing matches Claude Code's `/rewind`, which restores files. The getting-started guide sets up the sandbox before the first task.
- `3c8c354f` SECURITY.md promises fixes in a new release only, no earlier versions, no response time.
- `4b248506` The private-terms check's list of terms.
- `a8b28e04` CLAUDE.local.md is read after AGENTS.md, even when it repeats CLAUDE.md.
- `04c5b3e0` A link inside the project to another user's file outside it is left out.
- `06095f84` A start that cannot write its files stops with the fix.
- `60dd94a6`, `6cba6ae3` Plans for the local proxy's side of item 62, recorded here as documents.
