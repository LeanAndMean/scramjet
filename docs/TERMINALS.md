# Terminals

What each terminal does with copying, pasting, the keys scramjet-rs uses and its questions about the terminal's colors. The full screen reports the mouse to scramjet-rs (SGR mouse reporting) and takes pastes as bracketed pastes, so a terminal's own paste key always works, and its own right click and selection usually stop working while scramjet-rs runs. When scramjet-rs cannot read the clipboard, the first failed right-click paste names the terminal's paste key. When a terminal keeps a key for itself, the program never sees it: give the action another key in `~/.config/scramjet/keybindings.json` (`/hotkeys` names the actions' keys; the README, their ids), for example `{"app.message.followUp": "ctrl+s", "app.suspend": "ctrl+z", "tui.editor.undo": "ctrl+_"}`.

In the terminals below that it recognizes, scramjet-rs knows the keys each keeps by default (Windows Terminal, Apple's Terminal, iTerm2, xterm and VTE's, and macOS itself), and its hints name an action's first key that reaches it: Alt+V for an image in Windows Terminal, Ctrl+V elsewhere. `/hotkeys` lists only the keys that reach it, `(none here)` for an action left without one, notes on each action what is kept, and its printed list ends with every key kept. One it does not recognize is taken to keep none, as is any but Windows Terminal (known by `WT_SESSION`, which tmux keeps) from inside tmux, which sets its own `TERM_PROGRAM`.

Each entry gives the version and source it was checked against, and says what was not checked.

## Windows Terminal

Checked against version 1.24.12741: its `defaults.json` and the settings file it writes for new users (`userDefaults`, in `Microsoft.Terminal.Settings.Model.dll`), read on 2026-11-04. scramjet-rs knows it by `WT_SESSION`, which also gives 24-bit colors.

- **Paste:** Ctrl+Shift+V and Shift+Insert. Ctrl+V pastes as well when the settings file has it, as the one written for new users does (and this machine's, read 2026-12-01); then Ctrl+V never reaches scramjet-rs, not even with only an image on the clipboard (the user, 2026-12-01, on WSL). Alt+V always reaches it and pastes a clipboard image (checked 2026-11-04), so the hints name Alt+V there.
- **Copy:** Ctrl+Shift+C, Ctrl+Insert, and Enter while Windows Terminal itself has a selection. The settings file for new users adds Ctrl+C, which copies only when there is a selection and otherwise reaches the program.
- **Keys its defaults keep from scramjet-rs:** Alt+Enter (full screen; scramjet-rs: queue a follow-up), Ctrl+- (smaller font; undo, which Ctrl+Shift+- and Ctrl+/ do too: both reach it as `0x1F`), Ctrl+Shift+6 (a new tab; redo, which Ctrl+6 does too, reaching it as `0x1E`), Ctrl+Shift+P (command palette; previous model), and Alt+Up, Alt+Left and Alt+Right (move to another pane; restore queued messages, and move by word, which Ctrl+Left/Right and Alt+B/F also do). With one pane, Alt+Up, Alt+Left and Alt+Right reach the program, on WSL and native (the user, 2026-11-09).
- **Keys scramjet-rs counts as kept** (1.25.3131's `defaults.json`, read from its install directory through PowerShell on 2026-12-01, against scramjet-rs's default keys): Alt+Enter, Ctrl+-, Ctrl+Shift+6 (Ctrl+^), Ctrl+Shift+P, Alt+Shift+Left and Right, and Ctrl+V from the settings for new users. Alt+Up, Down, Left and Right move between panes only when there are several, so they count as reaching it. With these, queuing a follow-up has no default key there: `/hotkeys` shows `(none here)` and gives it one. Seen in a tmux pane with `WT_SESSION` set, 2026-12-01: the start screen's keys say Alt+V for an image and Ctrl+P alone for models, and leave out the follow-up's.
- **Undo and redo:** 1.25.3131's `defaults.json` (read 2026-11-25) binds Ctrl+- and Ctrl+Shift+6, not Ctrl+Shift+-, Ctrl+/ or Ctrl+6. On this machine's US layout `ToUnicodeEx` gives `0x1F` for Ctrl+Shift+- and nothing for Ctrl+-, Ctrl+/ or Ctrl+6, and the console in VT input mode turns those key events into `0x1F` (Ctrl+Shift+- and Ctrl+/) and `0x1E` (Ctrl+6): key events written into a console's input buffer and read back, 2026-11-25; not pressed in Windows Terminal itself. Native Ctrl+Z reaches scramjet-rs as `0x1A` since 2.329.0 (the standard library's read dropped it as the end of input, which ended the program).
- **Keys that select:** its defaults (its installed `defaults.json`, read 2026-11-08) keep Ctrl+Shift+Up and Down (scroll a line), Ctrl+Shift+Home and End (scroll to the top or bottom) and Alt+Shift+arrows (resize a pane), and leave Shift+arrows, Shift+Home, Shift+End and Ctrl+Shift+Left and Right to the program, so the prompt and the conversation select by character, line and word with those. Selecting by word with Alt+Shift+Left and Right does not reach scramjet-rs there. Shift+PgUp and Shift+PgDn reach it and select a page: 1.25.3131's `defaults.json` binds only Ctrl+Shift+PgUp and PgDn, to scroll its own page (read 2026-11-18).
- **Ctrl+Backspace:** it sends `0x08` (Backspace sends `0x7f`), which other terminals send for Backspace, so scramjet-rs reads a lone `0x08` as Ctrl+Backspace only where `WT_SESSION` is set and not over ssh, as Scramjet does (its `keys.ts`, read 2026-11-08); pressing it deletes a word on WSL (the user, 2026-11-09). The native `.exe` reads the console's bytes, where Ctrl+Backspace is `0x08` with or without `WT_SESSION` (inbox conhost and Windows Terminal 1.24's OpenConsole, measured 2026-11-09), so there it deletes a word too since 0.126.1. Inside tmux in Windows Terminal the variable is kept, and tmux 3.0a passed `0x08` and `0x7f` to the program unchanged (`send-keys -H`, checked 2026-11-08).
- **Clipboard:** under WSL, scramjet-rs reads and writes Windows' clipboard through a PowerShell process it keeps running, not through the terminal. In a remote session it copies with OSC 52.
- **Colors:** the full screen asks for its background, text color and 16 colors with OSC 11, 10 and 4 (for the theme editor). `Microsoft.Terminal.Control.dll` holds the answers' formats, `{};rgb:{:04x}/{:04x}/{:04x}` and `4;{};rgb:{:04x}/{:04x}/{:04x}` (read 2026-11-06), so it answers with its scheme's colors; the answers themselves were checked only from a scripted terminal sending those formats, not from Windows Terminal.
- **Progress:** the full screen sends OSC 9;4 while the agent works, not while it waits for the user; on by default here (`WT_SESSION`), as in ConEmu, Ghostty 1.2+ and iTerm2 3.6.6+, and `terminal.showTerminalProgress` (Terminal progress in `/settings`) turns it off. Windows Terminal 1.6 and later shows it as a ring in the tab and progress on the taskbar (Microsoft's "progress bar sequences" page, read 2026-11-08). Seen in Windows Terminal on WSL and native (the user, 2026-11-09).

## tmux

Checked against tmux 3.0a and its manual page, 2026-11-04.

- Its default `set-clipboard external` ignores the OSC 52 sequence a program sends, so a copy through the terminal does not arrive. scramjet-rs copies through the desktop where it can (PowerShell under WSL, the X server, the Wayland compositor or `wl-copy`), and only a remote session inside tmux relies on OSC 52: there, `set -s set-clipboard on` lets it through.
- The outer terminal's paste key still works: a bracketed paste sent to tmux 3.0a reached the program inside it unchanged (checked 2026-11-04).
- Shift+arrows, Shift+Home and End, and Ctrl+Shift+arrows, Home and End reach the program inside unchanged (xterm's `CSI 1;2` and `CSI 1;6` forms, sent to tmux 3.0a in a pty with an empty configuration; checked 2026-11-08), and so do Shift+PgUp and PgDn (`CSI 5;2~` and `CSI 6;2~`, likewise, 2026-11-18).
- It leaves the questions about the terminal's colors unanswered, and shows nothing of them: a program in a tmux 3.0a pane got nothing back in 0.5 s for OSC 11 and in 1 s for OSC 11, 10 and 4 (checked 2026-11-06). scramjet-rs then goes by `COLORFGBG`, which tmux does not set, else takes the background as unknown, and the theme editor offers only its own dark and light ones and no new theme from terminal-colors.
- It drops OSC 9;4, so Terminal progress shows nothing in the outer terminal: the text around it reached tmux 3.0a's output, the sequence did not (a pty with an empty configuration, checked 2026-11-08).

## xterm

Checked against its manual page (xterm patch #412, 2026-10-11, at man.openbsd.org/xterm.1), read 2026-11-04. scramjet-rs knows it by `XTERM_VERSION`.

- **Paste:** Shift+Insert and the middle button paste the primary selection, the text selected last, not the clipboard: `selectToClipboard` is false by default. No key pastes the clipboard unless the translations add one, as its manual suggests with `Ctrl Shift <Key>V: insert-selection(SELECT)`. scramjet-rs reads the clipboard from the X server, so its right click pastes the clipboard.
- **Copy:** OSC 52 is off by default: `allowWindowOps` is false, and the default `disallowedWindowOps` lists `GetSelection` and `SetSelection`. scramjet-rs copies through the X server instead.
- **Mouse:** Shift with a button overrides mouse reporting, for xterm's own selection.
- **Keys:** its default translations bind Alt+Enter to `fullscreen()`, and Shift+PgUp and Shift+PgDn to scroll its own lines by half a page (`scroll-back(1,halfpage)`, `scroll-forw`; re-read 2026-11-18), which keeps them from scramjet-rs: to select a page, give it other keys, for example `{"tui.editor.selectPageUp": "alt+pageUp", "tui.editor.selectPageDown": "alt+pageDown"}` (not tried in xterm). scramjet-rs counts Alt+Enter, Shift+PgUp and Shift+PgDn as kept there, so the hints name no follow-up key.

## GNOME Terminal and other VTE terminals

VTE is the terminal library of GNOME Terminal and others, among them LXTerminal, Raspberry Pi OS's terminal (its repository, github.com/lxde/lxterminal). Checked against GNOME Terminal's help (help.gnome.org, Keyboard shortcuts) and VTE's issue tracker on 2026-11-04, not by use.

- **Paste and copy:** Shift+Ctrl+V and Shift+Ctrl+C in GNOME Terminal.
- **OSC 52:** VTE ignores it: its issue "Add support for OSC 52" (GNOME/vte#2495, opened 2018) is still open. scramjet-rs copies through the X server, the Wayland compositor or `wl-copy` instead, so only a copy in a remote session is lost.
- **Keys:** Shift+Page Up and Shift+Page Down scroll GNOME Terminal's own lines by a page (its help's Scrolling shortcuts, read 2026-11-18), which keeps them from scramjet-rs: give selecting a page other keys, as for xterm. scramjet-rs counts them as kept wherever `VTE_VERSION` is set, which VTE gives the programs it starts.
- **Mouse:** others report that Shift overrides mouse reporting, for the terminal's own selection (not checked).

## Apple's Terminal

Checked against Apple's Terminal User Guide (support.apple.com, Turn on Mouse Reporting), read 2026-11-04, and a Mac user's report on Terminal 2.15 under macOS 26.6.2 (arm64) with scramjet-rs 2.449.0, 2026-11-30. scramjet-rs knows it by `TERM_PROGRAM=Apple_Terminal`, and shows 256 colors there, as Scramjet does.

- **Paste and copy:** Command+V and Command+C belong to the terminal, and the program sees neither: Command+V works because the terminal pastes the text itself, and Command+C copies only the terminal's own selection, never one made in scramjet-rs (reported). Ctrl+V pastes only a clipboard image. Copy on select is on by default on macOS so that a selection is ready for Command+V.
- **Mouse:** Allow Mouse Reporting (View menu, Command+R) is on by default, so clicks go to scramjet-rs. Holding Fn selects with the terminal instead (reported), which Apple's guide does not say.
- **Keys:** by default it sends Shift+Up and Shift+Down as plain Up and Down, which browse the prompt's history rather than select, and Shift+Enter as plain Enter, which sends the prompt (reported, seen with `cat -v`). Settings → Profiles → Keyboard can map them: Shift+Up to `\033[1;2A`, Shift+Down to `\033[1;2B`, and Shift+Enter to `\033[13;2u`, which scramjet-rs reads as Shift+Enter; these mappings were not yet tried on a Mac. Meanwhile Ctrl+J makes a new line, which the hints name there in place of Shift+Enter. "Use Option as Meta key" is off by default, so Option with a letter types a character (Option+V types √) and scramjet-rs counts Alt with a character as kept there, and in iTerm2 (its Option key "Normal" by default); not yet tried on a Mac. Option+Left and Option+Right move by word with "Use Option as Meta key" on (reported).
- **macOS itself** keeps Ctrl+Up, Ctrl+Down, Ctrl+Left and Ctrl+Right for Mission Control and Spaces by default (System Settings → Keyboard → Keyboard Shortcuts), in every terminal, so the hints name Alt+Left and Alt+Right for folding in `/tree` there; not yet tried on a Mac.
- **OSC 52:** users report that it is not supported. On a Mac scramjet-rs copies with `pbcopy`, so only a copy in a remote session is lost.

## iTerm2

Checked against its source (github.com/gnachman/iTerm2, `master`) and documentation (iterm2.com), read 2026-11-04, not on a Mac. scramjet-rs knows it by `TERM_PROGRAM=iTerm.app`, and in remote sessions by `LC_TERMINAL=iTerm2`, which iTerm2 sets for ssh and mosh to pass on.

- **Paste and copy:** Command+V and Command+C, as in Apple's Terminal.
- **Right click:** by default it opens iTerm2's menu and is not reported, so scramjet-rs's right click neither copies nor pastes. Settings > Pointer > "Right click reported to apps, does not open menu" (`ReportRightClick`, off by default) gives it to the program.
- **Mouse:** holding Option while a program uses the mouse selects with iTerm2 itself.
- **OSC 52:** off by default: Settings > General > "Applications in terminal may access clipboard" (`AllowClipboardAccess`) allows it.
