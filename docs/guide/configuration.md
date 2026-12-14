# Configuration

[Back to the README](../../README.md)

## Settings and where files are

[The settings reference](settings.md) lists every key of `settings.json`, its values and its default. `/settings` shows every setting under headings (Model, Display, Input, Conversation, Tools and safety, Commands and sets), each with a line saying what it does: Enter changes the selected one (the hint says `Enter or ←→ change`), and on a setting with values to step through (and in its Tools, Next steps, Publishing and Sandbox lists) Left steps back and Right forward, also while a search is typed; typing shows only the settings whose name, value, heading or description has each word typed; also each command's next steps, publication approval, and what the session loaded from where, with any problems (Enter on a file opens it in `$EDITOR`).

Scramjet's settings (`~/.config/scramjet/settings.json`) and sessions (`~/.local/state/scramjet/sessions/`, or `--session-dir`) are apart from Scramjet 1's, with the same setting names. Your own agents (`~/.config/scramjet/agents`), skills (`~/.config/scramjet/skills`), themes, `SYSTEM.md` and global `CLAUDE.md`/`AGENTS.md` are in `~/.config/scramjet/` too. It shares Scramjet 1's `autonomy.yaml` files (the next steps that continue by themselves), `~/.config/scramjet/autonomy.yaml` included. [Where Scramjet keeps its files](install.md#where-scramjet-keeps-its-files) lists the rest.

## Context files and skills

Both `CLAUDE.md` and `AGENTS.md` are read, from `~/.config/scramjet`, the project and the directories above it, and after them each directory's `CLAUDE.local.md`: your own notes, kept out of version control, as in Claude Code. Claude Code's own files are read only once you turn them on, each in `/settings` → Claude Code's files (the settings' `claudeCode`, [settings](settings.md#claude-codes-files)), which says how many of each it finds: its skills, commands, instructions, agents, plugins, memory (the project's `MEMORY.md`, read only) and hooks. With its instructions on, its other instruction files are read too: your `~/.claude/CLAUDE.md` and `~/.claude/rules` before the project's files, and in the project and each directory above it `.claude/CLAUDE.md` after its `CLAUDE.md`, then its `.claude/rules` last. A rule is each `.md` file under `rules`, its frontmatter left out. As in Claude Code, one whose frontmatter gives `paths` (gitignore-style globs, a list or separated by commas, `{a,b}` expanded) waits until the agent reads, writes or edits a file they match, relative to the directory holding that `.claude` (your `~/.claude/rules`: relative to the project); then it is added to the conversation, and with it, for each directory between the project and that file, its `CLAUDE.md`, `.claude/CLAUDE.md`, `CLAUDE.local.md` and rules. Each comes once in a conversation (again after a compaction), and a notice says `Loaded` and which; a subagent's reads, writes and edits bring them into its own conversation the same way, from the directory it works in. With them on, as in Claude Code, the `CLAUDE.md` and `CLAUDE.local.md` files and the rules are sent without their block-level HTML comments (`<!-- … -->` on lines of their own, outside code), and each `@path` in them outside code (relative to the file, absolute or `~/`; `\ ` for a space in the path) brings in that file right after it, and its own imports, up to four hops; a file is read once, however many import it. `--bare` leaves out `~/.claude`. Skills are directories with a `SKILL.md`, found in `.scramjet/skills`, `.agents/skills` and, with Claude Code's skills on, `.claude/skills` (in the project and the directories above it up to its Git root), the command sets, `~/.config/scramjet/skills`, `~/.agents/skills` and, with them on, `~/.claude/skills`; the first of a name wins; `/skill:<name>` runs one (typing `/<name>` finds it in the `/` list, and Tab completes it). A skill of Claude Code's `.claude/skills` runs as in Claude Code: its arguments substituted (`$ARGUMENTS`, `$0`, the names its `arguments` lists), `${CLAUDE_SKILL_DIR}` and the session's variables replaced, and its `` !`command` `` lines run first, as a `.claude/commands` command's.

On Linux and macOS, a file or directory another user owns (not you, not root) is loaded only when it is the project's: within its Git root (the project's directory outside Git), reached through no directory others can write. So a colleague's shared repository keeps its `CLAUDE.md`, commands, agents and skills, while one planted above the project, or in a directory such as `/tmp` that anyone can write, is left out, each with a problem naming its owner under `/settings` → Installed. This covers `CLAUDE.md`, `AGENTS.md` and Claude Code's instruction files, the project's `SYSTEM.md`, `APPEND_SYSTEM.md` and `autonomy.yaml`, its command sets, agents, skills and `.claude/commands`. Files you name on the command line or in the settings are always read.

Claude Code's commands, once turned on, the `.md` files of `.claude/commands` in the project and the directories above it up to its Git root, then `~/.claude/commands`, run as they do in Claude Code, but named so that where they come from shows: `/claude:NAME args`, a file in a subdirectory as `/claude:DIR:NAME`, the first of a name winning; typing `/NAME` finds it in the `/` list, and Tab takes it. The arguments fill `$ARGUMENTS`, `$ARGUMENTS[N]` and `$N` (counted from 0) and the names the frontmatter's `arguments` gives, or follow the text as `ARGUMENTS: …` when it has none of them. Then each `` !`command` `` (at the start of a line or after a space) and each ```` ```! ```` block runs, in the order they come, and is replaced by what it printed; they run as the agent's commands do, in the sandbox when it is on and after asking under `--ask`, and an argument you type never runs as one. If one fails or you deny it, the prompt is not sent and a notice says why. The result is sent as your prompt, starting no command set's command. The banner lists them under `[Commands]` and the `/` list with the others, but for those whose name a command set's takes (a set named `claude`), which runs instead.

Claude Code's installed plugins come too, once turned on, those its settings turn on: each listed in its `plugins/installed_plugins.json` (for you, or for this project) whose `enabledPlugins` entry, in `~/.claude/settings.json` or the project's `.claude/settings.json` or `.claude/settings.local.json` (the later winning), is `true`. As in Claude Code, a plugin's commands run as `/PLUGIN:NAME`, as `.claude/commands` commands do, with `${CLAUDE_PLUGIN_ROOT}` its directory; its skills are `PLUGIN:NAME`, run as `.claude/skills` skills; its agents are `PLUGIN:NAME`, as a command set's. A plugin is listed with the command sets (`scramjet list`, `/settings`), after those you installed; one whose name an installed set has is left out. Turn one off in Claude Code (`/plugin`), or start with `--bare` for none. `--plugin-dir DIR`, as Claude Code's, loads a directory for one run only (repeatable, `--bare` too): as a command set when it has a `set.yaml`, else as a Claude Code plugin named by its `.claude-plugin/plugin.json` (else by the directory); it takes the place of an installed set or plugin of that name, so a checkout can be tried without installing it. Their hooks are read ([hooks](#hooks)), their MCP servers not. A Claude Code file whose frontmatter does not parse as YAML is read again with its values quoted, as Claude Code does, so that a description holding `: ` or `#` still loads.

Where Claude Code's `CLAUDE_CONFIG_DIR` is set, its directory takes the place of `~/.claude` for the skills, commands, `CLAUDE.md` and rules read from there, as in Claude Code, and its `.credentials.json` is hidden from the agent with the other credential stores.

## Credentials

The agent's tools see what you see, `gh`'s login and the ssh-agent included, in every turn. With the `hideCredentials` setting `unattended` (turns nobody started: a next step that runs by itself, autopilot, `-p`) or `always`, they cannot see common credential stores (`~/.ssh`, `~/.netrc`, …), those `models.json` files name, or credential variables; `--list-credential-stores` lists the stores. On WSL a Windows program a command runs (`cmd.exe`, `powershell.exe`) still reads them through `\\wsl.localhost\`, so that Windows programs keep working in those turns. No instruction file (`CLAUDE.md`, `AGENTS.md`, `SYSTEM.md`) is read from one, also through a link, and a command that failed for want of one is told why, so that the agent asks you or goes on without it. tmux servers the agent starts then get their own socket directory: attach with `TMUX_TMPDIR=~/.local/state/scramjet/tmux tmux attach`. Commands never get the terminal, so a passphrase or password prompt fails at once rather than wait.

## The sandbox

Tool calls run without asking; there is no permission mode, and by default the main agent's shell is not sandboxed (beyond hiding credential stores when `hideCredentials` asks, [above](#credentials)). The sandbox limits what the agent's commands can change ([the modes](#the-modes)), what they can reach on [the network](#the-network) and what they can read ([hidden paths](#writable-hidden-and-readable-paths) and [the reach](#the-reach)); [`/sandbox`](#the-sandbox-screen) shows and changes all of it. [The settings reference](settings.md#the-sandbox) lists its keys. Whatever it allows, work in Git, a clone or a worktree, which is how you recover.

### The modes

`--sandbox read-only` or `--sandbox workspace-write` (`-s`, or the `sandbox` setting), as Codex names them, runs the main agent's shell under Bubblewrap on Linux and Seatbelt on macOS, as subagents' is. On Windows `--sandbox` is refused.

- `read-only`: commands can change nothing.
- `workspace-write`: the project is writable but for its own `.scramjet` and `.agents`, and its Git hooks and configuration (`.git/hooks`, `.git/config`, as in Claude Code): commands can commit, switch branches and stash, but not add a hook or run `git config`, `git remote add` or `git branch -u`. `/add-dir .git` lets them change those too. Repositories nested in the project stay writable.

The `write` and `edit` tools refuse what the mode does not allow.

On Linux commands reach the GPUs in both modes: the sandbox's `/dev` holds the GPUs' devices that exist (`/dev/dxg` on WSL, `/dev/nvidia*`, `/dev/dri`, `/dev/kfd`), so CUDA and ROCm work there, with no setting.

On Linux the sandbox's `/tmp` is the agent's own, apart from yours and from the sockets in it: a file a command writes there is still there for its next command, until the session's process ends (each subagent has one of its own, removed as it ends). The file tools share it: `read` finds there what a command wrote to `/tmp`, and `write` puts a file under `/tmp` there, whatever the sandbox's mode, for the next command to find; a path in your `/tmp` that it does not hold, or in a directory the sandbox shows from your `/tmp` (a project or a granted directory there), they read from yours. A command that fails naming a file your `/tmp` has and its own does not is told so after its output, with what it can do: the main agent can ask for the file's directory with `request_permissions`, a subagent says so in its result. On macOS the temporary directories are shared with your programs.

### The network

Commands reach the network unless `sandbox.network` is `false`, which keeps them off it with no sandbox too, said at every start:

- On Linux they then run under Bubblewrap with the files as they are but the network unshared (the internet, the local network and this machine's own servers) and `/run`'s sockets hidden (D-Bus, Docker's, WSL's way to Windows' programs). Unix sockets elsewhere, as in `/tmp`, stay open.
- On macOS Seatbelt closes every socket (untried).
- On Windows nothing can, so the Network row says it stays on.

A `!` command, which you run, keeps the network.

### Writable, hidden and readable paths

The `sandbox` setting is an object of Claude Code's shape with Codex's modes (a mode's name alone, `"sandbox": "read-only"`, and `sandboxNetwork` are still read):

```json
{
  "sandbox": {
    "mode": "workspace-write",
    "network": false,
    "filesystem": {
      "allowWrite": ["~/scratch"],
      "denyRead": ["~/notes"],
      "allowRead": ["~/notes/shared"]
    }
  }
}
```

- `allowWrite` (Codex's `writable_roots` is read too) makes directories writable in the sandbox in every project, such as a tool's cache in the home directory (uv's `~/.cache/uv`, which `uv run` writes). A directory that does not exist is not writable; `/reload` applies the list again, so one made or added since the start becomes writable, and one taken out is read-only again.
- `denyRead` hides files and directories as the credential stores are hidden: from commands, from `read`, `grep` and `find`, and from subagents, in the turns that hide the stores (as `hideCredentials` says, and every turn in the sandbox).
- `allowRead` makes what is in a `denyRead` directory readable again (writable where it would be), but never a credential store, which only `hideCredentials` shows; what `denyRead` names deeper in it stays hidden. The project and the directories the sandbox makes writable are re-opened so too.

`~` and relative paths are taken from the settings file's directory.

### The reach

`"blockReadsOutsideWorkingDirectories": true` (Claude Code's key, read under `permissions` too) keeps the agent to the project. It hides the home directory, the other users' homes and the mounted drives (`/mnt`, WSL's Windows drives among them, and `/media`), but for:

- the project and the directories the sandbox makes writable;
- the command sets', skills' and agents' directories, and this project's sessions;
- where the project is a linked worktree, its repository's Git directories;
- each directory on `PATH` in the home directory, with its install prefix and where its programs' symlinks lead (`~/.cargo`, `~/.nvm/versions/node/…`, `~/.local/share/claude/versions`), `~/.rustup` and uv's `~/.local/share/uv`;
- git's `~/.gitconfig` and `~/.config/git`.

`allowRead` re-opens more, and system directories stay readable.

`"blockReadsOutsideWorkingDirectories": "minimal"` (after Codex's `:minimal`) hides more: everything at the top of `/` but the system's own directories (`/usr`, `/etc`, `/opt`, `/bin`, `/sbin`, the `/lib` directories, and `/dev`, `/proc`, `/sys`, `/tmp` and `/run`), so `/var`, `/srv` and a site's `/scratch` or `/nix` too; and in the home directory only the project, the writable directories and what Scramjet gives the agent, not `PATH`'s programs, the toolchains or git's configuration. `allowRead` re-opens what a task needs. On macOS it keeps `/System`, `/Library`, `/Applications` and `/private` too (untried); on Windows it is the same as `true`.

What keeps to the reach:

- `read`, `grep` and `find`, always.
- Commands, on Linux and macOS (untried there), without a sandbox as well. Without one, everything else stays writable to them; what the reach hides stays hidden and unchanged, but for `allowWrite`'s directories and those `--add-dir`, `/add-dir` and the screen's Also writable add, which stay readable and writable; tmux servers they start get their own socket directory, as with `hideCredentials`; and the credential variables and stores outside the reach stay as `hideCredentials` says.
- Subagents, always, with the main agent's writable directories (`/add-dir`'s too) kept in their reach; `sandbox.subagents.blockReadsOutsideWorkingDirectories` sets theirs apart.

On Windows the reach hides the home directory and the other users' profiles (`C:\Users`) and keeps the temporary directory; since nothing there can hide files from commands, the first command says that only `read`, `grep` and `find` keep to it.

### The sandbox screen

`/sandbox` (or Codex's `/permissions`, and `/settings`' Sandbox row) opens one screen for all of it, in plain rows:

- **Can change**: nothing, this project, or anything with no sandbox (the modes).
- **Can read**: everything you can, this project and your tools, or this project and the system only (the reaches); on Windows "read, grep and find only", as nothing there keeps commands to it.
- **Network**.
- **Also writable**: the directories granted, `allowWrite`'s marked "every project" and this project's "set here". With no sandbox it shows while Can read hides something, as what it then re-opens.
- **Hidden** (`denyRead`) and **Also readable** (`allowRead`).
- **Subagents**, opening the same rows for `sandbox.subagents` ("same as the main agent" where they take its reach or lists).

Each list has Add…, and Enter on a path takes it out.

A change applies at once, the reach too, and is remembered for this project: the next session here, a resumed one too, starts with it, and `/reload` keeps it. A project keeps only the rows changed in it, marked "(set here)", and a default's path taken out there shows as "(taken out here)", to put back; the other rows follow the default, so a default changed later reaches them. What each project changed is kept by the project's path in `sandbox-projects.json` beside your settings, never in the repository, so a cloned repository cannot loosen its own sandbox; `--sandbox` at start still wins over it for that session.

- Ctrl+R resets the project to the defaults, once confirmed, forgetting its rows, the directories made writable here included.
- Ctrl+S saves the sandbox as it is then as every project's default in your settings, and the project then follows it (the directories granted only for the session stay out of `allowWrite`; those made writable here go in).

Without the screen, `/sandbox MODE`, `/sandbox network on|off` and `/sandbox remove DIR` change it at once, remembered as the screen's changes are, and `/sandbox add DIR` for the session only. `/add-dir DIR` (or `--add-dir DIR` at start, as in Claude Code) makes another directory writable too, its own `.git/hooks`, `.git/config`, `.scramjet` and `.agents` kept read-only unless granted by name (its `.git`, for the first two); with no sandbox it only re-opens a directory Can read hides.

The agent is told what is writable, and asks for more with `request_permissions`, naming the directories and why; when a command fails on a write the sandbox refused ("Read-only file system", on macOS "Operation not permitted"; also in a command that still ends well, as through a pipe, when an error message gives it), it is reminded that it can ask. You allow it for the session, always for this project (added to its Also writable row, as the screen's changes are, and forgotten by `/sandbox remove DIR`), or deny it. Those kept in `sandbox-grants.json` before 2.344.0 move into each project's row at its next start there. In `-p` and in the steps autopilot runs no one answers, so it is refused.

### What it leaves out

- On Linux, `sandbox.launcher` names a program started with Bubblewrap's arguments in `bwrap`'s place, such as a wrapper for machines where `bwrap` alone cannot start ([one for diskless machines](#a-launcher-for-diskless-machines); a name alone is found on `PATH`, a path is taken as `allowWrite`'s are). It serves the stores hidden by `hideCredentials` and subagents' commands too; macOS and Windows ignore it.
- MCP servers run outside the sandbox, with your environment and credential stores, as in Codex and Claude Code: they are programs you configured, not the agent's, and changing the sandbox does not restart them.
- Hooks (the settings' `hooks`) run outside it too, as Claude Code's do: they are your commands, given the agent's calls; a `PreToolUse` hook can block a call or change its input before the sandbox runs it ([hooks](#hooks)).
- `--ask` asks before every shell command and every write or edit outside the project, as a way to watch, not containment.

### A launcher for diskless machines

On diskless Linux machines, common on HPC clusters, `/` is the initial ramfs (`findmnt -no FSTYPE /` prints `rootfs`), which `pivot_root` cannot move, so Bubblewrap fails with `bwrap: pivot_root: Invalid argument` and subagents' commands are left out. This launcher makes a private user and mount namespace, moves a bind mount of `/` over `/` (a plain `chroot` would not do: a user namespace cannot be made inside one, and Bubblewrap makes one), drops the capabilities that namespace gave (Bubblewrap refuses them unless it is setuid), then runs `bwrap`; where `/` is not the ramfs it runs `bwrap` at once. It needs util-linux's `unshare` with `--map-current-user` and `--keep-caps`, `setpriv` and `findmnt`. Save it as `~/.local/bin/bwrap-launcher`, make it executable, and set `"sandbox": {"launcher": "~/.local/bin/bwrap-launcher"}`:

```bash
#!/usr/bin/env bash
# Runs bwrap where / is the initial ramfs, which its pivot_root cannot move.
set -euo pipefail
self="$(readlink -f "${BASH_SOURCE[0]}")"
bwrap=bwrap   # or the full path of the real bwrap

case "${1:-}" in
  --rootfs-mount)
    shift
    mount -n -t tmpfs launcher-root /mnt
    mkdir /mnt/root
    mount -n --rbind / /mnt/root
    cd /mnt/root
    mount -n --move . /
    exec chroot . "$self" --rootfs-enter "$@"
    ;;
  --rootfs-enter)
    workdir="$2"; shift 2
    umount -n -l /mnt   # uncovers the original /mnt
    cd "$workdir"
    exec setpriv --inh-caps=-all --ambient-caps=-all "$bwrap" "$@"
    ;;
esac

[[ "$(findmnt -no FSTYPE /)" != rootfs ]] && exec "$bwrap" "$@"
exec unshare --user --map-current-user --mount --propagation private --keep-caps \
  "$self" --rootfs-mount "$PWD" "$@"
```

Commands then run as you, with what the sandbox allows. `mount -n` keeps `mount` from writing the mount table in `/run/mount`, which the namespace cannot.

## Subagents

Two agents are there without any command set: `scramjet:explore`, which finds where something is in the code, traces how it flows or maps what depends on what, and answers with cited evidence and what it could not establish (the breadth asked: quick, medium or very thorough); and `scramjet:general-purpose`, for multi-step investigations that need judgment. The agent's instructions list these, your own agents (`~/.config/scramjet/agents`, and, with Claude Code's agents on, its `~/.claude/agents`, each named `claude:NAME` so that where it comes from shows) and the command sets', as Claude Code lists its agents; a project's `.scramjet/agents`, and (with them on) Claude Code's `.claude/agents` of the project and the directories above it up to its Git root (`claude:NAME` too, the nearest winning), are reached with the call's `agentScope` and your approval, and are not listed.

Subagents run inside this process, read-only and off the network whatever the main agent's sandbox: their shell runs under Bubblewrap with every file read-only, a private `/tmp` of its own, kept between its commands (where a tmux it starts runs apart from yours and ends with its command), no network and credential stores hidden. On macOS it runs under Seatbelt, with `/tmp` and `TMPDIR` writable and shared, as in Codex; on Windows at the low integrity level, with a `TEMP` of its own, the network, and nothing hidden.

`sandbox.subagents` sets theirs apart:

- `{"network": true}` lets their commands reach the network.
- `"filesystem": {"denyRead": [...], "allowRead": [...]}`: each list given replaces the main agent's for them; without one they take the main agent's.
- `{"mode": "workspace-write"}` lets a subagent whose agent file lists `write` or `edit` write in its working directory (the project, or the task's `cwd`), its `.git/hooks`, `.git/config`, `.scramjet` and `.agents` kept read-only; its commands then run in a sandbox where only that directory is writable. An agent file that lists no tools keeps the read-only ones.
- `"filesystem": {"allowWrite": [...]}` adds directories writable to such subagents (with `"mode": "read-only"`, only those).

With the main agent's own sandbox on, a subagent writes only where the main agent may as well, so `--sandbox read-only` keeps every subagent read-only too. On Windows subagents cannot write.

Subagents running at once share the directory: give parallel writers separate `cwd`s, or worktrees. `isolation: worktree` in an agent's file, or `"isolation": "worktree"` in a task, as in Claude Code, runs each of its tasks in a git worktree of its own (a chain's steps that ask for one share it, so each sees what the earlier changed):

- It is on a new branch `worktree-agent-…` from the repository's `HEAD` (uncommitted changes are not in it), made under the state directory's `worktrees/` (`~/.local/state/scramjet/worktrees/<project>/agent-…`).
- It is writable to the subagent even when the main agent's sandbox is not, its git files read-only, so the subagent leaves its changes uncommitted.
- A worktree left unchanged is removed with its branch; files git ignores in it, such as build output, an ignored notes directory or a `.env`, go with it, as in Claude Code, and the result names them.
- Otherwise the result names its path and branch, and so does the subagent's box on the screen; you or the main agent remove it once its changes are taken or dropped.
- If Scramjet ends before the subagent does (its terminal closed, the process killed), the next start in that project finishes the worktree as the subagent's end would have, and says what it did: removed if unchanged, else kept, with its path and branch.

## MCP servers

MCP servers come from the settings' `mcpServers`, as Claude Code's `.mcp.json` lists them: programs (`{"time": {"command": "uvx", "args": ["mcp-server-time"]}}`) and servers over streamable HTTP (`{"docs": {"type": "http", "url": "https://…", "headers": {"Authorization": "Bearer ${DOCS_TOKEN}"}}}`), with `${VAR}` and `${VAR:-default}` taken from the environment. A server whose entry names a variable that is not set, without a default, is not started, and `/mcp` says which variable; the others start as usual. A server over HTTP that asks for sign-in (`/mcp` says it needs one) signs in by MCP's OAuth with `/mcp login SERVER`, or `scramjet mcp login SERVER` from a shell, as `claude mcp` and `codex mcp login`: the page opens in the browser, which comes back to Scramjet by itself, or you paste the address it ended on, as when the browser runs on another machine than Scramjet (`--no-browser` opens none). Scramjet registers itself with the server's authorization server; an entry's `oauth` names a client registered there beforehand instead, as Claude Code's: `{"docs": {"type": "http", "url": "https://…", "oauth": {"clientId": "…", "callbackPort": 8080}}}`, with `authServerMetadataUrl` and `scopes` when needed, and the client's secret from `MCP_CLIENT_SECRET` (or typed at `scramjet mcp login SERVER --client-secret`). The tokens are kept in `auth.json` with the other logins, for that server's URL, renewed as they expire; `/mcp logout SERVER` (`scramjet mcp logout SERVER`) removes them. A server may also ask, in a tool's answer, for an authorization of its own outside MCP's sign-in (a hub asking for each backend's, "Visit URL"): the agent passes the link on, and once you have opened it the tool works when called again. An entry whose `headers` give an `Authorization` is sent those instead. The model finds their tools with `mcp_search` and runs one with `mcp_call`; the tools of servers that fit in 2% of the model's context window are also in its tool list, as `mcp__SERVER__TOOL` (Claude Code's names). Which are is decided once every server has started, and again when a model with another window is chosen, so the tool list stays the same while they run; `/mcp` shows how each server is and how its tools are offered, a server that failed or ended starts again when the model uses it a minute or more later, `/mcp reconnect [SERVER]` starts one again at once, or all, and `/mcp enable|disable [SERVER]` starts or stops one, or all, as Claude Code's, saved in the settings' `disabledMcpServers`. No plugins.

For one run, as Claude Code's, `--mcp-config FILE` (or the JSON itself, `--mcp-config '{"mcpServers": {…}}'`; repeatable) adds the servers of a file shaped as `.mcp.json`, over the settings' of the same names, and saves nothing; `--strict-mcp-config` leaves out the settings' `mcpServers`, so `scramjet -nt --strict-mcp-config --mcp-config task.json` has that server's tools alone, and `--strict-mcp-config` by itself no MCP servers. `scramjet acp` takes both too, and a session there keeps the servers its client gives beside them. `--tools` and the settings' `tools` list limit only the built-in tools: the servers' tools stay whatever they name. To leave them out, disable the servers (`/mcp disable`) or turn the tools off in the settings (`"tools": {"mcp_search": false, "mcp_call": false}`).

For every run, `SCRAMJET_MCP_CONFIG` takes what `--mcp-config` takes: the JSON itself, or files shaped as `.mcp.json`, separated as in `PATH` (`:`, on Windows `;`), so that a cluster's modulefile can `setenv` or `prepend-path` its servers. They are added over the settings' of the same names, and `--mcp-config`'s over them; `--strict-mcp-config` leaves them out too. Unlike `--mcp-config`'s, `/mcp disable` keeps one off, and a file that cannot be read is a warning at the start, not a refusal to start. `scramjet mcp login` reads them too.

## Hooks

The settings' `hooks` are Claude Code's, copied as they are: `{"PostToolUse": [{"matcher": "Edit|Write", "hooks": [{"type": "command", "command": "cargo fmt"}]}]}` runs `cargo fmt` after every write and edit. Scramjet runs fifteen of Claude Code's events: three around the agent's tool calls and its subagents', one as you are about to be asked whether a call may run, three as a prompt is sent and a turn ends, two as a subagent starts and finishes, two as a session starts and ends, two around a compaction, one as you stop a turn and one as Scramjet waits for you:

- `PreToolUse`, before a call: exit code 2 blocks it, the hook's stderr given to the model as the call's result; on stdout, JSON's `permissionDecision` can `deny` it (with `permissionDecisionReason`) or `ask` you first, `updatedInput` replaces its arguments, and `additionalContext` is given to the model with its result.
- `PostToolUse`, after a call that worked, and `PostToolUseFailure` after one that failed: exit code 2, or JSON's `decision: "block"` with a `reason`, adds that for the model to the result, as `additionalContext` does; `updatedToolOutput` replaces the result the model gets (a string, Claude Code's `{"stdout": …}` or MCP's content blocks).
- `PermissionRequest`, as you are about to be asked whether a call may run (under `--ask`, or when a `PreToolUse` hook says `ask`), matched on the tool as `PreToolUse` is and given what it is but `tool_use_id`: JSON's `hookSpecificOutput.decision` answers for you, `{"behavior": "allow"}` (with `updatedInput` to replace the call's arguments) running the call without asking, `{"behavior": "deny"}` refusing it with its `message` given to the model as the result, and with `interrupt: true` ending the turn after it. A `deny` wins over an `allow`, a hook that decides nothing leaves the question to you, exit code 2 is not read as a decision (its stderr is shown to you), and a failure with `onFailure: "block"` denies the call. Scramjet's `permission_suggestions` and a hook's `updatedPermissions` are not given or read.
- Any of the four may say `continue: false` (with a `stopReason`): it does not block the call (only `deny` or exit code 2 does), but the turn ends after it, the calls after it in that reply not run and no `Stop` hook run; you are shown the reason, and it is added to the call's result, so the model sees it when you go on. In a subagent, only that subagent finishes.
- `UserPromptSubmit`, as a prompt is sent (one typed, or queued during a turn), given its `prompt` as typed: exit code 2, JSON's `decision: "block"` (with a `reason`) or `continue: false` (with a `stopReason`) keeps it from being sent, and you are told why and the prompt again (not with `suppressOriginalPrompt`); what it prints, and `additionalContext`, go to the model with the prompt. Its time limit is 30 seconds.
- `Stop`, where the turn would end, given `stop_hook_active` (whether a `Stop` hook kept this turn going already), `last_assistant_message`, `background_tasks` (always empty: nothing Scramjet starts outlives its turn) and `session_crons` (the session's `/loop`, as `{"id": "loop", "schedule": "*/5 * * * *", "recurring": true, "prompt": …}`, its interval written as the cron step Claude Code's `/loop` would write, rounded up to a whole minute, hour or day, and the prompt capped at 1000 characters): exit code 2, or `decision: "block"` with a `reason`, keeps the turn going with that for the model, and `additionalContext` does the same; `continue: false` ends it whatever the others say. After eight times in a row (a tool call starts the count again) the turn ends anyway. An exit code 2 with nothing on stdout and `No such file` or `can't open` in stderr is taken for a missing script, not a block.
- `StopFailure`, when a provider's error ends the turn, given `error` (Claude Code's kind, which the matcher is read against: `rate_limit`, `authentication_failed`, `billing_error`, `invalid_request`, `model_not_found`, `server_error`, `max_output_tokens` or `unknown`) and `error_details`; what it says is not read.
- `SubagentStart`, as a subagent starts, matched on its agent's name (one of Claude Code's agents by its own name, without Scramjet's `claude:`; a set's agent as `set:name`, which a `matcher` reaches as a pattern, such as `^mach12:code-reviewer$`): its `additionalContext` is given to the subagent before its task; exit code 2 shows you its stderr, and the subagent starts all the same.
- `SubagentStop`, where a subagent would finish, matched as `SubagentStart` is, and read as `Stop` is, for the subagent: given `stop_hook_active`, `last_assistant_message` (its last text), and `background_tasks` and `session_crons` of the session it runs in, it can keep the subagent going, at most eight times in a row, or end it with `continue: false`.
- `SessionStart`, before a session's first prompt, matched on its `source`: `startup` for a new session, `resume` for one continued (`--continue`, `--session`, `/resume`, `/import`), `fork` for one forked (`--fork`, `/fork`, `/clone`), `clear` after `/clear` or a next step's fresh session, and `compact` before the first request after a compaction; given `source`, `model` and the session's name as `session_title` when it has one. What it prints, and `additionalContext`, go to the model before the prompt; exit code 2 shows you its stderr. Its `initialUserMessage`, `sessionTitle`, `watchPaths` and `reloadSkills` are not read, and it gets no `CLAUDE_ENV_FILE`.
- `SessionEnd`, as a session whose `SessionStart` hooks ran ends, matched on its `reason`: `clear` at `/clear` or a fresh session, `resume` when another session is continued or forked, `prompt_input_exit` when you quit, `other` otherwise (a `-p` run done, an ACP session closed); given the old session's `session_id` and `transcript_path`. Leaving waits for it at most 1.5 seconds, or its own `timeout` up to a minute, or `CLAUDE_CODE_SESSIONEND_HOOKS_TIMEOUT_MS` in place of both, as in Claude Code; what it says is not read.
- `PreCompact`, before a compaction of the agent's conversation, matched on its `trigger`: `manual` for `/compact`, `auto` for one Scramjet starts; given `custom_instructions`, what you gave `/compact` (else `null`). What it prints (its first 10,000 characters) is added to the summary's instructions after yours. Exit code 2, JSON's `decision: "block"`, or a failure with `onFailure: "block"`, stops the compaction: `/compact` shows its stderr or `reason`, a compaction as the context nears the window is skipped and the conversation goes on, and one after a request overflowed the window ends the turn on that error.
- `PostCompact`, after a compaction, matched as `PreCompact` is, given `trigger` and `compact_summary`, the summary written; exit code 2 shows you its stderr, and the rest of what it says is not read.
- `Interrupt`, once you stop a turn (Escape, or an ACP client's cancel), matched on its `source`, always `user`; given `source` and `reason` (`stop`). It runs without holding up your next prompt, for at most 30 seconds unless it gives a `timeout`; what it says is not read, and a turn stopped by quitting runs none.
- `Notification`, on the full screen, when Scramjet waits for you: `permission_prompt` once a question of the turn (an approval under `--ask`, the agent's question, a next step's list) has waited 6 seconds since it appeared or you last pressed a key, and `idle_prompt` once the prompt has waited a minute after a turn untouched (not while `/loop` runs); given `message` and `notification_type`, matched on the type. It runs without holding anything up; what it says is not read. Line mode, `-p` and ACP run none.

`UserPromptSubmit` and `Stop` read no `matcher`, the subagents' events match the agent's name as the tools' events match the tool's, the sessions' events their source or reason, the compactions' their trigger, `Interrupt` its source, `Notification` its type, and a hook with an `if` runs only for the tools' events. A tool event's `matcher` names the tools: Claude Code's names (`Bash`, `PowerShell`, `Read`, `Write`, `Edit`, `Grep`, `Glob`, `LS`, `Agent` or `Task` for a subagent, `mcp__SERVER__TOOL`), Codex's `apply_patch` for writes and edits, or Scramjet's (`bash`, `edit`, …); `Edit|Write` or `Edit, Write` names several, anything else is a regular expression found anywhere in the name, and none, `""` or `*` matches every tool. A hook's `if` narrows it with one of Claude Code's permission rules: `Bash(git *)` when a part of the command (between `&&`, `|`, `;`) starts with `git` (or when it has a `$(…)` or backticks, which are not read), `Bash(npm:*)` likewise, `Edit(*.ts)` or `Write(src/**)` for a file as a `.gitignore` line reads it from the working directory (`//` from the root, `~/` from the home directory), a tool's name alone for any call of it.

Each hook gets the event as JSON on its input, in Claude Code's fields: `session_id`, `transcript_path` (the session's file), `cwd`, `permission_mode` (`default` under `--ask`, else `bypassPermissions`), `hook_event_name`, `tool_name` (Claude Code's name), `tool_input` (the call's arguments; a file tool's also with Claude Code's absolute `file_path`, and an edit of one replacement with its `old_string`, `new_string` and `replace_all`; an MCP tool's own, with `mcp_server.name`), after the call `tool_response` (`output`, `success`, a file tool's `filePath`, a shell's `stdout`) or `error`, and `duration_ms`; in a subagent, and for `SubagentStart` and `SubagentStop`, also `agent_id` and `agent_type`, its agent's name. A changed `file_path` or `old_string` in `updatedInput` is read back into Scramjet's `path` and `edits`. The hook runs in bash in the working directory, with `CLAUDE_PROJECT_DIR` the project's, as you and outside the sandbox; with `args` (Claude Code's exec form) its `command` is the program, given those arguments without a shell, `${CLAUDE_PROJECT_DIR}` in them replaced. It may run `timeout` seconds (600), and Escape stops it. Hooks matching a call run together, a hook in more than one group once. Any exit code but 0 and 2 without JSON, a timeout or JSON that does not parse is a notice, and the call goes on, unless the hook's `onFailure` is `"block"`; `systemMessage` is shown to you (but for the compactions' events, as in Claude Code). `async: true` runs a hook without waiting for it, what it says not read. On the full screen, a hook's `terminalSequence` (any event, any exit code) is written to the terminal between frames, as Claude Code writes it: a window title (OSC 0, 1 or 2), a desktop notification (OSC 9, 99 or 777) or a bell, through tmux's or screen's passthrough when one is between (tmux needs `set -g allow-passthrough on`); a sequence with anything else in it is ignored. Line mode, `-p` and ACP write none.

Command sets and Claude Code's plugins bring hooks too, as Claude Code's plugins do: a `hooks/hooks.json` in the set's or plugin's directory, the settings' shape under a `"hooks"` key (`{"description": "Lints", "hooks": {"PostToolUse": [ … ]}}`), runs after the settings' hooks for an installed set, a plugin turned on (Claude Code's files) and a `--plugin-dir` directory; a project's own sets under `.scramjet` are the project's hooks (below). Its hooks get `CLAUDE_PLUGIN_ROOT`, the set's directory, and `CLAUDE_PLUGIN_DATA`, a directory that outlives updates, made when a hook names it: for a plugin Claude Code's own (`plugins/data/NAME-MARKETPLACE`, `NAME-inline` for `--plugin-dir`), for a set `~/.local/share/scramjet/set-data/NAME`; in exec form `${CLAUDE_PLUGIN_ROOT}` and `${CLAUDE_PLUGIN_DATA}` in `command` and `args` are replaced, and in bash, quote them (`"${CLAUDE_PLUGIN_ROOT}"/check.sh`). The same handler in a set and in the settings runs for each. A `hooks.json` that does not read is named among the problems (`scramjet list`, and at the start), the rest of the session going on without it. A plugin's `plugin.json` `hooks` key and its `${user_config.*}` are not read.

A project gives itself hooks in `.scramjet/hooks.json` (`{"hooks": { … }}`, the shape of Codex's `.codex/hooks.json`) and in its own sets' `hooks/hooks.json`. They are the repository's, run as you and outside the sandbox, so they run only once you approve them for that project: until then, they are named among the problems at the start and do not run. On the full screen, Enter on one of them in `/hooks` approves all of the project's hook files as they are (or opens the file); the approval is remembered in `~/.local/state/scramjet/approved-hooks.json` by each file's digest, so a hook file added or changed since is not run until you approve again, and Enter on an approved one forgets the approval. They run after the settings' and the installed sets' hooks.

Claude Code's own settings files give hooks too, once `/settings` → Claude Code's files → Hooks turns them on (`claudeCode.hooks`, off by default): those of `~/.claude/settings.json` (or `CLAUDE_CONFIG_DIR`'s) are yours, run after the settings' hooks without asking, and those of the project's `.claude/settings.json` and `.claude/settings.local.json` are the project's, approved with its other hook files. Only their `hooks` are read, and the approval covers those alone, so what else Claude Code writes in them (`permissions`, …) does not ask again. A file that says `"disableAllHooks": true` gives none.

`/hooks` lists the hooks of the session, by event, each with its matcher, where it comes from (`settings`, `Claude Code`, the set's or plugin's name, or `project` with whether you approved it) and its command, after any problem in them; on the full screen a row's note says how long it may run, and Enter opens the file that gives it, read again once saved, or for a project's hook approves them first.

Claude Code's other events (`PostToolBatch`, `PermissionDenied`, …) and its `http`, `mcp_tool`, `prompt` and `agent` hooks, `asyncRewake` and a `shell` other than `"bash"` are not run: one warning at the start names those a settings file has, and the rest of it is read. `--bare` runs no hooks. Scramjet's own tools (`handoff`, `get_scramjet_user_input`, `create_pr`, …) run no hooks, and under `--ask` Scramjet's question, and the `PermissionRequest` hooks with it, come before `PreToolUse` hooks run, so their `allow` does not skip it.

## Themes, looks, banners and bottoms

`/settings` → Display → Appearance holds the theme, the look, the bottom, the banner and the working animation on a page of their own, with a sample session (a banner, a turn that fails a test, edits and passes it, a `!` command, a compaction, a notice and a running call, its status row running the animation) in the conversation's place: Enter or Left and Right step the look, the bottom, the banner and the animation, and the sample and the bottom show each at once; Enter on Theme opens the themes over the same sample. Escape goes back to the settings and the conversation, where it was.

The themes, chosen in `/settings` → Appearance or with `/theme` (`theme`; `/theme NAME` uses one by name):

- `scramjet-dark`, its light companion `scramjet-light`, and Pi's `pi-light`, each painting its own background and text color, so they look alike in every terminal. The default, and the one recommended, follows the terminal's background: `scramjet-light` on a light one, as the terminal answers or `COLORFGBG` says; `/settings` marks it `(recommended)` in Appearance's Theme row and its list.
- `terminal-colors`, the terminal's own 16 colors.
- Theme files in Scramjet 1's format, from `~/.config/scramjet/themes/`, the project's `.scramjet/themes/`, the files and directories of the `themes` setting and `--theme`. Beyond Scramjet 1's format, a theme's `colors` may hold a main `background`, which the full screen paints under everything, with the theme's `text` color over it.

The theme in use shows each save of its file at once; `/reload` reads them all again.

`/settings` → Appearance → Theme → New theme… makes one, while a sample session shows it:

- Choose 1–5 main colors and a harmony, and a dark or light background of its own or the terminal's (asked of the terminal, else as `COLORFGBG` says).
- Roll (R) until it is close, lock (L) the colors you like and roll again.
- Step toward the harmony (H) or the contrast (+/−), and make the background lighter or darker (Lightness).
- Move a main color up or down (Alt+Up, Alt+Down; the first tints the background).
- Undo (U) and redo (Shift+U).
- Tab lists every role (all 52 colors, each with its contrast and what it colors), where Left and Right make one follow another main color and `#` sets it to an exact color.

Enter names the theme and saves it in `~/.config/scramjet/themes/`; once it is in use, Edit NAME… in the same list opens it again, and saving it under its name replaces it. Another theme in use with exact colors (`scramjet-dark`, `scramjet-light`, `pi-light`, a file of your own) offers New theme from NAME…, which starts from its colors: each role keeps that theme's color until a roll or a step changes what it follows. So does `terminal-colors` in a terminal that says what its 16 colors are (Windows Terminal does; tmux 3.0a does not), starting from the colors it shows.

The look (the `look` setting, Appearance's Look row) is how prompts, reasoning, tool calls and replies are drawn. `/settings` marks the recommended look, banner and bottom `(recommended)` when it is the one chosen, and each row's line names it, so after trying others you can step back to it:

- `tinted`, the default and the one recommended: each prompt and call filled with the theme's background for a prompt and for how the call went, without sides, a rule above carrying the call and one below, inset a column, in the fill's state color (in a theme without backgrounds, a rounded card in the state's color, the call on its top edge).
- `panels`: each prompt and call on the theme's backgrounds (the default before 2.290.0).
- `classic`: after Claude Code's transcript: a `❯` before each prompt on its band, a `●` before each call in the color of how it went, `name(arguments)`, its output under a `⎿`, and a `●` before each reply.
- `rails`: a rail beside each block, a call's in the color of how it went.
- `margin`: a column of labels down the left: who speaks, a call's tool in the color of how it went, the kind of notice.
- `cards`: after Gemini CLI's: a `>` before each prompt on its band, a rounded card around each call with its glyph, tool and time on the first row inside, a neutral border once it ended (the warning color while it runs), reasoning beside a `│`, and a `✦` before each reply.
- `ribbons`: as `tinted`, its rules the fill's full width.
- `outline`: a log of actions, as Codex shows them: each prompt on a band, a command after a `$` (another tool after a bold verb) with its output under it at the left edge, then `✓` or `✗` in the color of how it went and how long it ran, a `•` before each reply, and a line saying how long a turn worked.
- `timeline`: one spine down the conversation, as `git log --graph` draws it, with a node on it for each prompt, reply and call, a call's `○`, `●` or `✗` in the color of how it went.
- `mono`: no color but a failure's red: a call's `○`, `✓` or `✗` and the rail beside its output, dashed while it runs and heavy once it failed, say how it went, so it reads the same in any theme.

The banner is `header` by default, the one recommended, its name and version underlined by a contrail in the theme's colors ending in `▶`; Appearance's Banner row also offers `plain` start lines, `card` and `logo`, Scramjet's logo (the `banner` setting). Ctrl+O expands them to every key and what was loaded.

The bottom of the screen (the status row, the prompt and the footer; the `bottom` setting, Appearance's Bottom row):

- `bar`, the default and the one recommended: `pi`'s prompt over a status bar, where the session is, then the output rate, the context's fill with a gauge, the cost and the model after a mark in the thinking level's color, with no background behind them.
- `pi`: the original bottom, with the session's token counts on its second footer row (the default before 2.290.0).
- `boxed`, after Gemini CLI's input and footer: the prompt after a `>` in the thinking level's color on its band, with half a row of the band above and below (rules in that color in a theme without backgrounds), each dialog in a rounded box with its title inside; under it the footer's parts in labelled columns across the screen (`workspace`, `session`, `/sandbox`, `/autopilot`, then `/model`, `context`, `output`, `cost`), or where those take more than two rows of them, the values alone, wrapped onto more rows rather than cut.
- `composer`: as Codex's, the prompt or a dialog on the prompt's background (between rules in a theme without backgrounds), the prompt after a bold `›` in the thinking level's color, the output rate, the context's fill, the cost and the model on the row under it, where the session is under them.

All but `pi` leave out the session's token counts and `auto`, which `/usage` and `/status` show. Every bottom shows the branch's open pull request after the branch, as `PR #N`, when the project's `origin` is on GitHub and `gh pr list` finds exactly one open from the branch; nothing when `gh` is missing or signed out. It is looked up again at the start, when the branch changes and after each turn or command.

The working animation (the `animation` setting, Appearance's Animation row) is what moves in the status row while the agent works, in the full screen and in line mode, in the room the row has: the mark's cell and the space after it, or the text's own cells. The text is where `braille` puts it, after those two cells, in every one:

- `orbit`, the default and the one recommended: a dot lapping a racetrack: up a braille cell in the space before what the agent does, along it as a bright head with a fading tail, down a braille cell in the space after it, and back in the text's color.
- `braille`: Scramjet's braille spinner, the default before 2.487.0.
- `shimmer`: a wide bold highlight in the accent sweeping across what the agent does (`Running`, `Thinking`), not its seconds, with no mark before it.
- `drop`: a dot falls down the mark's cell, splashes, and a ripple of brightness runs out through what the agent does, fading with distance; then it rests.
- `tide`: a faint tint fills the background behind what the agent does from the left, its edge soft, then drains; the text does not move. It needs the theme's exact colors and background: with the terminal's own, it is `braille`.
- `trace`: a heartbeat line scrolling through the mark's cell and the space after it, the newer bright, the older faded.
- `sand`: grains fall one at a time down the mark's cell and pile up; full, it empties from the top as the text glows once.
- `typing`: a reverse-video caret walks through what the agent does, each letter lit as it passes and fading back; at the end it blinks twice and starts again.

The fades blend where the theme's colors are exact; in the terminal's own palette they step between the two colors. While a request waits to be retried, each moves in the warning color alone.
