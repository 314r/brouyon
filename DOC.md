# Brouyon in detail

The [README](README.md) covers what Brouyon is and how to install it. This page has the rest:
every shortcut, how finding, lists, copying and the word count work, where your notes live,
the settings file, and how to work on the code.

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
| `Ctrl+Z` / `Ctrl+Shift+Z` | Undo / redo (`Ctrl+Y` also redoes) |
| `Ctrl+,` | Settings |
| `Ctrl+Plus`, `Ctrl+Minus`, `Ctrl+0` | Text size |
| `F1` or `Ctrl+/` | Show these shortcuts |
| `Ctrl+Q` | Quit (`Ctrl+W` closes Settings, or the main window) |

## Finding a note

`Ctrl+F`, or the magnifying glass above the list, opens a field there. The list narrows
as you type to the notes that hold every word, anywhere in their text and in any case,
and each shows the line it was found on. Enter opens the first one, and `Alt+↓` and
`Alt+↑` walk through the rest. `Esc` lists every note again, and so does a new note.

In the Trash, the same field looks through the Trash.

## Lists

Start a line with `- `, `* `, `+ `, `1. ` (or `1) `), or `- [ ] `, and Enter starts the
next item: the same bullet, the next number, or a task still to do. Enter on an item left
empty goes back a level, and at the first level it ends the list. `Shift+Enter` gives a
plain new line.

`Ctrl+Enter` ticks the task the cursor is on, or unticks it. On a line that isn't a
task, it makes it one. Fenced code blocks are left as typed.

## Copying a note

The copy button under the note, or `Ctrl+Shift+C`, puts the whole note on the clipboard. The
arrow beside the button opens a menu with two ways to copy it, and the button keeps to the
one you chose last:

- **Markdown** copies the note exactly as it is written.
- **text** leaves out the Markdown that styles it: the `#` of a heading, the marks around
  bold, italic, struck and code, and the fences of a code block. A link becomes its text
  followed by its address in brackets. Lists, tasks, quotes and your line breaks stay as
  you typed them.

Notes in the Trash can be copied too. There, a narrow window has no room for the button,
but the key still works.

## Counting words

The strip under the note shows how many words it holds, as you type them. It counts what
someone reading the note would (using Blood's `pkg/md` GFM parser): Markdown marks, the
bullet, number or box of a list item, and the address of a link are left out. A narrow
window has no room for the count.

## Your notes

Notes live in `~/.local/share/brouyon/`, one file per note, named after the moment
it was created, such as `2026-11-06 09-42-15.md`. A note's title in the list is its
first line, the line under it is the next one with content, and its date is the file's
modified time.

The Trash is the `.trash` subfolder. Notes stay there until you delete them. Its tab
shows what you removed, and the Notes tab takes you back to the note you were on.

You can edit, add or remove these files with anything else. Brouyon watches the folder
with Blood's `pkg/watch` (`inotify` + `epoll`) and shows changes as they happen. Files
that aren't valid UTF-8 are ignored and left untouched. A note that you empty completely
has its file removed.

Brouyon never writes over a change it hasn't shown you. Saves use atomic
`renameat2(RENAME_EXCHANGE)` so if the note you are typing in changes elsewhere before
your words are saved, the other version is put back untouched, your words are saved as a
new note beside it, and you carry on typing there. The strip under the note says so for a
moment. Nor does it delete a changed note: Delete forever leaves a note that changed since
you saw it, and shows you what it holds now.

## Syncing with Dropbox

Brouyon has no sync of its own. Its notes are plain files, so Dropbox (or Syncthing) can
carry them between your computers:

1. In Settings, choose a folder inside your synced directory as the notes folder on each
   computer. Existing notes don't move by themselves: move the `.md` files and the
   `.trash` folder there once.

Notes, edits and the Trash then follow you. A note edited on two computers before sync
has caught up becomes two notes: your sync tool names the second one a conflicted copy,
and Brouyon lists it like any other. Nothing is merged and nothing is lost.

While it saves, Brouyon writes a temporary file whose name starts with `.~` beside the
note, which Dropbox ignores.

## Settings

The gear under the list of notes, or `Ctrl+,`, opens the Settings overlay for the theme,
the text size, the notes folder (using `zenity` for the folder picker and `xdg-open` to
open the folder) and the delay before a blank note. Moving to another folder leaves
existing notes where they are.

The Light (Flexoki) and Dark (Tokyo Night) themes only set the colours. The corners, font
and text scale always follow your desktop, whichever theme you pick.

Brouyon saves your choices in `~/.config/brouyon/config.toml`, which you can also edit
by hand. Your comments are kept (via Blood's `pkg/toml` editor), and a file Brouyon can't
parse strictly is reported rather than replaced.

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

## Development

Brouyon is written in [Blood](https://github.com/anomalyco/blood) (`v0.0.26`) using
`pkg/ui` (backed by [wgpu-native](https://github.com/gfx-rs/wgpu-native) `v29` on Vulkan,
FreeType, HarfBuzz and Fontconfig) and [Bloodarchy](https://github.com/314r/bloodarchy)
for Omarchy desktop integration, icons and controls.

### Workspace setup

Install Blood `v0.0.26` (`~/.blood/bin/blood`), then install `wgpu-native` `v29.0.1.1`
(which `pkg/ui` searches under `/usr` and `/usr/local` automatically; until
`anomalyco/blood#5959` allows user-local `BLOOD_CC` include prefixes for external
`.Blood` packages, `bin/wgpu-clang` only applies to local `pkg/ui` workspace builds)
and fetch the locked dependencies (`ui`, `ui.app`, `ui.tokens`, `md`, `toml`, `watch`,
`time`, `verify`, and `bloodarchy` from GitHub):

```sh
./bin/install-wgpu
blood pkg fetch
```

`./bin/install-wgpu` installs a pacman-tracked `wgpu-native-bin` package under `/usr` on
Arch/Omarchy, or the SHA-256-verified release under `/usr/local` on other Linux distros.
Headless tests via `./bin/test` do not require `wgpu-native`.

### Tests and checks

```sh
./bin/test
```

This typechecks `app/` with `blood check app/`, runs the full test suite (`blood test app/`,
including unit tests, headless UI scene tests, and the `pkg/verify` finite-state model check
of the `NothingLost` save invariant in `app/src/verify_tests.blood`), checks that
`THIRD-PARTY-LICENSES.txt` matches `tools/third-party-licenses.toml`, and runs the
repository rules in `tools/lint`.

After changing `package.lock` or `tools/third-party-licenses.toml`, rewrite the license
file with:

```sh
./bin/licenses
```

### Running and building

Run the app on throwaway notes and settings kept in `/tmp/brouyon-dev`, so it never
touches your real ones (it still reads your live Omarchy theme and font settings):

```sh
./bin/dev
```

Build the release binary (`target/brouyon`):

```sh
./bin/build
```

Render an offscreen screenshot with no window on the desktop (using `pkg/ui`'s headless
wgpu renderer):

```sh
./target/brouyon --headless-render /tmp/brouyon.png --sample
./target/brouyon --headless-render /tmp/brouyon-settings.png --settings
./target/brouyon --headless-render /tmp/brouyon-light.png --sample --light
```

### Tracked upstream workarounds

Every temporary workaround for an upstream bug is tagged with `WORKAROUND(<owner/repo#num>)`
and registered in `UPSTREAM_WORKAROUNDS` inside `tools/lint`:

- **`tools/lint`** (run by `./bin/test`) automatically fails whenever `workspace.blood` bumps
  the Blood toolchain version, prompting you to re-check every tracked issue before keeping it.
- **`./tools/lint --check-upstream`** (also run weekly by `.github/workflows/upstream-workarounds.yml`)
  queries GitHub and fails as soon as a tracked issue is closed.

| Upstream issue | Last verified | Find all sites | How to verify fixed & clean up |
|---|---|---|---|
| [anomalyco/blood#5959](https://github.com/anomalyco/blood/issues/5959) | Blood `v0.0.26` | `git grep 'WORKAROUND(anomalyco/blood#5959)'` | Without `wgpu-native` in `/usr` or `/usr/local`, run `BLOOD_CC="$PWD/bin/wgpu-clang" blood build brouyon.main -o /tmp/brouyon-test` against `~/.local/wgpu-native`. Once it links `libwgpu_native.so`, let `bin/build` and `bin/dev` fall back to `bin/wgpu-clang` (keep the post-build stub check; keep `pkgbuild/wgpu-native` only while Arch `extra` does not package `wgpu-native>=29`). |
