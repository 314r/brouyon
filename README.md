<a id="readme-top"></a>

<div align="center">

<pre>
─────────────────────────────
     B  R  O  U  Y  O  N

</pre>

# 📝 Brouyon

### *A blank page whenever you need one*

A small Markdown scratchpad for Linux, [Omarchy](https://omarchy.org), and macOS. Open it and start typing.<br/>

<br/>

<img width="100%" alt="Brouyon on the Omarchy desktop, open to a blank note with a Start typing placeholder, and the note list with Notes and Trash tabs on the left" src="screenshots/screenshot-2026-11-13_21-45-14-brouyon.png" />

<br/>

🎯 [Open it and type](#-open-it-and-type) • ✨ [Everything else](#-everything-else) • ⚡ [Installation](#-installation) • 🚀 [Getting started](#-getting-started) • 🎨 [Made for Omarchy](#-made-for-omarchy) • 💛 [Thanks](#-thanks) • 📜 [License](#-license)

</div>

---

## 🎯 Open it and type

That's pretty much the whole idea. Brouyon opens straight to a blank note with the cursor ready to
go — you don't have to hit "new note", make up a filename, or pick a folder.

Leave it idle for 5 minutes and it drops you onto a fresh blank note for next time.

> **Brouyon isn't trying to replace Obsidian or Notion.** No links between notes, no tags, no
> folders, no plugins, and no plans to add them. It's just for getting a thought down fast.

---

## ✨ Everything else

- 💾 **Saves as you type.** No save button to think about — write what you need and close the
  window.
- ☑️ **Smart lists.** Enter continues a bullet, numbered list, or checklist, and `Ctrl+Enter`
  checks off a task.
- 🔍 **Quick full-text search.** Press `Ctrl+F` to filter your notes as you type, with a preview
  of the matching line.
- 📋 **One-click copy.** Grab a note as Markdown, or as plain text with the formatting stripped
  out, ready to paste anywhere.
- 📄 **Plain `.md` files.** Everything lives in `~/.local/share/brouyon/` with no database in
  sight. Edit a file in another app and Brouyon picks it up right away. Point it at a Dropbox
  folder and your notes sync across your machines.

---

## ⚡ Installation

On Omarchy:

```bash
sudo pacman -S --needed base-devel git
git clone https://github.com/314r/brouyon.git
cd brouyon
mise install
mise exec -- bin/install
```

`mise install` grabs the Rust version pinned in `mise.toml`, then `bin/install` builds an Arch
package and installs it along with its dependencies (pacman will ask for your password). The first
compile takes a few minutes, and after that Brouyon shows up in the Omarchy launcher. To update
later, run `git pull` and `mise exec -- bin/install` again. If you ever want to remove it,
`sudo pacman -R brouyon` leaves your notes untouched.

On macOS, make sure you have the Xcode Command Line Tools (`xcode-select --install`) and
[mise](https://mise.jdx.dev), then run:

```bash
git clone https://github.com/314r/brouyon.git
cd brouyon
mise install
mise exec -- bin/install
```

`bin/install` builds `Brouyon.app`, signs it locally for your Mac, and copies it into your
Applications folder. Deleting the app won't touch your notes.

<div align="right"><a href="#readme-top">↑ back to top</a></div>

---

## 🚀 Getting started

1. **Open Brouyon** from the Omarchy launcher (or Spotlight on macOS) and start typing. If it's
   already running, opening it again just brings the window back to the front.
2. **Bind a shortcut** so a blank note is always one keypress away. On Omarchy, add this to
   `~/.config/hypr/bindings.lua`:
   ```lua
   o.bind("SUPER + N", "Brouyon", "omarchy-launch-or-focus '^brouyon$' 'uwsm-app -- brouyon'")
   ```
3. **Move between notes** with `Alt+↑` and `Alt+↓`, or click one. `Ctrl+N` starts a fresh note,
   and `F1` pulls up the full shortcut list.
4. **Tweak the settings** from the gear icon at the bottom left (or `Ctrl+,`) to change the theme,
   text size, notes folder, or idle timeout.

<img width="100%" alt="Brouyon's Settings window over the list of notes, showing the Notes tab with the notes folder, buttons to change or open it, and the idle timeout before a blank note" src="screenshots/screenshot-2026-11-13_21-45-47-brouyon.png" />

<details>
<summary>⌨️ Keyboard shortcuts</summary>

<br/>

| Shortcut | Action |
|---|---|
| `Ctrl+N` | New note |
| `Ctrl+F` | Search notes |
| `Alt+↑` / `Alt+↓` | Previous / next note |
| `Ctrl+Enter` | Check off a task (or turn the line into one) |
| `Ctrl+Shift+C` | Copy note |
| `Ctrl+Shift+Backspace` | Move to Trash |
| `Ctrl+Shift+T` | Switch between Notes and Trash |
| `Esc` | Close search, leave Trash, or close Settings |
| `Ctrl+,` | Open Settings |
| `Ctrl+Plus`, `Ctrl+Minus`, `Ctrl+0` | Adjust or reset text size |
| `F1` or `Ctrl+/` | Show shortcuts |

On macOS, swap `Ctrl` for `⌘` and `Alt` for `⌥`.

</details>

Want the full rundown? [DOC.md](DOC.md) covers search, lists, copying, how files are named, the
config file, and working on the codebase.

<div align="right"><a href="#readme-top">↑ back to top</a></div>

---

## 🎨 Made for Omarchy

Brouyon picks up your Omarchy theme, monospace font, text size, window transparency, and corner
radius, updating live whenever you change them. Turn on Omarchy's Glassy mode and the background
goes translucent like a terminal while the text stays solid. Prefer fixed colors? You can switch
to the built-in Light or Dark theme in Settings.

It runs on macOS too, where it follows your system light/dark appearance instead. Check
[DOC.md](DOC.md#on-macos) for what else is different on a Mac.

<div align="right"><a href="#readme-top">↑ back to top</a></div>

---

## 💛 Thanks

- **[Rune](https://github.com/anomalyco/rune)** by Anomaly powers the UI.
- **[Omarchy](https://omarchy.org)** inspired the look, and the theme loader, window corners, and
  folder watcher are adapted from **[gpui-omarchy](https://github.com/huacnlee/gpui-omarchy)** by
  Jason Lee.
- **[Flexoki](https://stephango.com/flexoki)** by Steph Ango and
  **[Tokyo Night](https://github.com/tokyo-night/tokyo-night-vscode-theme)** by Enkia provide the
  Light and Dark palettes (and macOS's System theme switches between them).
- **[Lucide](https://lucide.dev)** for the icons, and
  **[pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark)** for parsing the Markdown.
- The script that generates [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) is adapted from
  **[Flea](https://github.com/thisisgm/flea)**.

<div align="right"><a href="#readme-top">↑ back to top</a></div>

---

## 📜 License

[MIT](LICENSE) © 2026 Pierre Svaert ([314r](https://github.com/314r)). Third-party dependencies
are listed in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) under their own licenses. The
theme loader, corner handling, and folder watcher in `src/theme.rs` and `src/watch.rs` are adapted
from gpui-omarchy, the icons in `src/icons.rs` come from Lucide (notices for both are in
[LICENSES](LICENSES)), and `tools/third-party-licenses` is adapted from Flea.

---

<div align="center">

📝 ✍️ 📝

### 💛 Built with Rune, styled by your Omarchy theme.

</div>
