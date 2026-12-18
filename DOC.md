# Brouyon in detail

The [README](README.md) covers what Brouyon is and how to install it. This page has the rest:
every shortcut, how finding, lists, copying and the word count work, where your notes live,
the settings file, what changes on macOS, and how to work on the code.

![Brouyon showing a note in Markdown, with a heading, a task list, a quote and inline code, and the list of notes on its left](screenshots/markdown-note.png)

## Shortcuts

| Key | Action |
|---|---|
| `Ctrl+N` | New note |
| `Ctrl+F` | Find a note |
| `Alt+↑` / `Alt+↓` | Previous / next note |
| `Ctrl+Enter` | Tick a task, or make the line one |
| `Ctrl+Shift+C` | Copy the note |
| `Ctrl+Shift+Backspace` | Move to Trash |
| `Ctrl+Shift+T` | Switch between the Notes and Trash tabs |
| `Esc` | Stop finding, leave the Trash, or close Settings |
| `Ctrl+Z` / `Ctrl+Shift+Z` | Undo / redo |
| `Ctrl+,` | Settings |
| `Ctrl+Plus`, `Ctrl+Minus`, `Ctrl+0` | Text size |
| `F1` or `Ctrl+/` | Show these shortcuts |
| `Ctrl+Q` | Quit |

On macOS, ⌘ takes the place of Ctrl, and ⌥ the place of Alt.

## Finding a note

`Ctrl+F`, or the magnifying glass above the list, opens a field there. The list narrows
as you type to the notes that hold every word, anywhere in their text and in any case,
and each shows the line it was found on. Enter opens the first one, and `Alt+↓` and
`Alt+↑` walk through the rest. `Esc` lists every note again, and so does a new note.

In the Trash, the same field looks through the Trash.

## Lists

Start a line with `- `, `* `, `+ `, `1. ` or `- [ ] `, and Enter starts the next item:
the same bullet, the next number, or a task still to do. Enter on an item left empty
goes back a level, and at the first level it ends the list. `Shift+Enter` gives a plain
new line.

`Ctrl+Enter` ticks the task the cursor is on, or unticks it. On a line that isn't a
task, it makes it one. Code blocks are left as typed.

## Copying a note

The copy button under the note, or `Ctrl+Shift+C`, puts the whole note on the clipboard. The
arrow beside the button opens a menu with two ways to copy it, and the button keeps to the
one you chose last:

- **Copy as Markdown** copies the note exactly as it is written.
- **Copy as text** leaves out the Markdown that styles it: the `#` of a heading, the marks
  around bold, italic, struck and code, and the fences of a code block. A link becomes its
  text followed by its address in brackets. Lists, tasks, quotes and your line breaks stay
  as you typed them.

Notes in the Trash can be copied too. There, a narrow window has no room for the button,
but the key still works.

## Counting words

The strip under the note shows how many words it holds, as you type them. It counts what
someone reading the note would: Markdown marks, the bullet, number or box of a list item,
and the address of a link are left out. A narrow window has no room for the count.

## Your notes

Notes live in `~/.local/share/brouyon/`, one file per note, named after the moment
it was created, such as `2026-11-06 09-42-15.md`. A note's title in the list is its
first line, the line under it is the next one with content, and its date is the file's
modified time.

The Trash is the `.trash` subfolder. Notes stay there until you delete them. Its tab
shows what you removed, and the Notes tab takes you back to the note you were on.

You can edit, add or remove these files with anything else. Brouyon shows the changes
as they happen. Files that aren't valid UTF-8 are ignored and left untouched. A note
that you empty completely has its file removed.

Brouyon never writes over a change it hasn't shown you. If the note you are typing in
changes elsewhere before your words are saved, they are saved as a new note beside it,
and you carry on typing there. The strip under the note says so for a moment. Nor
does it delete one: Delete forever leaves a note that changed since you saw it, and shows
you what it holds now.

## Syncing with Dropbox

Brouyon has no sync of its own. Its notes are plain files, so Dropbox can carry them
between your computers:

1. In Settings, choose a folder inside your Dropbox as the notes folder, on each
   computer. Existing notes don't move by themselves: move the `.md` files and the
   `.trash` folder there once.
2. On a Mac, mark that folder **Make available offline** in Dropbox, so the notes are
   always on the disk.

Notes, edits and the Trash then follow you. A note edited on two computers before Dropbox
has caught up becomes two notes: Dropbox names the second one a "conflicted copy", and
Brouyon lists it like any other. Nothing is merged and nothing is lost.

While it saves, Brouyon writes a file whose name starts with `.~` beside the note, which
Dropbox doesn't sync.

## Settings

The gear under the list of notes, or `Ctrl+,`, opens a floating window for the theme, the
text size, the notes folder and the delay before a blank note. Moving to another folder
leaves existing notes where they are.

The Light and Dark themes only set the colours. Window transparency, the corners, the
font and the text size always follow the desktop, whichever theme you pick. Under
Omarchy's Glassy setting, Brouyon's background goes see-through like a terminal's while
its text stays solid, and dialogs stay opaque.

Brouyon saves your choices in `~/.config/brouyon/config.toml`, which you can also edit
by hand. Your comments are kept, and a file Brouyon can't read is reported rather than
replaced.

```toml
# omarchy follows the desktop's theme and its changes. Or light, or dark.
theme = "omarchy"

# Scales the desktop's text size, from 80 to 200.
text_percent = 100

# Minutes without activity before moving to a blank note. 0 turns this off.
idle_minutes = 5

# Where notes are stored. Without this line, ~/.local/share/brouyon.
notes_dir = "~/Notes"

# What the copy button copies: markdown, or text for the note without its Markdown.
# The menu beside the button sets this.
copy_as = "markdown"
```

## On macOS

Brouyon runs on a Mac too, installed from source as the README says. It works the same, with
what a Mac expects of an app:

- ⌘ takes the place of Ctrl in every shortcut, and ⌥ the place of Alt. The menu bar lists
  them, along with ⌘H to hide Brouyon, ⌘M to minimise it and ⌘W to close it.
- Closing the window quits Brouyon, after saving the note, as on Linux.
- The window's buttons sit at the top left, over the list. The empty part of the header, and
  the edge above the note, move the window, and a double click zooms it.
- The theme called Omarchy is called System, and follows macOS between light and dark:
  [Flexoki](https://stephango.com/flexoki) by Steph Ango in light, and
  [Tokyo Night](https://github.com/tokyo-night/tokyo-night-vscode-theme) by Enkia in dark,
  the same palettes as the Light and Dark themes. In `config.toml` it is still `omarchy`.
- Every theme takes the accent colour chosen in System Settings, for the note being shown
  among others. The list lets the desktop show through, the corners are rounded as a Mac's
  are, and the font is Menlo. Nothing else follows the desktop.
- Notes and settings are in the same places: `~/.local/share/brouyon/` and
  `~/.config/brouyon/config.toml`.

## Development

Brouyon is built with [Rune](https://github.com/anomalyco/rune). `Cargo.toml` pins a single
Rune revision for both the crate and its `[patch.crates-io]` entries; `tools/lint` checks that
they stay in step.

```sh
bin/test
```

This checks formatting (`cargo fmt --check`), runs the tests and Clippy with Linux's look and
then with a Mac's, checks that `THIRD-PARTY-LICENSES.txt` still matches `Cargo.lock`, and runs
the repository rules in `tools/lint`. After a dependency change, rewrite the license file with
`bin/licenses`.

To check the TLA+ model of Brouyon's save, focus-sync, crash-recovery and close protocol
(`verify/SaveAndLeave.tla`) with TLC, and to verify that every regression patch in `guards/`
is still caught:

```sh
verify/check
tools/prove-guards
```

Run the app on throwaway notes and settings, kept in `/tmp/brouyon-dev`, so it doesn't
touch your real ones. It still follows your real theme and transparency, which it only
reads:

```sh
bin/dev
```

To review every screen as an image, with no window on the desktop (using Rune's headless
renderer):

```sh
BROUYON_SCREENSHOTS=/tmp/brouyon-shots cargo test screenshots -- --ignored
```

This renders `markdown-note.png` (used at the top of this page as
`screenshots/markdown-note.png`), `light.png`, `find.png`, `shortcuts.png`, `confirm.png` and
`glassy.png`, and checks on Linux that the glassy background is see-through while dialogs stay
opaque.

What a Mac shows, its keys and its labels compile on Linux too: code and tests ask
`look::MAC`, which `cargo test --features mac-look` makes true there. Only the macOS
defaults in `src/macos.rs` branch on `target_os = "macos"`. The workflow in
`.github/workflows/macos.yml` builds and tests Brouyon on a Mac at every push.
`tools/macos-icon` rewrites `macos/brouyon.icns`, the app's icon there, from
`macos/brouyon.svg`, and needs `rsvg-convert`.
