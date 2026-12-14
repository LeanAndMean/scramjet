# Command sets

[Back to the README](../../README.md)

## What a command set is

[Concepts, and a first command set](concepts.md) introduces commands, agents, skills, next steps and other commands' instructions, and builds a set step by step; this page is the reference.

A command set is a directory of commands (`commands/<name>.md`), agents (`agents/<name>.md`) and skills (`skills/<name>/SKILL.md`, as a Claude Code plugin's), named `<set>:<name>` after its `set.yaml`'s `name` (else the directory's); Scramjet 1's `<set>:<name>.md` files work too. `scramjet list` shows the sets and skills loaded here, with any problems, and `scramjet lint --strict DIR` checks a set before you use it. An agent file's frontmatter, as Claude Code's, gives its `name`, `description`, `tools` and `disallowedTools`, `isolation: worktree` (subagents in [Configuration](configuration.md)) and `model`: the model its subagents run on in place of the main agent's, as `--list-models` names it (`provider/id`, or the id alone), such as a cheaper one for an agent that only searches. A set's `hooks/hooks.json` runs hooks, as a Claude Code plugin's does ([hooks](configuration.md#hooks)).

A set ships scripts its commands and agents call by naming them under `${CLAUDE_PLUGIN_ROOT}`, which Scramjet replaces with the set's directory, as Claude Code does in a plugin's commands: `Run ${CLAUDE_PLUGIN_ROOT}/scripts/check.sh $1` runs the set's own `scripts/check.sh` wherever the set is installed. The directory is written with `/` on Windows too (`C:/Users/…`), which Git Bash and PowerShell both read; whether the script itself runs there is the set's to make sure.

One comes with the program: `scramjet`, with `/scramjet:troubleshoot`, `/scramjet:bug` (typed as `/bug`, `/feedback` or `/report-issue`: it drafts an anonymized issue about Scramjet for `LeanAndMean/scramjet` and shows it whole before it is posted), the agents `scramjet:explore` and `scramjet:general-purpose` and agents for writing and reviewing commands, the skills `writing-scramjet-commands`, `setting-up-command-sets` (a new set's repository: its layout, and its versioning, Claude Code compatibility and license recorded in its `CLAUDE.md`) and `reading-past-sessions` (where Scramjet, Scramjet 1, Pi, dreb, Claude Code, Codex, GitHub Copilot (in VS Code and its CLI), Gemini CLI, Cursor, OpenCode, Cline and Posit Assistant keep a project's sessions, and the fields that matter) (a release writes its files, and the README the agent reads about Scramjet, under `~/.local/share/scramjet/builtin/`; a set you install under the name `scramjet` replaces it).

## Installing them

```sh
scramjet install git:github.com/LeanAndMean/mach12           # Mach 12's command sets, from git
scramjet install git:github.com/LeanAndMean/scramjet-workflows  # seven other tools' workflows as sets
scramjet install git:github.com/USER/REPO                     # the sets in a git repository
scramjet install ~/work/my-set                               # a command set, by reference
scramjet install ~/work/my-package                           # a package: its sets, skills and themes
scramjet install ~/Downloads/tool-1.2.0-x86_64-linux.tar.gz  # a package's archive (.tar.gz or .zip), or an https:// URL of one
scramjet update                                              # pull the packages not pinned to a ref, then update the program
scramjet remove git:github.com/USER/REPO                     # delete a package's clone
scramjet remove my-set                                       # a set installed by reference, by its name
```

Install one by reference with `scramjet install DIR` (when DIR is not a set, the sets it holds, found as in a git package below; written with `~` for your home directory, so the settings serve another machine), or those of a git repository with `scramjet install git:github.com/USER/REPO[@REF]` (or `git:git@github.com:USER/REPO`, or an `https://`, `ssh://`, `git://` or `file://` URL): it is cloned by `git`, with your SSH configuration and credential helpers, into `~/.local/share/scramjet/git/`, and its sets are its top directory when that is a set, else the sets at its top and, deeper, those with a `set.yaml`. A session's start clones a package not cloned yet (not with `--offline` or `SCRAMJET_OFFLINE` set). A ref pins it; `scramjet update` pulls the others, and `scramjet remove REPO` deletes the clone. `scramjet remove` takes a set installed by reference by its name (its `set.yaml`'s, or its directory's) or its directory, and a package by its directory or repository.

[Scramjet workflows](https://github.com/LeanAndMean/scramjet-workflows) holds seven sets that carry other tools' workflows (GSD Core's, Archon's, Superpowers', Spec Kit's, Compound Engineering's, OpenSpec's, and one inspired by BMad Method) with only commands, next steps and agents: unofficial adaptations, tried and checked as demonstrations of what a set can carry, not maintained long term.

A package can also come as an archive, for those who cannot reach its repository: `scramjet install FILE` takes a `.tar.gz` (or `.tgz`) or `.zip`, and `scramjet install URL` downloads one from a public `https://` address. It is unpacked into `~/.local/share/scramjet/archives/NAME/` and installed as a package, its programs coming in it (none is downloaded). NAME is the archive's one top directory when all its files are in one, else the file's name (also when that directory is `package`, `dist`, `release`, `build` or `out`, or a set's `commands`, `agents` or `skills`, which then stays in the package), each without the version and platform after it: `tool-1.2.0-x86_64-linux.tar.gz` is `tool`. Installing it replaces what is installed under the names of the sets it brings: the archive installed before, or the same package from git (its clone deleted) or a directory (left as it is). An archive whose paths lead out of its folder, or that holds links, is refused. To update one, install the newer archive; `scramjet update` downloads again only those installed from a URL. `scramjet remove NAME` deletes the unpacked files.

A site that installs Scramjet for its users (a cluster's module, a shared directory) can offer packages without writing their settings: `SCRAMJET_PACKAGES` names the packages' directories, separated as in `PATH` (`:`, on Windows `;`), so that a modulefile can `prepend-path` them. Each is read as a package installed from a directory, its programs already in place, and a directory that cannot be read is a warning at the start. One of yours named as the directory, or bringing a set of the name of one it brings, is loaded instead; `scramjet list` and `/settings` mark the site's `(site)`; `scramjet update` and `remove` leave them to the site; and the settings' `disabledPackages` turns one off, by its directory's name or a set's it brings: `"disabledPackages": ["tools"]`.

A package builds nothing: `install` names the programs it runs (`providersCommand`), and takes a program its `models.json` names in `release` (`{"repository": "OWNER/REPO", "program": "bin/tool"}`) from that GitHub repository's release of the clone's newest `vX.Y.Z` tag, through `gh`: the archive `tool-X.Y.Z-ARCH-OS.tar.gz` (as `update self`'s, e.g. `x86_64-linux`, holding `tool`, or `tool.exe` on Windows), checked against the release's `SHA256SUMS`, unpacked to `bin/tool`; `update` takes a newer tag's.

## Running commands

`/<set>:<command> args` runs a command. Each run, and each `get_command` of it, reads the command's file as it is then, so an edit takes effect without `/reload`; a new command needs `/reload`. A command runs until the agent hands off with `completed` (the `handoff` tool) or you agree to abandon it. Outside a command, the agent hands off the commands it recommends running next, for you to accept or dismiss; the handoff ends its turn.

When it finishes, it may recommend next steps: you choose one (Left/Right picks the model it runs with, Shift+Tab the effort, Tab whether it starts a fresh session, marked `(fresh session)`); a step that is plain text rather than a command is sent as your prompt, and Tab on it puts it in the editor to change first. Or an edge set in `/settings` (Next steps) continues automatically, and `/autopilot on` takes the recommended one after 3 seconds. The publication tools (issues, pull requests and comments on GitHub, through `gh`) show the exact payload for your approval unless your setting in `/settings` → Publishing, for the command or its whole set, lets it post without asking ([concepts](concepts.md#publications)).
