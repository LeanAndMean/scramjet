# Interface decisions

The user's decisions on the screen, keys and looks, moved out of [DESIGN.md](DESIGN.md) and [DECISIONS.md](DECISIONS.md) once built, on 2026-12-10, to keep both within the tools' read limit; they stand as decided, and DESIGN.md keeps a line for each under its heading. The themes and the theme editor are in [THEMES.md](THEMES.md), the sandbox's screen in [SANDBOX.md](SANDBOX.md).

## Copy, paste and keys (2026-11-04)

User decisions from the second `/rs:steer` of 2026-11-04. Copy and paste are used constantly, so they come first.

- **One executable, nothing else to install.** Clipboard access is built into scramjet-rs (for example talking to X11 or Wayland directly, as the `arboard` crate does; `pbcopy` and `pbpaste` on macOS; Windows' own PowerShell under WSL). Tools such as `xclip` or `wl-paste` are fallbacks, not requirements. Requiring other software is a last resort, if there is provably no better option.
- **Nothing that alarms endpoint security, and no stray files.** No compiled code and no encoded commands. Under WSL: a warm PowerShell process that only calls the built-in `System.Windows.Forms.Clipboard`. Scramjet's warm reader compiles C# with `Add-Type` at each start, leaving randomly named DLLs in Windows' `%TEMP%` that endpoint security flagged (Scramjet issue #642).
- **No OS-level input monitoring** (focus tracking, global key listeners), as an agent once proposed for Command+C in Scramjet: it is fragile across sleep and many processes. macOS terminals handle Command+C and Command+V themselves and send the program nothing (Command+V works because the terminal pastes the text), so no program can see Command+C.
- **Copy-on-select**, a setting, on by default on macOS only: a completed mouse selection is copied, so Command+V works anywhere afterwards (Scramjet issue #643). Elsewhere, right-click copies a selection and pastes without one, and Ctrl+C copies a selection, as today.
- When no clipboard route works, say once which key pastes through the terminal itself. Each terminal's quirks (Windows Terminal, Apple Terminal, iTerm2's `ReportRightClick`, xterm, VTE terminals such as Raspberry Pi OS's) are documented in this repository.
- **Key remapping**, as Codex's `/keymap`: `/hotkeys` lists every key and also changes one (press the new key; conflicts shown), saved to a keybindings file; `/keybindings` (Claude Code's name) and `/keymap` open it. It is also the fallback where a terminal keeps right-click or a key to itself.
- **Keys that select move as in an editor, in the prompt and the conversation alike** (third steer of 2026-11-16): Shift+Left/Right and Ctrl+Shift+Left/Right carry on across wrapped rows and on to the next or previous line, never stopping at a screen row's edge; Shift+Home/End go to the ends of the screen row in a wrapped line, as VS Code does.
- **Effort levels stay as they are**: the UI offers only the levels the model lists, the footer shows the level sent, and the level chosen is kept and fitted to each model, so switching back restores it. With more providers, the levels come from each provider's model list.

## Session chains (2026-11-05)

User decisions of 2026-11-05. Next steps that start a fresh session link sessions into a chain (a `/rs:loop` run is one), but nothing records that link, so `/resume` cannot show a chain again. Scramjet has the same gap: its fresh-session dispatch passes no `parentSession`.

- **Save the link.** A session started by a fresh-session next step names the session it came from in its header, as `parentSession`, as forks do. Pi's handoff example does the same for a new session that copies nothing. The header also marks that a next step started it, so a continuation can be told from a fork. The earlier session's next-step record names the new session's file.
- **A chain can be seen in `/resume`** (user decision, 2026-11-07), in three forms one key cycles through, the last one used remembered: flat, the default so that users who do not know chains are not confused, each step showing its `completed` summary in place of its first prompt and a `chain 11/12` mark; threaded, each step under the one before, as forks are; folded, one row per chain that Right or Enter opens into its steps, newest first, and Left closes.
- **Resuming shows the earlier sessions.** Resuming a session of a chain shows the sessions before it above its own conversation. While a chain runs, a fresh-session step likewise keeps what came before on the screen instead of clearing it. One collapsed block per earlier session (its command, its `completed` summary, when it ran); Ctrl+O opened them all with everything else until the steer of 2026-12-16 set them apart (item 169, [design](DESIGN.md#cut-a-chains-earlier-sessions-apart-ctrlq-on-windows-and-copying-the-other-form-steer-of-2026-12-16)).
- **For display only.** Earlier sessions never enter the model's context: a fresh session stays fresh.

## Usage (2026-11-06)

User request at the second steer of 2026-11-06, polish rather than a priority. `/usage` (Claude Code's name) opens a view of what the user has used and has left: subscription quota for subscription providers (Copilot's premium requests, ChatGPT's windows), spend and rate limits for pay-per-token ones, for the current provider by default and the others one key away. Each provider's quota is read its own way; packages report their providers'. Its history across sessions comes from the timing recorded in each session. Unknown usage stays unknown, as elsewhere.

Less is more (user decision, 2026-11-07, after seeing 0.77.0's view as a wall of tables that gave little insight). The view answers three questions at a glance: how much is left (each quota window as one bar with its reset and whether it lasts at this pace), what was spent (today, this week, the last 30 days, with the change from the 30 before), and what drove it (the top models by share, the costliest session). Everything else (cache shares, speed percentiles, daily and weekly charts, sessions by size, the per-period table) is dropped or kept behind a details key. The sketch the user approved:

```
Usage · ChatGPT                                    ◂ All · ChatGPT · Copilot · Company ▸

  5-hour   ████████░░░░░░░░░░  41%   resets in 2h 10m
  Weekly   ██░░░░░░░░░░░░░░░░  12%   resets Tue 07:26 · on pace to last the week

  Today $1.20   This week $8.40   Last 30 days $31.10   (up 40% on the 30 before)

  Most of it went to   claude-opus-5-5  $26.80 (86%)   gpt-6-luna  $3.10 (10%)
  Costliest session    "/rs:loop sandbox" yesterday, $4.10

  d details · Tab provider · Esc close
```

## What the context holds, shown (2026-11-17)

User decisions from `/rs:steer` on 2026-11-17. Hiding what the model is given keeps users from troubleshooting it:

- **`/context`**, as Claude Code's: how much of the window each part takes (Claude Code 2.1.259's categories: system prompt, system tools, MCP tools, custom agents, memory files, skills, messages, free space, autocompact buffer; Scramjet's counterparts, its command listings included), with the items under each. Sizes are estimated from each part's text and scaled to the last request's reported total, said to be estimates; no requests are made to count them.
- **`/system-prompt`**: a full-screen viewer of the instructions exactly as the last request sent them (before any request, the next one's, said so), each part marked (the opening, each context file with its path, the listings, identity, environment), then the tool definitions. It scrolls (arrows, PgUp/PgDn, Home/End), its text can be selected and copied, and Escape closes it, leaving nothing in the conversation. `/context`'s system prompt row opens it too. Ctrl+O is unchanged: the prompt is too large to expand inline.
- **The README is a front page** for users: Scramjet 2's own logo at its top (the user's, "scramjet" with a red "RS"; steer of 2026-11-17, second, replacing Scramjet 1's), a pitch, what Scramjet 2 does, a short status (the section release notes take), install and first run, a short way over from Scramjet 1, Claude Code or Codex, and installing a command-set repository with Mach 12 (`LeanAndMean/mach12`) as the example and link. The reference detail moves into user guides under `docs/guide/`, nothing lost. Its draft is shown to the user at a steer before it is pushed.

## Selecting by page, /settings' headings and /resume (2026-11-18)

User decisions from the second `/rs:steer` of 2026-11-18:

- **Shift+PgUp/PgDn move a selection's end a page,** in the conversation and the prompt, as standard editors do, so a long stretch of the conversation can be copied without holding Shift+Up. Not Ctrl+PgUp/PgDn.
- **`/settings` shows its rows under headings in one list,** as `/login` and `/model`'s all-models list do, and typing filters them, as Claude Code's `/config` does. Not two levels or tabs, which hide rows.
- **`/resume` opens fast:** the loaded sessions are kept while the list changes view, files are read in parallel, each file's summary is cached by its size and modification time, and the list opens at once with the newest sessions while the rest are read (the recent ones are almost always the one chosen).
- **WSL interop stays open** in turns with the credential stores hidden: Windows programs keep working there, and the docs say the hiding does not cover what they read through `\\wsl.localhost\`.

## /clear (2026-11-19)

User decision from `/rs:steer` on 2026-11-19: **`/clear` (`/new`, `/reset`) lands on the screen `scramjet` opens with:** the launch banner and nothing else, not "New session started" and the session file's path (`/status` has the path). Line mode prints the plain banner. Notices shown only at start (the update check, import offer) are not repeated.

## The draft and its undo (second steer of 2026-11-24)

User decisions from the second `/rs:steer` of 2026-11-24, after the user saw that users may type for 20 minutes and lose it all: by exiting (Ctrl+C twice, or Ctrl+Z taken for undo, which suspends), or by clearing the editor with Ctrl+C.

- **A draft survives.** The unsent prompt is saved with its session a few seconds after it changes and at every exit, and a resumed session starts with it.
- **Undo reaches and goes back far enough.** Undo has a default key in Windows Terminal and Ctrl+Z on native Windows, and redo exists. Several steps back work; the history is bounded, and kept with the draft across a restart. Its size and grouping are the loop's.

## Quoting, editor keys and GPUs in the sandbox (second steer of 2026-11-28)

Agreed (user decisions):

- **Quote a selection into the prompt:** with text selected in the conversation, Ctrl+Q copies it (as a right click does, markdown included) and inserts it into the prompt at the cursor, each line prefixed `> ` (blank lines `>`, so a multi-line selection stays one CommonMark quote with its lists and code fences), then a blank line, with the cursor placed to reply; the selection clears. Without a selection it does nothing. Remappable as any action.
- **Ctrl+Z undoes and Ctrl+Y redoes on every platform**, as Windows editors do: suspend loses its default key on Linux, WSL and macOS (still remappable; Claude Code, Codex and Pi suspend on Ctrl+Z) (yank, first moved to Alt+Y, was dropped at the third steer of 2026-12-01: undo covers it). Ctrl+_ / Ctrl+Shift+-, Ctrl+- and Ctrl+/, and Ctrl+6 stay as further keys, named in no hint (Ctrl+- and Ctrl+/ arrive as themselves only under key reporting, and Ctrl+- not where the terminal zooms; steer of 2026-12-02). Ctrl+Shift+Z is not offered: without the kitty keyboard protocol it reaches the program as Ctrl+Z.
- **The sandbox reaches the GPUs:** its own `/dev` binds in whichever GPU devices exist, in both modes, with no setting; the sandbox contains files and the network, and the security notes say GPUs are reachable.
- **`scramjet update` with no installed packages** says how many command sets load from local directories and that it leaves them alone, rather than only the install hint.

## Keys that work in every terminal (third steer of 2026-12-01)

Item 137 is redesigned. 2.458.0 hides, per terminal, the default keys that terminal keeps, which rests on recognizing the terminal from its variables (missed over ssh, in conhost, and when a terminal's settings were changed) and still leaves actions with no key that arrives. Instead:

- Every action has at least one default key that every supported terminal delivers, and hints name it; other keys stay as conveniences.
- Scramjet asks the terminal for full key reporting (the kitty protocol, falling back to xterm's modifyOtherKeys), as Scramjet 1 does, so modified keys such as Shift+Enter and Ctrl+Shift+P are told apart where the terminal supports it.
- A per-terminal table stays only where no single key can serve (image paste: Ctrl+V on a Mac, Alt+V in Windows Terminal), and for `/hotkeys`' note of why a key is kept. Keys the user set in `keybindings.json` are never hidden.
- Yank (`tui.editor.yank`, `tui.editor.yankPop`, Alt+Y) is dropped: undo and redo cover it (user).

Investigate first, change no default key before the user signs off: the user approves the exact key changes at a steer before they are built (user). Signed off at the fourth steer of 2026-12-01: the proposal in `docs/TASKS.md` (item 137), with Ctrl+S, and Tab during a turn when it completes nothing, queuing a follow-up, and Ctrl+L, the model list, counting as previous model's universal key.

## Transparent without overwhelming (fifth steer of 2026-12-01)

The user's principle for what the interface shows: be as transparent as possible about what the harness is doing, without overwhelming the user. What is shown, and when, follows what is useful to the user then, and a state that is nearly always the same shows only as its exception (a mark when auto-compaction is off, none while it is on). The footer is the example: the project's directory tells several Scramjets running side by side apart at a glance (the first message would not, and is long); the context's fill changes how the user drafts and acts, above all near the limit; the model and effort change with the work, so they always show; tokens per second is the one exception, short and useful for diagnosing and comparing providers. Taking any of them away harms the experience. The launch banner's lists of the context files (`CLAUDE.md`, `AGENTS.md`), command sets and skills by name build an understanding of what the harness loaded: a design does not trade that function for form (counts in place of names, cards that pass for the harness's own blocks). New interface is judged against this.

The launch banner (same steer): `header` stays the default with all it shows, and gains a trail under its name (since 2026-12-02; [THEMES.md](THEMES.md)).

## The looks kept, and the defaults made clear (fourth steer of 2026-12-04)

Agreed, after the user tried 2.476.0's build and found the looks after their models (2.472.0–2.476.0) bland and little changed:

1. **Items 83 and 86 settled:** every look, bottom and banner stays, under its name today, for now: nothing dropped or renamed (the names are neutral by the trademark research, [THEMES.md](THEMES.md)). The five after their models stay as the pass left them: no color given back, no calls folded as their models' main views fold them.
2. **No other look in Flightdeck for the time being:** its page keeps drawing `tinted` (and `panels`), any other look as `tinted`, as it does since its steer of 2026-11-30.
3. **Item 146, the defaults made clear:** a user who tries other looks should not lose track of the recommended one. Where the look, bottom and banner are chosen (`/settings`' rows and their descriptions, which list the choices naming none the default today, `src/agent_cli/settings.rs`), and the theme where it has one, the default is marked as the one recommended, so the user can go back to it; the guides say it too. The loop decides the details, each a `Choice:`.

## Polishing the interface (fifth steer of 2026-12-04)

The user asked which parts of the interface could still be improved; of the loop's list (screens of `tinted` with `bar` in a scripted session), they agreed to these, in the order the loop sees best:

1. **Item 147, the approval as a dialog:** under `--ask`, a call that needs approval opens the select dialog a question uses (`Allow bash: seq 1 30 | sed …`, then allow once, allow all until exit, deny), y, n and a still answering it; once answered, the call's card shows only a quiet outcome ("allowed all until exit"), where today the raw `Allow? [y/N, a = allow all until exit]` prompt and its answer are printed inside the card, off its fill. A card waiting on the approval no longer shows empty while the question is elsewhere.
2. **Item 148, errors that say where they came from, without hiding anything.** The user's rules (from fighting a model over it in Scramjet 1): an error that hides too much is useless, as the user cannot tell what went wrong, whether it is the provider or Scramjet, whether it was retried or whether the errors differed, nor report it where it belongs; one that shows a wall of detail hides the problem. Scramjet 2's errors are about right today and are said at each occurrence: keep that. (b) The error line names the provider and model that answered. (a) Where the body is a provider's standard error shape (`{"error":{"message":…,"type":…}}`, Anthropic's, OpenAI's), the message and its type show in place of the JSON (`HTTP 503 Service Unavailable: The service is busy. (overloaded_error)`); a field not recognized stays, as JSON, a body of any other shape shows raw as now, and nothing is ever replaced by "unknown". A copy, and Ctrl+O, still give the whole original body, for the user to paste into a report.
3. **Item 149, subagent cards** brought up to the default look's polish and easier to understand (they render as Scramjet 1's tool did, `src/agent_cli/children.rs`, naming the agent three times, the task and the model twice, `[Effort:medium]`, `(user)`, `⏳`, `(running...)`, `R12k`): one heading, the agent's name as its title and its model and effort at the right, muted, with the running time as other calls have it; the task once, under it; the child's calls drawn as the look draws calls (glyph, name, arguments), indented, the latest few, then its reply; usage in words (`3 turns · 3.3k in · 930 out · 12k cached`, and the cost where known); parallel tasks a row each (glyph, name, short task, time or state) while they run, expanding to the full form; a chain's steps numbered; a failure in the error color under the task, "Before it failed:" for what came before. Reworked at the sixth steer (item 152, below): the rows while parallel tasks run hid their calls.
4. **Item 150, the working animation:** a new setting, in `/settings`, of several animations for the status row's spinner, for ideation: `braille` (today's, the default), `contrail` (a short `━━▶` in the banner's trail gradient, moving or pulsing), `pulse` (a dot fading between muted and accent), `shimmer` (a highlight sweeping across the status text, near Codex's), `scan` (a small bar sweeping back and forth) and `still` (a static mark, for no motion). Not Claude Code's or Gemini CLI's animations. The user sees each run while choosing, before leaving `/settings`. The loop decides the details, each a `Choice:`. Changed at the sixth steer (item 153, below): contrail, pulse, scan and still go, six others come.
5. **Item 151, an Appearance submenu:** Theme, Look, Bottom, Banner and the animation on a page of their own in `/settings`, which shows the theme editor's sample session (`sample()`, `src/agent_cli/theme_editor.rs`) in the conversation's place and redraws it, with the bottom, as the selection moves (built as a value changes, Enter or ←→; kept at the sixth steer), so a user with no session on screen sees each in context; the defaults marked (146). The settings' names (`theme`, `look`, `bottom`, `banner`) stay.
6. With 146: `/settings`' hint row says `Enter or ←→ change`, not `Enter change · ←→ change`.

Kept or dropped: a code block's fences stay shown, with the language after the opening one (every language alike, as Scramjet 1's; the user likes seeing the language); the status row's text (it says `(Esc to interrupt)` while working, the hint giving way to `Esc to go back` while scrolled); the startup banner's listing (a matter of style, not polish); the `bar` footer's right-aligned second row (its designed wrap below about 140 columns); body text's contrast (users make their own themes).

## Subagent cards that show their calls, and six animations (sixth steer of 2026-12-04)

After trying 2.482.0's cards on scripted chain and parallel calls, agreed in this order:

1. **Item 152, subagent cards that show what the children do.** The user watches a subagent's tool calls as they happen, to interrupt one doing something they don't like; thinking and texts other than the final reply matter less (Ctrl+O shows them). 2.481.0 hid a running parallel call's calls behind a row per task, listed a chain's steps only once each started, and set children apart only by a small row at the body's indent, where Scramjet 1's `─── name` rule delimited them better. Now:
   - Each child among several has a heading in the card's own form, inset one column, a smaller version of the card's heading rather than a nested card (nested boxes and fills crowd the card): ` ─ ✓ 1. scout ──── gpt-6-luna · medium · 2.1s`, its glyph, a chain's step number, the agent, then muted at the right its model, effort and time; under it the task at two columns, the calls at four, then the reply once the child ended.
   - While children run, each shows its task's first line and its latest calls live (three each among several, five for one subagent), the running call with its own time, in place of 2.481.0's rows per task; thinking and texts between calls only under Ctrl+O.
   - Every chain step and every parallel task is listed from the call's start, from its arguments, a step not yet started marked `·` and `waiting`, its details filled in as it runs.
   - The loop decides the details, each a `Choice:` (such as the rule ending one column in from the right too, and the form in looks whose call heading is not a rule: classic's `● name(…)`, outline, panels).
2. **Item 153, the animations:** `contrail` (tacky), `pulse` (too subtle), `scan` (tacky) and `still` go; `shimmer` stays without its static accent mark, its subtle color shift kept; `braille` stays the default until there is something better. Six more, each in the status row's room (its mark's cell and the space after it, or the text's own cells), implying motion with foreground and background colors, braille dots or ANSI attributes:
   - `orbit` (the user's idea): laps of a racetrack. A braille dot with a short tail turns up through the mark's cell and runs into the text as a highlight with a bright head and a tail fading behind it (showing its direction, where shimmer's is even), through what the agent does; it turns down through a braille cell in the space after it and runs back to the start, the return lap possibly glinting in the text's color rather than the accent.
   - `drop`: a dot falls down the mark's braille cell (`⠁⠂⠄⡀`), splashes (`⣀`), and a ripple of brightness spreads out through the text, fading with distance, then rests.
   - `tide`: a faint accent tint fills the background behind what the agent does from the left, its edge blended, then drains; the text does not move. It needs exact colors; a palette theme draws braille.
   - `trace`: a small heartbeat line in two braille cells scrolling, its newest column bright, older ones fading, as if drawn as one watches.
   - `sand`: grains fall one at a time down the mark's braille cell and pile up (`⡀ ⣀ ⣄ ⣤ … ⣿`); full, it empties from the top and the text glows once.
   - `typing`: a reverse-video caret walks through what the agent does, each letter lit in the accent as it passes and fading back; at the end it blinks twice and goes back to the start. Reverse video works in every terminal.
   While a request waits to be retried, each moves in the warning color alone. The loop decides the details, each a `Choice:`.

## The animations' room, and a running subagent's time (steer of 2026-12-05)

After trying 2.484.0's animations, agreed in this order:

1. **Item 154, the animations' room:** every animation keeps the text where braille's is, after the mark's cell and its space: shimmer, tide and typing leave those two cells blank rather than starting the text at the row's first column. `orbit`'s left turn takes one cell, the space just before the text, mirroring its right turn in the space just after it (the first column blank), where it climbed through two. `shimmer` is too subtle: make it plainly visible (a wider highlight, more of it at the accent); the loop decides how, each a `Choice:`. The removed names (`contrail`, `pulse`, `scan`, `still`) are no longer read as braille: only the user had tried them and their settings name `braille`, so an old name is an unknown value like any other.
2. **Item 155, a running subagent's time:** a running child's heading shows its time live, refreshed with the running call's clock, rather than only once it ended.

Kept: a running child's latest text stays under Ctrl+O until it ends. A child's text reaches the parent only per completed response, so a text shown while it runs is one between calls, never a reply in progress; streaming a child's reply as it comes is not agreed.

## Orbit the default animation (steer of 2026-12-07)

**Item 157:** `orbit` becomes the default working animation and the one `/settings` recommends, in place of `braille` (which stayed the default "until there is something better", item 153). It draws with every theme, palette ones included. A setting that names an animation keeps it; the user's own already names `orbit`. `braille` stays, under its name.
