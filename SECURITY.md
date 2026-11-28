# Security

## Reporting a vulnerability

Report it privately, through [Report a vulnerability](https://github.com/LeanAndMean/scramjet/security/advisories/new) on the repository's Security tab. If that form is not offered, open an [issue](https://github.com/LeanAndMean/scramjet/issues) that says only that you have a security report, with no details, and you will be given a private way to send it. Say which version (`scramjet --version`), the system and how to reproduce it.

Fixes come in a new release; earlier versions get none, as `scramjet update self` takes the newest.

Worth reporting: a command, write or subagent reaching what the sandbox below says it keeps from it; a login's token or an API key sent to a server other than its provider's, or written where Scramjet's docs do not say; a release or update that Scramjet would install unchecked. Not a vulnerability by itself: the agent doing harm with the access it was given, as described next.

## What the agent can do

By default the agent's tool calls run without asking, and its commands run with your own access: they can read, change and delete whatever you can, use your logins (`gh`, `git`'s credentials, the ssh-agent) and reach the network. A model can be wrong, and text it reads (a file, a web page, a command's output, an MCP server's answer) can tell it to do something you did not ask for. Scramjet does not try to detect that. What limits the harm is what you let the agent reach:

- **`--ask`** asks before each command and each write or edit outside the project. It is a way to watch the agent, not containment: an allowed command can still do anything you can.
- **The sandbox** (`-s read-only` or `-s workspace-write`, `/sandbox`, or the `sandbox` setting) confines the agent's commands, writes and edits, on Linux and macOS.
- **`hideCredentials`** (`unattended` or `always`) hides common credential stores (`~/.ssh`, `~/.aws`, `~/.netrc`, …; `scramjet --list-credential-stores` lists them) and credential variables from the agent's tools, with or without the sandbox. It is `never` by default.
- **`blockReadsOutsideWorkingDirectories`** keeps the agent's reads to the project and what it needs to work, with or without the sandbox (on Windows only those of `read`, `grep` and `find`).

The `` !`command` `` lines of Claude Code's commands (`.claude/commands`), which run when you type the command's `/NAME`, run as the agent's commands do: in the sandbox when it is on, and after asking under `--ask`.

[The sandbox](docs/guide/configuration.md#the-sandbox) and [credentials](docs/guide/configuration.md#credentials) say how to set each up.

## What the sandbox guarantees

On Linux, commands run under Bubblewrap:

- **`read-only`:** commands change no file but in a private `/tmp` of the agent's own (each subagent has another), kept from one command to the next and removed when the agent ends; `write` and `edit` are refused everywhere else. Commands see only their own processes, never get the terminal, and cannot reach the session's sockets under `/run` (D-Bus, Docker's, WSL's way to Windows' programs) or WSLg's. The credential stores are hidden.
- **`workspace-write`:** the same, but the project and the directories you add (`allowWrite`, `--add-dir`, `/add-dir`) are writable. Commands can commit: the project's `.git` is writable but for its hooks and configuration (`.git/hooks`, `.git/config`), which stay read-only as its `.scramjet` and `.agents` do, so a command cannot change the project's commands and agents, nor add a hook or change Git's configuration in place (as `pre-commit install` or `git config` would). That keeps Git from being changed by mistake, not from being led elsewhere: see below. Where `.git` has no `hooks` or `config`, or one is a symlink, all of it stays read-only. `/add-dir .git` makes all of it writable.
- **`sandbox.network: false`:** commands reach no network: not the internet, the local network or this machine's own servers. It applies without the sandbox too, on Linux and macOS.
- **Subagents** run read-only and off the network whatever the main agent's sandbox is, unless `sandbox.subagents` says otherwise, and with the main agent's sandbox on they never write where it may not.
- **A cloned repository cannot loosen it:** what `/sandbox` changes for a project is kept beside your settings, never in the project.

On macOS, Seatbelt applies the same rules, but `/tmp` and `TMPDIR` are shared and kept. It passes the same checks on GitHub's macOS runners, but has not yet been tried by hand on a Mac.

## What it does not

- **It is off by default.** Without it, commands run as you do.
- **The network is on by default,** in the sandbox too: a command can send anything it can read to anywhere. With the network on, `read-only` means nothing is changed, not that nothing is read: commands read everything you can, but the hidden stores and `denyRead`'s paths.
- **Your own `!` commands and MCP servers run outside it,** with your environment and credentials: they are programs you chose, not the agent's.
- **The GPUs are reachable:** on Linux the sandbox's own `/dev` holds the GPUs' devices that exist (`/dev/dxg` on WSL, `/dev/nvidia*`, `/dev/dri`, `/dev/kfd`), in both modes, so commands can run CUDA or ROCm work, and through the GPU driver reach what it offers. On macOS Seatbelt's reach to Metal has not been tried.
- **Unix sockets are not blocked** (as in Codex). Those under `/run` and in `/tmp` are out of view, but a server listening on a socket commands can still see, in your home directory for example, acts for them with its own access.
- **Git's history is not protected:** in `workspace-write` a command that can commit can also reset a branch, drop a stash or delete objects, so what is not pushed can be lost.
- **Git still runs what the project holds:** with `.git/hooks` and `.git/config` read-only, your next `git` command in the project can still run a program a command left there, as Claude Code's sandbox allows too. Tried with Git 2.25, each ran a planted program at the next `git` outside the sandbox: a `.git/commondir` naming a directory with a configuration of the command's own; a `.git/HEAD` removed, so that Git takes the project's top directory, with a `config` there, for a bare repository; a `.git/config.worktree`, where the repository has `extensions.worktreeConfig` on; and a repository made inside the project, with its own configuration, added to the index as a submodule. The same holds for submodules' Git directories under `.git/modules`, and for hooks in a directory of the project that `core.hooksPath` names. As with the project's build scripts and tests, which you run too, the sandbox confines the commands while they run, not what they leave behind.
- **A project without `.git`** has none to protect: a command in `workspace-write` can create a `.git/config` whose settings run programs at your next `git` command there. On Linux the same holds for a missing `.scramjet` or `.agents`: a command can create one, with commands or agents the next session loads (`write` and `edit` refuse it, and on macOS commands cannot).
- **The instruction files stay writable:** in `workspace-write` a command can change the project's `CLAUDE.md`, `AGENTS.md` and `CLAUDE.local.md`, and its `.claude`: with Claude Code's files turned on, what a command writes there (a command whose `` !`command` `` lines run when you type it, an agent, a skill, a rule) is read by the next session. Only the top-level `.scramjet` and `.agents`, and `.git`'s hooks and configuration, are kept read-only.
- **On a drive that ignores case,** such as WSL's `/mnt/c`, a command reaches the project's `.git/hooks`, `.git/config`, `.scramjet` and `.agents` through other spellings of their names (`.GIT/HOOKS`, or Windows' short name `SCRAMJ~1`) and can change them; `write` and `edit` refuse those. The sandbox says so when it starts there, and `/doctor` too. Keep a project you sandbox on WSL's own disk.
- **On macOS** a hidden directory cannot be listed even where something in it is readable again, and a command that starts a new session with `setsid` can outlive Escape.
- **On Windows there is no sandbox for the main agent:** `--sandbox` is refused, and `hideCredentials` cannot hide files from commands there (Scramjet says so). Subagents' commands run at Windows' low integrity level, which keeps them from changing files on local disks but their own temporary directory; they still reach the network, WSL's files, network drives and the credential stores. Nothing there keeps commands off the network.
- **On WSL without the sandbox,** a Windows program a command starts (`cmd.exe`, `powershell.exe`) reads your Linux files through `\\wsl.localhost\`, those `hideCredentials` hides included. The sandbox keeps commands from starting Windows' programs.
- **Undo is not a backup.** Going back in the session tree does not undo the agent's changes to files. Use Git, a clone or a worktree.

## Credentials and data

Your logins and API keys are kept in `~/.config/scramjet/auth.json`, readable by you only. A login's token, or a key entered in `/login`, is sent only to the servers of its provider, or to one on this machine, and never over plain `http://` to another machine. Scramjet does not log them: a provider's error text is shown with the credentials its request carried taken out. Session files keep the whole conversation, with whatever the agent read or printed, secrets included. [Privacy](docs/guide/privacy.md) lists what leaves your machine and where everything is kept.

## Releases and updates

The installers and `scramjet update self` download a release from `LeanAndMean/scramjet` over HTTPS, check the archive against the release's `SHA256SUMS`, and replace the program only after the new one has run and said the release's version. The checksums come from the same release, so they catch a broken or truncated download, not a release replaced by someone with access to the repository. Releases are not signed.
