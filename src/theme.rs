//! Adapted from gpui-omarchy's theme, system_theme, and corners modules.
use crate::{config::ThemeMode, look::MAC};
use rune::{
    Color,
    color::{srgb_decode, srgb_encode},
};
use std::{fmt, fs, path::Path};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    Light,
    #[default]
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Corners {
    pub sm: f32,
    pub md: f32,
    pub full: f32,
}

impl Corners {
    pub fn from_rounding(rounding: f32) -> Self {
        if !rounding.is_finite() || rounding <= 0.0 {
            return Self::default();
        }
        let r = rounding;
        Self {
            sm: r / 2.0,
            md: r,
            full: 9999.0,
        }
    }

    pub const fn mac() -> Self {
        Self {
            sm: 4.0,
            md: 8.0,
            full: 9999.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub name: String,
    pub appearance: Appearance,
    pub background: Color,
    pub surface: Color,
    pub inset: Color,
    pub foreground: Color,
    pub secondary: Color,
    pub bright: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub selection: Color,
    pub border: Color,
    pub danger: Color,
    pub warning: Color,
    pub success: Color,
    pub mono_font: String,
}

#[derive(Debug)]
pub struct ThemeLoadError(String);

impl fmt::Display for ThemeLoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ThemeLoadError {}

pub fn rgb_hex(value: u32) -> Color {
    let r = ((value >> 16) & 0xff) as f32 / 255.0;
    let g = ((value >> 8) & 0xff) as f32 / 255.0;
    let b = (value & 0xff) as f32 / 255.0;
    Color {
        r: srgb_decode(r),
        g: srgb_decode(g),
        b: srgb_decode(b),
        a: 1.0,
    }
}

impl Theme {
    pub fn tokyo_night() -> Self {
        Self {
            name: "Tokyo Night".into(),
            appearance: Appearance::Dark,
            background: rgb_hex(0x1a1b26),
            surface: rgb_hex(0x24283b),
            inset: rgb_hex(0x13141c),
            foreground: rgb_hex(0xa9b1d6),
            secondary: rgb_hex(0xa9b1d6),
            bright: rgb_hex(0xc0caf5),
            accent: rgb_hex(0x7aa2f7),
            on_accent: rgb_hex(0x13141c),
            selection: rgb_hex(0x292e42),
            border: rgb_hex(0x414868),
            danger: rgb_hex(0xf7768e),
            warning: rgb_hex(0xe0af68),
            success: rgb_hex(0x9ece6a),
            mono_font: default_mono_font(),
        }
    }

    pub fn flexoki_light() -> Self {
        Self {
            name: "Flexoki Light".into(),
            appearance: Appearance::Light,
            background: rgb_hex(0xfffcf0),
            surface: rgb_hex(0xf2f0e5),
            inset: rgb_hex(0xe6e4d9),
            foreground: rgb_hex(0x100f0f),
            secondary: rgb_hex(0x575653),
            bright: rgb_hex(0x100f0f),
            accent: rgb_hex(0x205ea6),
            on_accent: rgb_hex(0xfffcf0),
            selection: rgb_hex(0xdad8ce),
            border: rgb_hex(0xb7b5ac),
            danger: rgb_hex(0xaf3029),
            warning: rgb_hex(0x855b00),
            success: rgb_hex(0x526600),
            mono_font: default_mono_font(),
        }
    }

    pub fn normal_fill(&self) -> Color {
        self.foreground.alpha(0.04)
    }

    pub fn hover_fill(&self) -> Color {
        self.foreground.alpha(0.08)
    }

    pub fn selected_fill(&self) -> Color {
        self.foreground.alpha(0.18)
    }

    pub fn pressed_fill(&self) -> Color {
        self.foreground.alpha(0.22)
    }

    pub fn control_border(&self) -> Color {
        self.foreground.alpha(0.40)
    }

    pub fn focus_border(&self) -> Color {
        self.foreground.alpha(0.25)
    }

    pub fn divider(&self) -> Color {
        self.foreground.alpha(0.12)
    }

    pub fn editor_selection(&self) -> Color {
        self.foreground.alpha(0.35)
    }

    pub fn placeholder(&self) -> Color {
        self.foreground.alpha(0.55)
    }

    pub fn system_from_home(home: Option<&Path>) -> Self {
        home.filter(|home| !home.as_os_str().is_empty())
            .and_then(|home| {
                let current = home.join(".local/state/omarchy/current");
                let path = match fs::symlink_metadata(&current) {
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        home.join(".config/omarchy/current")
                    }
                    _ => current,
                };
                Self::from_current_dir(path).ok()
            })
            .unwrap_or_else(Self::tokyo_night)
    }

    pub fn from_current_dir(path: impl AsRef<Path>) -> Result<Self, ThemeLoadError> {
        let path = path.as_ref();
        let file = path.join("theme/colors.toml");
        let contents = fs::read_to_string(&file)
            .map_err(|error| ThemeLoadError(format!("{}: {error}", file.display())))?;
        let name = fs::read_to_string(path.join("theme.name"))
            .ok()
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| "Omarchy".into());
        Self::from_colors_toml(name.trim(), &contents)
    }

    pub fn from_colors_toml(name: &str, contents: &str) -> Result<Self, ThemeLoadError> {
        let values: toml::Table =
            toml::from_str(contents).map_err(|error| ThemeLoadError(error.to_string()))?;
        let color = |keys: &[&str]| -> Result<Option<Color>, ThemeLoadError> {
            for key in keys {
                if let Some(value) = values.get(*key) {
                    let text = value
                        .as_str()
                        .ok_or_else(|| ThemeLoadError(format!("{key} must be a hex color")))?;
                    let hex = text
                        .strip_prefix('#')
                        .filter(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
                        .ok_or_else(|| ThemeLoadError(format!("{key} must use #RRGGBB")))?;
                    let value = u32::from_str_radix(hex, 16)
                        .map_err(|error| ThemeLoadError(error.to_string()))?;
                    return Ok(Some(rgb_hex(value)));
                }
            }
            Ok(None)
        };
        let required = |keys: &[&str]| {
            color(keys)?.ok_or_else(|| ThemeLoadError(format!("missing {}", keys[0])))
        };
        let background = required(&["background"])?;
        let foreground = required(&["foreground"])?;
        let accent = required(&["accent"])?;
        let appearance = match values.get("mode") {
            Some(toml::Value::String(mode)) if mode == "light" => Appearance::Light,
            Some(toml::Value::String(mode)) if mode == "dark" => Appearance::Dark,
            Some(_) => return Err(ThemeLoadError("mode must be dark or light".into())),
            None => {
                if background.luminance() > foreground.luminance() {
                    Appearance::Light
                } else {
                    Appearance::Dark
                }
            }
        };
        let surface = color(&["lighter_background"])?
            .unwrap_or_else(|| mix_srgb(background, foreground, 0.05));
        let inset =
            color(&["dark_background"])?.unwrap_or_else(|| mix_srgb(background, foreground, 0.08));
        let bright =
            color(&["bright_foreground", "selection_foreground", "cursor"])?.unwrap_or(foreground);
        let secondary = mix_srgb(background, foreground, 0.75);
        let danger = required(&["red", "color1"])?;
        let warning = required(&["yellow", "color3"])?;
        let success = required(&["green", "color2"])?;
        let on_accent =
            if contrast_ratio(accent, Color::BLACK) > contrast_ratio(accent, Color::WHITE) {
                Color::BLACK
            } else {
                Color::WHITE
            };
        Ok(Self {
            name: name.to_owned(),
            appearance,
            background,
            foreground,
            accent,
            on_accent,
            surface,
            inset,
            bright,
            secondary,
            selection: color(&["selection", "selection_background"])?
                .unwrap_or_else(|| mix_srgb(background, accent, 0.2)),
            border: color(&["muted", "color8"])?
                .unwrap_or_else(|| mix_srgb(background, foreground, 0.25)),
            danger,
            warning,
            success,
            mono_font: default_mono_font(),
        })
    }
}

pub fn resolve(
    mode: ThemeMode,
    system_dark: bool,
    system_accent: Color,
    omarchy_theme: &Theme,
    desktop_font: Option<&str>,
) -> Theme {
    let mut theme = match mode {
        ThemeMode::Omarchy if MAC => {
            if system_dark {
                Theme::tokyo_night()
            } else {
                Theme::flexoki_light()
            }
        }
        ThemeMode::Omarchy => omarchy_theme.clone(),
        ThemeMode::Light => Theme::flexoki_light(),
        ThemeMode::Dark => Theme::tokyo_night(),
    };
    if MAC {
        theme.accent = system_accent;
        let dark = rgb_hex(0x13141c);
        theme.on_accent =
            if contrast_ratio(system_accent, Color::WHITE) >= contrast_ratio(system_accent, dark) {
                Color::WHITE
            } else {
                dark
            };
        theme.mono_font = "Menlo".into();
    } else if let Some(font) = desktop_font.filter(|font| !font.trim().is_empty()) {
        theme.mono_font = font.to_owned();
    }
    theme
}

pub fn mix_srgb(a: Color, b: Color, amount: f32) -> Color {
    let amount = amount.clamp(0.0, 1.0);
    let mix_channel = |ca: f32, cb: f32| {
        let sa = srgb_encode(ca);
        let sb = srgb_encode(cb);
        srgb_decode(sa + (sb - sa) * amount)
    };
    Color {
        r: mix_channel(a.r, b.r),
        g: mix_channel(a.g, b.g),
        b: mix_channel(a.b, b.b),
        a: 1.0,
    }
}

pub fn contrast_ratio(a: Color, b: Color) -> f32 {
    let (la, lb) = (a.luminance(), b.luminance());
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

pub fn default_mono_font() -> String {
    if MAC {
        return "Menlo".into();
    }
    static FONT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    FONT.get_or_init(|| {
        crate::desktop::monospace_family().unwrap_or_else(|| "JetBrainsMono Nerd Font".into())
    })
    .clone()
}

#[cfg(unix)]
pub mod hyprland {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::unix::net::UnixStream;
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    const TIMEOUT: Duration = Duration::from_millis(250);

    pub fn sockets() -> Option<PathBuf> {
        let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
        let instance = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
        (!runtime.is_empty() && !instance.is_empty())
            .then(|| PathBuf::from(runtime).join("hypr").join(instance))
    }

    pub fn rounding(sockets: &Path) -> Option<u32> {
        let mut socket = UnixStream::connect(sockets.join(".socket.sock")).ok()?;
        socket.set_read_timeout(Some(TIMEOUT)).ok()?;
        socket.set_write_timeout(Some(TIMEOUT)).ok()?;
        socket.write_all(b"j/getoption decoration:rounding").ok()?;
        let mut reply = String::new();
        socket.read_to_string(&mut reply).ok()?;
        parse_rounding(&reply)
    }

    pub fn parse_rounding(reply: &str) -> Option<u32> {
        let reply: serde_json::Value = serde_json::from_str(reply).ok()?;
        u32::try_from(reply.get("int")?.as_i64()?).ok()
    }

    pub fn listen(sockets: &Path, on_reload: impl Fn() + Send + 'static) -> std::io::Result<()> {
        let socket = UnixStream::connect(sockets.join(".socket2.sock"))?;
        std::thread::Builder::new()
            .name("hyprland-events".into())
            .spawn(move || {
                for event in BufReader::new(socket).split(b'\n') {
                    let Ok(event) = event else { break };
                    if is_reload(&event) {
                        on_reload();
                    }
                }
            })?;
        Ok(())
    }

    pub fn is_reload(event: &[u8]) -> bool {
        event.starts_with(b"configreloaded>>")
    }
}

#[cfg(not(unix))]
pub mod hyprland {
    use std::path::{Path, PathBuf};
    pub fn sockets() -> Option<PathBuf> {
        None
    }
    pub fn rounding(_: &Path) -> Option<u32> {
        None
    }
    pub fn listen(_: &Path, _: impl Fn() + Send + 'static) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSI: &str = "background = '#fffcf0'\nforeground = '#100f0f'\naccent = '#205ea6'\ncolor1 = '#af3029'\ncolor2 = '#526600'\ncolor3 = '#855b00'\n";

    #[test]
    fn parses_ansi_colors_toml_and_infers_light_appearance() {
        let theme = Theme::from_colors_toml("Test", ANSI).unwrap();
        assert_eq!(theme.appearance, Appearance::Light);
        assert_eq!(theme.background, rgb_hex(0xfffcf0));
        assert_eq!(theme.foreground, rgb_hex(0x100f0f));
        assert_eq!(theme.accent, rgb_hex(0x205ea6));
        assert_eq!(theme.danger, rgb_hex(0xaf3029));
        assert_eq!(theme.success, rgb_hex(0x526600));
        assert_eq!(theme.warning, rgb_hex(0x855b00));
    }

    #[test]
    fn corners_project_by_role() {
        for flat in [0.0, -4.0, f32::NAN, f32::INFINITY] {
            assert_eq!(Corners::from_rounding(flat), Corners::default());
        }
        let rounded = Corners::from_rounding(6.0);
        assert!(rounded.sm.is_finite() && rounded.md.is_finite() && rounded.full.is_finite());
        assert!(0.0 < rounded.sm && rounded.sm <= rounded.md && rounded.md < rounded.full);
    }

    #[cfg(unix)]
    #[test]
    fn hyprland_rounding_parses_json_reply() {
        assert_eq!(
            hyprland::parse_rounding(
                r#"{"option": "decoration:rounding", "int": 6, "set": true }"#
            ),
            Some(6)
        );
        assert_eq!(hyprland::parse_rounding(r#"{"int": 0}"#), Some(0));
        assert_eq!(hyprland::parse_rounding(r#"{"int": -1}"#), None);
        assert_eq!(hyprland::parse_rounding("not json"), None);
        assert!(hyprland::is_reload(b"configreloaded>>"));
        assert!(!hyprland::is_reload(
            b"activewindow>>kitty,configreloaded>>"
        ));
    }

    #[test]
    fn builtin_palettes_and_resolved_accents_keep_readable_contrast() {
        for palette in [Theme::tokyo_night(), Theme::flexoki_light()] {
            assert!(
                contrast_ratio(palette.foreground, palette.background) >= 4.5,
                "{} foreground contrast too low",
                palette.name
            );
            assert!(
                contrast_ratio(palette.secondary, palette.background) >= 4.5,
                "{} secondary contrast too low",
                palette.name
            );
            assert!(
                contrast_ratio(palette.on_accent, palette.accent) >= 4.5,
                "{} on_accent contrast too low",
                palette.name
            );
        }
        let light_accent = resolve(
            ThemeMode::Omarchy,
            false,
            rgb_hex(0xffc600),
            &Theme::flexoki_light(),
            None,
        );
        assert!(
            contrast_ratio(light_accent.on_accent, light_accent.accent) >= 4.5,
            "resolved light accent must stay readable"
        );
        assert_eq!(Corners::from_rounding(f32::INFINITY), Corners::default());
        assert_eq!(Corners::from_rounding(f32::NAN), Corners::default());
    }
}
