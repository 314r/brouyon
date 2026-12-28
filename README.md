<a id="readme-top"></a>

<div align="center">

<pre>
─────────────────────────────
     B  R  O  U  Y  O  N

</pre>

# 📝 Brouyon

### *A blank page whenever you need one*

A small Markdown scratchpad for Linux and [Omarchy](https://omarchy.org). Open it and start typing.<br/>

<br/>

<img width="100%" alt="Brouyon on the Omarchy desktop, open to a blank note with a Start typing placeholder, and the note list with Notes and Trash tabs on the left" src="screenshots/screenshot-2026-11-13_21-45-14-brouyon.png" />

<br/>

🎯 [Open it and type](#-open-it-and-type) • ✨ [Everything else](#-everything-else) • ⚡ [Installation](#-installation) • 🚀 [Getting started](#-getting-started) • 🎨 [Made for Omarchy](#-made-for-omarchy) • 💛 [Thanks](#-thanks) • 📜 [License](#-license)

</div>

---

## 🎯 Open it and type

Brouyon opens straight to a blank note with the cursor ready to go — no "new note" button, no filename to invent, no folder to pick. Leave it idle for 5 minutes and it drops you onto a fresh blank note for next time.

> **Brouyon isn't trying to replace Obsidian or Notion.** No links between notes, no tags, no folders, no plugins, and no plans to add them. It's for getting a thought down fast.

<div align="right"><a href="#readme-top">↑ back to top</a></div>

---

## ✨ Everything else

- 💾 **Saves as you type.** No save button — write what you need and close the window. Atomic saves never overwrite changes made elsewhere.
- ☑️ **Smart lists.** Enter continues a bullet, numbered list, or checklist, and `Ctrl+Enter` checks off a task.
- 🔍 **Quick full-text search.** Press `Ctrl+F` to filter your notes as you type, with a preview of the matching line.
- 📋 **One-click copy.** Grab a note as Markdown, or as plain text with formatting stripped out, ready to paste anywhere.
- 📄 **Plain `.md` files.** Everything lives in `~/.local/share/brouyon/` with no database. Edit a file in another app and Brouyon picks it up right away; point it at a Dropbox folder to sync across machines.

<div align="right"><a href="#readme-top">↑ back to top</a></div>

---

## ⚡ Installation

On Omarchy (or Arch Linux), install [Blood](https://github.com/anomalyco/blood) `v0.0.19` in `~/.blood/bin` and [wgpu-native](https://github.com/gfx-rs/wgpu-native) `v29` under `~/.local/wgpu-native` (or `WGPU_NATIVE_PREFIX`), then run:

```bash
sudo pacman -S --needed base-devel clang git rsync wayland libxkbcommon libxcb freetype2 harfbuzz fontconfig vulkan-icd-loader zenity xdg-utils
git clone https://github.com/314r/brouyon.git
cd brouyon
./bin/setup
./bin/install
```

`./bin/setup` fetches Blood `v0.0.19`'s `pkg/{abi,ui,verify}` and [Bloodarchy](https://github.com/314r/bloodarchy), then `./bin/install` builds an Arch package and installs it (pacman asks for your password) so Brouyon shows up in the Omarchy launcher. Update later with `git pull && ./bin/install`; remove with `sudo pacman -R brouyon` (your notes stay untouched).

<div align="right"><a href="#readme-top">↑ back to top</a></div>

---

## 🚀 Getting started

1. **Open Brouyon** from the Omarchy launcher and start typing.
2. **Bind a shortcut** in `~/.config/hypr/bindings.lua` so a blank note is always one keypress away:
   ```lua
   o.bind("SUPER + N", "Brouyon", "omarchy-launch-or-focus '^brouyon$' 'uwsm-app -- brouyon'")
   ```
3. **Move between notes** with `Alt+↑` and `Alt+↓`, or click one. `Ctrl+N` starts a fresh note, and `F1` pulls up the shortcut list.
4. **Tweak settings** from the gear icon at the bottom left (or `Ctrl+,`) to change the theme, text size, notes folder, or idle timeout.

<img width="100%" alt="Brouyon's Settings modal over the list of notes, showing the Notes tab with the notes folder, buttons to change or open it, and the idle timeout before a blank note" src="screenshots/screenshot-2026-11-13_21-45-47-brouyon.png" />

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
| `Ctrl+Z` / `Ctrl+Shift+Z` | Undo / redo |
| `Ctrl+,` | Open Settings |
| `Ctrl+Plus`, `Ctrl+Minus`, `Ctrl+0` | Adjust or reset text size |
| `F1` or `Ctrl+/` | Show shortcuts |
| `Ctrl+Q` | Quit |

</details>

Want the full rundown? [DOC.md](DOC.md) covers search, lists, copying, file naming, `config.toml`, and working on the codebase.

<div align="right"><a href="#readme-top">↑ back to top</a></div>

---

## 🎨 Made for Omarchy

Through [Bloodarchy](https://github.com/314r/bloodarchy), Brouyon picks up your Omarchy theme, monospace font, text scale, and Hyprland corner radius, updating live whenever you change them. Prefer fixed colors? Switch to Light or Dark in Settings. Outside Omarchy on Linux, it falls back to Tokyo Night, sharp corners, and your system monospace font.

<div align="right"><a href="#readme-top">↑ back to top</a></div>

---

## 💛 Thanks

- **[Blood](https://github.com/anomalyco/blood)** by Anomaly provides the language, `pkg/ui`, `pkg/md`, `pkg/toml`, `pkg/watch`, `pkg/time`, and `pkg/verify`.
- **[Bloodarchy](https://github.com/314r/bloodarchy)** integrates the Omarchy theme, live desktop watcher, Lucide icon atlas, and UI controls on top of `pkg/ui`.
- **[wgpu-native](https://github.com/gfx-rs/wgpu-native)** powers Vulkan GPU rendering underneath `pkg/ui`.
- **[Omarchy](https://omarchy.org)** inspired the look, and **[gpui-omarchy](https://github.com/huacnlee/gpui-omarchy)** by Jason Lee inspired Bloodarchy's theme and desktop integration design.
- **[Flexoki](https://stephango.com/flexoki)** by Steph Ango and **[Tokyo Night](https://github.com/tokyo-night/tokyo-night-vscode-theme)** by Enkia provide the Light and Dark palettes.
- **[Lucide](https://lucide.dev)** for the icons.
- The script that generates [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) is adapted from **[Flea](https://github.com/thisisgm/flea)**.

<div align="right"><a href="#readme-top">↑ back to top</a></div>

---

## 📜 License

[MIT](LICENSE) © 2026 Pierre Svaert ([314r](https://github.com/314r)). Third-party dependencies and notices are listed in [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) (with upstream texts in [LICENSES](LICENSES)), and `tools/third-party-licenses` is adapted from Flea.

---

<div align="center">

📝 ✍️ 📝

### 💛 Built with Blood and Bloodarchy, styled by your Omarchy theme.

</div>
