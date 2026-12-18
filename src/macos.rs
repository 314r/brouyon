use crate::{
    app::{Brouyon, MenuAction},
    theme::{Appearance, Theme},
};
use rune::{App, Color, KeyPlatform, MenuItem, Shortcut, Tx};

/// How round macOS 26 makes a window with no toolbar, such as Brouyon's.
pub const WINDOW_CORNER: f32 = 16.0;

pub fn sidebar_opacity(theme: &Theme) -> f32 {
    match theme.appearance {
        Appearance::Light => 0.85,
        Appearance::Dark => 0.90,
    }
}

pub fn mono_font() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        "Menlo"
    }
    #[cfg(not(target_os = "macos"))]
    {
        "JetBrainsMono Nerd Font"
    }
}

pub fn accent_from(cx_accent: Color) -> Color {
    #[cfg(target_os = "macos")]
    {
        cx_accent
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = cx_accent;
        crate::theme::rgb_hex(0x007aff)
    }
}

enum Entry {
    Sep(&'static str),
    Item(
        Option<&'static str>,
        &'static str,
        &'static str,
        &'static str,
        fn(&mut Brouyon, &mut Tx),
    ),
}

const MENU_ENTRIES: &[Entry] = &[
    Entry::Item(
        None,
        "brouyon.settings",
        "Settings…",
        "cmd+,",
        Brouyon::open_settings,
    ),
    Entry::Item(
        Some("File"),
        "brouyon.new_note",
        "New Note",
        "cmd+n",
        |s, tx| s.menu_action(MenuAction::NewNote, tx),
    ),
    Entry::Sep("File"),
    Entry::Item(
        Some("File"),
        "brouyon.copy_note",
        "Copy Note",
        "cmd+shift+c",
        |s, tx| s.menu_action(MenuAction::CopyNote, tx),
    ),
    Entry::Item(
        Some("File"),
        "brouyon.move_to_trash",
        "Move to Trash",
        "cmd+shift+backspace",
        |s, tx| s.menu_action(MenuAction::MoveToTrash, tx),
    ),
    Entry::Sep("File"),
    Entry::Item(
        Some("File"),
        "brouyon.close_window",
        "Close Window",
        "cmd+w",
        Brouyon::close_window,
    ),
    Entry::Sep("Edit"),
    Entry::Item(
        Some("Edit"),
        "brouyon.find_note",
        "Find a Note",
        "cmd+f",
        |s, tx| s.menu_action(MenuAction::FindNote, tx),
    ),
    Entry::Item(
        Some("View"),
        "brouyon.previous_note",
        "Previous Note",
        "alt+up",
        |s, tx| s.menu_action(MenuAction::StepNote(false), tx),
    ),
    Entry::Item(
        Some("View"),
        "brouyon.next_note",
        "Next Note",
        "alt+down",
        |s, tx| s.menu_action(MenuAction::StepNote(true), tx),
    ),
    Entry::Item(
        Some("View"),
        "brouyon.toggle_trash",
        "Notes or Trash",
        "cmd+shift+t",
        |s, tx| s.menu_action(MenuAction::ToggleTrash, tx),
    ),
    Entry::Sep("View"),
    Entry::Item(
        Some("View"),
        "brouyon.bigger_text",
        "Bigger Text",
        "cmd+=",
        |s, tx| s.menu_action(MenuAction::StepTextSize(true), tx),
    ),
    Entry::Item(
        Some("View"),
        "brouyon.smaller_text",
        "Smaller Text",
        "cmd+-",
        |s, tx| s.menu_action(MenuAction::StepTextSize(false), tx),
    ),
    Entry::Item(
        Some("View"),
        "brouyon.actual_size",
        "Actual Size",
        "cmd+0",
        |s, tx| s.menu_action(MenuAction::ResetTextSize, tx),
    ),
    Entry::Item(
        Some("Help"),
        "brouyon.shortcuts",
        "Keyboard Shortcuts",
        "cmd+/",
        |s, tx| s.menu_action(MenuAction::ToggleShortcuts, tx),
    ),
];

pub fn apply_menus(app: App<Brouyon>) -> App<Brouyon> {
    MENU_ENTRIES
        .iter()
        .fold(app.standard_menus(), |app, entry| {
            let item = match *entry {
                Entry::Sep(menu) => MenuItem::separator().menu(menu),
                Entry::Item(menu, id, title, accel, handler) => {
                    let item = MenuItem::new(title, handler).id(id).key_equivalent(
                        Shortcut::parse_on(accel, KeyPlatform::Mac).expect("valid macOS shortcut"),
                    );
                    match menu {
                        Some(name) => item.menu(name),
                        None => item,
                    }
                }
            };
            app.menu_item(item)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{contrast_ratio, mix_srgb};

    #[test]
    fn the_sidebar_text_stays_readable_whatever_is_behind_the_window() {
        for theme in [Theme::tokyo_night(), Theme::flexoki_light()] {
            let alpha = sidebar_opacity(&theme);
            for behind in [Color::WHITE, Color::BLACK] {
                let sidebar = mix_srgb(behind, theme.background, alpha);
                for text in [theme.foreground, theme.secondary] {
                    let ratio = contrast_ratio(text, sidebar);
                    assert!(ratio >= 4.5, "{:?}: {ratio:.1}:1", theme.appearance);
                }
            }
        }
    }
}
