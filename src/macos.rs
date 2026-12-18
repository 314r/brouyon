use crate::{
    app::Brouyon,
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

fn mac_shortcut(accel: &str) -> Shortcut {
    Shortcut::parse_on(accel, KeyPlatform::Mac).expect("valid macOS shortcut")
}

pub fn apply_menus(app: App<Brouyon>) -> App<Brouyon> {
    app.standard_menus()
        .menu_item(
            MenuItem::new("Settings…", |s: &mut Brouyon, tx: &mut Tx| {
                s.open_settings(tx);
            })
            .id("brouyon.settings")
            .key_equivalent(mac_shortcut("cmd+,")),
        )
        .menu_item(
            MenuItem::new("New Note", |s: &mut Brouyon, tx: &mut Tx| {
                s.menu_new_note(tx);
            })
            .id("brouyon.new_note")
            .menu("File")
            .key_equivalent(mac_shortcut("cmd+n")),
        )
        .menu_item(MenuItem::separator().menu("File"))
        .menu_item(
            MenuItem::new("Copy Note", |s: &mut Brouyon, tx: &mut Tx| {
                s.menu_copy_note(tx);
            })
            .id("brouyon.copy_note")
            .menu("File")
            .key_equivalent(mac_shortcut("cmd+shift+c")),
        )
        .menu_item(
            MenuItem::new("Move to Trash", |s: &mut Brouyon, tx: &mut Tx| {
                s.menu_move_to_trash(tx);
            })
            .id("brouyon.move_to_trash")
            .menu("File")
            .key_equivalent(mac_shortcut("cmd+shift+backspace")),
        )
        .menu_item(MenuItem::separator().menu("File"))
        .menu_item(
            MenuItem::new("Close Window", |s: &mut Brouyon, tx: &mut Tx| {
                s.close_window(tx);
            })
            .id("brouyon.close_window")
            .menu("File")
            .key_equivalent(mac_shortcut("cmd+w")),
        )
        .menu_item(MenuItem::separator().menu("Edit"))
        .menu_item(
            MenuItem::new("Find a Note", |s: &mut Brouyon, tx: &mut Tx| {
                s.menu_find_note(tx);
            })
            .id("brouyon.find_note")
            .menu("Edit")
            .key_equivalent(mac_shortcut("cmd+f")),
        )
        .menu_item(
            MenuItem::new("Previous Note", |s: &mut Brouyon, tx: &mut Tx| {
                s.menu_step_note(false, tx);
            })
            .id("brouyon.previous_note")
            .menu("View")
            .key_equivalent(mac_shortcut("alt+up")),
        )
        .menu_item(
            MenuItem::new("Next Note", |s: &mut Brouyon, tx: &mut Tx| {
                s.menu_step_note(true, tx);
            })
            .id("brouyon.next_note")
            .menu("View")
            .key_equivalent(mac_shortcut("alt+down")),
        )
        .menu_item(
            MenuItem::new("Notes or Trash", |s: &mut Brouyon, tx: &mut Tx| {
                s.menu_toggle_trash(tx);
            })
            .id("brouyon.toggle_trash")
            .menu("View")
            .key_equivalent(mac_shortcut("cmd+shift+t")),
        )
        .menu_item(MenuItem::separator().menu("View"))
        .menu_item(
            MenuItem::new("Bigger Text", |s: &mut Brouyon, tx: &mut Tx| {
                s.menu_increase_text_size(tx);
            })
            .id("brouyon.bigger_text")
            .menu("View")
            .key_equivalent(mac_shortcut("cmd+=")),
        )
        .menu_item(
            MenuItem::new("Smaller Text", |s: &mut Brouyon, tx: &mut Tx| {
                s.menu_decrease_text_size(tx);
            })
            .id("brouyon.smaller_text")
            .menu("View")
            .key_equivalent(mac_shortcut("cmd+-")),
        )
        .menu_item(
            MenuItem::new("Actual Size", |s: &mut Brouyon, tx: &mut Tx| {
                s.menu_reset_text_size(tx);
            })
            .id("brouyon.actual_size")
            .menu("View")
            .key_equivalent(mac_shortcut("cmd+0")),
        )
        .menu_item(
            MenuItem::new("Keyboard Shortcuts", |s: &mut Brouyon, tx: &mut Tx| {
                s.menu_toggle_shortcuts(tx);
            })
            .id("brouyon.shortcuts")
            .menu("Help")
            .key_equivalent(mac_shortcut("cmd+/")),
        )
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
                    assert!(ratio >= 4.5, "{}: {ratio:.1}:1", theme.name);
                }
            }
        }
    }
}
