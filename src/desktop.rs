use crate::{
    checked::TextScale,
    config::{home_dir, xdg_dir},
    look::MAC,
    macos,
    theme::{Corners, Theme, hyprland},
    watch::FolderWatcher,
};
use rune::Color;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};

const OMARCHY_BASELINE_FONT_SIZE: f32 = 12.0;
/// What `o.transparent_window` gives a window, when it's active and when it's not.
const WINDOW_OPACITY: (f32, f32) = (0.985, 0.96);
const GLASS_OPACITY: f32 = 0.65;
/// A theme switch removes a folder before moving the next one into place, and a font
/// change empties a file before writing it, so reading waits for such a burst to end.
const SETTLE: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Transparency {
    #[default]
    Opaque,
    Transparent,
    Glassy,
}

impl Transparency {
    pub fn alpha(self, active: bool) -> f32 {
        let window = if active {
            WINDOW_OPACITY.0
        } else {
            WINDOW_OPACITY.1
        };
        match self {
            Self::Opaque => 1.0,
            Self::Transparent => window,
            Self::Glassy => GLASS_OPACITY * window,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Desktop {
    pub transparency: Transparency,
    pub text_scale: TextScale,
    pub font: Option<String>,
    pub corners: Corners,
    pub omarchy_theme: Theme,
}

impl Default for Desktop {
    fn default() -> Self {
        Self {
            transparency: Transparency::Opaque,
            text_scale: TextScale::default(),
            font: None,
            corners: if MAC {
                Corners::mac()
            } else {
                Corners::default()
            },
            omarchy_theme: Theme::tokyo_night(),
        }
    }
}

impl Desktop {
    pub fn read_initial() -> Self {
        if MAC {
            return Self {
                corners: Corners::mac(),
                font: Some(macos::mono_font().into()),
                ..Self::default()
            };
        }
        let font_child = spawn_monospace_family();
        let paths = Paths::from_env();
        let corners = hyprland::sockets()
            .and_then(|sockets| hyprland::rounding(&sockets))
            .map(|r| Corners::from_rounding(r as f32))
            .unwrap_or_default();
        let transparency = paths.transparency();
        let text_scale = paths.text_scale();
        let omarchy_theme = Theme::system_from_home(Some(&paths.home));
        let font = font_child.and_then(finish_monospace_family);
        Self {
            transparency,
            text_scale,
            font,
            corners,
            omarchy_theme,
        }
    }

    fn read_from(paths: &Paths, corners: Corners, font: Option<String>) -> Self {
        Self {
            transparency: paths.transparency(),
            text_scale: paths.text_scale(),
            font,
            corners,
            omarchy_theme: Theme::system_from_home(Some(&paths.home)),
        }
    }
}

pub fn root_background(theme: &Theme, desktop: &Desktop, active: bool) -> Color {
    let alpha = if MAC {
        macos::sidebar_opacity(theme)
    } else {
        desktop.transparency.alpha(active)
    };
    theme.background.alpha(alpha)
}

pub fn content_background(theme: &Theme) -> Color {
    if MAC {
        theme.background
    } else {
        Color::TRANSPARENT
    }
}

pub fn corners(desktop: &Desktop) -> Corners {
    if MAC { Corners::mac() } else { desktop.corners }
}

pub fn spawn_watcher(shared: Arc<Mutex<Desktop>>, wake: impl Fn() + Send + Sync + 'static) {
    if MAC {
        return;
    }
    let wake = Arc::new(wake);
    let paths = Paths::from_env();

    if let Some(sockets) = hyprland::sockets() {
        let shared_corners = Arc::clone(&shared);
        let wake_corners = Arc::clone(&wake);
        let sockets_for_cb = sockets.clone();
        if let Err(error) = hyprland::listen(&sockets, move || {
            if let Some(rounding) = hyprland::rounding(&sockets_for_cb) {
                let next = Corners::from_rounding(rounding as f32);
                let mut guard = shared_corners.lock().unwrap_or_else(|e| e.into_inner());
                if guard.corners != next {
                    guard.corners = next;
                    drop(guard);
                    wake_corners();
                }
            }
        }) {
            eprintln!("brouyon: can't follow Hyprland's corners: {error}");
        }
    }

    let watcher = match FolderWatcher::new(paths.folders().to_vec(), true) {
        Ok(watcher) => watcher,
        Err(error) => {
            eprintln!("brouyon: can't watch the desktop's settings: {error}");
            return;
        }
    };
    let _ = std::thread::Builder::new()
        .name("desktop-watcher".into())
        .spawn(move || {
            let mut watcher = watcher;
            let mut fonts = fonts_stamp(&paths);
            while watcher.recv_settled(SETTLE) {
                let (previous_font, current_corners) = {
                    let guard = shared.lock().unwrap_or_else(|e| e.into_inner());
                    (guard.font.clone(), guard.corners)
                };
                let (next, next_fonts) = reread(
                    &paths,
                    previous_font,
                    current_corners,
                    fonts,
                    monospace_family,
                );
                fonts = next_fonts;
                let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
                let updated = Desktop {
                    corners: guard.corners,
                    ..next
                };
                if *guard != updated {
                    *guard = updated;
                    drop(guard);
                    wake();
                }
            }
        });
}

fn reread(
    paths: &Paths,
    mut font: Option<String>,
    corners: Corners,
    fonts: Option<FontsStamp>,
    monospace: impl FnOnce() -> Option<String>,
) -> (Desktop, Option<FontsStamp>) {
    let stamp = fonts_stamp(paths);
    let next_fonts = if stamp != fonts {
        if stamp.is_none() {
            None
        } else if let Some(chosen) = monospace() {
            font = Some(chosen);
            stamp
        } else {
            fonts
        }
    } else {
        stamp
    };
    let next = Desktop::read_from(paths, corners, font);
    (next, next_fonts)
}

type FontsStamp = (SystemTime, u64);

fn fonts_stamp(paths: &Paths) -> Option<FontsStamp> {
    let metadata = fs::metadata(paths.fontconfig.join("fonts.conf")).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

fn spawn_monospace_family() -> Option<Child> {
    Command::new("fc-match")
        .args(["monospace", "-f", "%{family}"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()
}

fn finish_monospace_family(child: Child) -> Option<String> {
    let output = child
        .wait_with_output()
        .ok()
        .filter(|output| output.status.success())?;
    first_family(&String::from_utf8(output.stdout).ok()?)
}

/// fontconfig is where `omarchy font set` records the choice.
pub fn monospace_family() -> Option<String> {
    finish_monospace_family(spawn_monospace_family()?)
}

fn first_family(families: &str) -> Option<String> {
    let family = families.lines().next()?.split(',').next()?.trim();
    (!family.is_empty()).then(|| family.to_owned())
}

#[derive(Clone, Debug)]
struct Paths {
    home: PathBuf,
    toggles: PathBuf,
    current: PathBuf,
    config: PathBuf,
    fontconfig: PathBuf,
}

impl Paths {
    fn from_env() -> Self {
        let home = home_dir();
        let state_home = xdg_dir("XDG_STATE_HOME", ".local/state", &home);
        Self::new(&home, &state_home)
    }

    fn new(home: &Path, state_home: &Path) -> Self {
        Self {
            home: home.to_path_buf(),
            toggles: state_home.join("omarchy/toggles/hypr"),
            current: home.join(".local/state/omarchy/current"),
            config: home.join(".config/omarchy"),
            fontconfig: home.join(".config/fontconfig"),
        }
    }

    fn theme(&self) -> PathBuf {
        self.current.join("theme")
    }

    fn transparency(&self) -> Transparency {
        if !self.current.exists() || self.toggles.join("window-opaque.lua").exists() {
            Transparency::Opaque
        } else if self.toggles.join("window-glassy.lua").exists() {
            Transparency::Glassy
        } else {
            Transparency::Transparent
        }
    }

    fn text_scale(&self) -> TextScale {
        [
            self.config.join("shell.toml"),
            self.theme().join("shell.toml"),
        ]
        .iter()
        .filter_map(|path| fs::read_to_string(path).ok())
        .find_map(|contents| text_scale_from(&contents))
        .unwrap_or_default()
    }

    fn folders(&self) -> [PathBuf; 5] {
        [
            self.toggles.clone(),
            self.current.clone(),
            self.theme(),
            self.config.clone(),
            self.fontconfig.clone(),
        ]
    }
}

fn text_scale_from(shell_toml: &str) -> Option<TextScale> {
    let table: toml::Table = shell_toml.parse().ok()?;
    let font = table.get("font")?.as_table()?;
    let value = font.get("base-size")?;
    let size = value
        .as_float()
        .or_else(|| value.as_integer().map(|n| n as f64))? as f32;
    TextScale::new(size / OMARCHY_BASELINE_FONT_SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::testing::{events, nothing_arrives, settle, take_change, wait_for_event};

    fn omarchy() -> (tempfile::TempDir, Paths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path(), &dir.path().join(".local/state"));
        for folder in paths.folders() {
            fs::create_dir_all(folder).unwrap();
        }
        (dir, paths)
    }

    fn touch(path: PathBuf) {
        fs::write(path, "").unwrap();
    }

    #[test]
    fn the_mode_is_read_the_way_omarchy_reads_it() {
        let (_dir, paths) = omarchy();
        assert_eq!(paths.transparency(), Transparency::Transparent);

        touch(paths.toggles.join("window-glassy.lua"));
        assert_eq!(paths.transparency(), Transparency::Glassy);

        touch(paths.toggles.join("window-opaque.lua"));
        assert_eq!(paths.transparency(), Transparency::Opaque, "opaque wins");

        fs::remove_file(paths.toggles.join("window-glassy.lua")).unwrap();
        assert_eq!(paths.transparency(), Transparency::Opaque);
    }

    #[test]
    fn the_mode_stays_put_while_a_theme_is_being_switched() {
        let (_dir, paths) = omarchy();
        touch(paths.toggles.join("window-glassy.lua"));
        fs::remove_dir_all(paths.theme()).unwrap();
        assert_eq!(paths.transparency(), Transparency::Glassy);
    }

    #[test]
    fn without_omarchy_a_window_is_solid_and_unscaled() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(dir.path(), &dir.path().join(".local/state"));
        let read = Desktop::read_from(&paths, Corners::default(), None);
        assert_eq!(read.transparency, Transparency::Opaque);
        assert_eq!(read.text_scale, TextScale::default());
        assert_eq!(read.font, None);
    }

    #[test]
    fn toggles_follow_xdg_state_home_but_the_theme_stays_under_home() {
        let home = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        let toggles = state.path().join("omarchy/toggles/hypr");
        let config = home.path().join(".config/omarchy");
        let current = home.path().join(".local/state/omarchy/current");
        for folder in [&toggles, &config, &current] {
            fs::create_dir_all(folder).unwrap();
        }
        touch(toggles.join("window-glassy.lua"));
        fs::write(config.join("shell.toml"), "[font]\nbase-size = 24").unwrap();

        let read = Desktop::read_from(
            &Paths::new(home.path(), state.path()),
            Corners::default(),
            None,
        );
        assert_eq!(read.transparency, Transparency::Glassy);
        assert_eq!(read.text_scale, TextScale::new(2.0).unwrap());
    }

    #[test]
    fn transparency_modes_order_window_opacity_monotonically() {
        assert_eq!(Transparency::Opaque.alpha(true), 1.0);
        assert_eq!(Transparency::Opaque.alpha(false), 1.0);
        assert!(Transparency::Transparent.alpha(true) < 1.0);
        assert!(Transparency::Transparent.alpha(false) < Transparency::Transparent.alpha(true));
        assert!(Transparency::Glassy.alpha(true) < Transparency::Transparent.alpha(false));
        assert!(Transparency::Glassy.alpha(false) < Transparency::Glassy.alpha(true));
        assert!(Transparency::Glassy.alpha(false) > 0.0);
    }

    #[test]
    fn the_users_text_size_comes_before_the_themes() {
        let (_dir, paths) = omarchy();
        assert_eq!(
            Desktop::read_from(&paths, Corners::default(), None)
                .text_scale
                .get(),
            1.0
        );

        fs::write(paths.theme().join("shell.toml"), "[font]\nbase-size = 18").unwrap();
        assert_eq!(
            Desktop::read_from(&paths, Corners::default(), None)
                .text_scale
                .get(),
            1.5
        );

        fs::write(paths.config.join("shell.toml"), "[font]\nbase-size = 24").unwrap();
        assert_eq!(
            Desktop::read_from(&paths, Corners::default(), None)
                .text_scale
                .get(),
            2.0
        );

        for invalid in [
            "[bar]\nsize = 3",
            "[font]\nbase-size = 0",
            "[font]\nbase-size = inf",
            "not toml =",
        ] {
            fs::write(paths.config.join("shell.toml"), invalid).unwrap();
            assert_eq!(
                Desktop::read_from(&paths, Corners::default(), None)
                    .text_scale
                    .get(),
                1.5,
                "invalid user shell.toml ({invalid:?}) falls back to theme scale"
            );
        }
    }

    #[test]
    fn the_font_is_only_looked_up_when_its_file_changes() {
        let (_dir, paths) = omarchy();
        let unexpected = || panic!("the file hasn't changed");

        let stamp = fonts_stamp(&paths);
        let (next, stamp) = reread(&paths, None, Corners::default(), stamp, unexpected);
        assert_eq!(next.font, None);

        fs::write(paths.fontconfig.join("fonts.conf"), "<fontconfig/>").unwrap();
        let (next, stamp) = reread(&paths, None, Corners::default(), stamp, || {
            Some("Chosen".into())
        });
        assert_eq!(next.font, Some("Chosen".into()));

        let (later, stamp) = reread(
            &paths,
            next.font.clone(),
            Corners::default(),
            stamp,
            unexpected,
        );
        assert_eq!(later.font, Some("Chosen".into()), "and then it's kept");

        fs::write(
            paths.fontconfig.join("fonts.conf"),
            "<fontconfig></fontconfig>",
        )
        .unwrap();
        let (failed, stamp) = reread(
            &paths,
            later.font.clone(),
            Corners::default(),
            stamp,
            || None,
        );
        assert_eq!(
            failed.font,
            Some("Chosen".into()),
            "a failed lookup keeps it"
        );
        let (recovered, _) = reread(
            &paths,
            failed.font.clone(),
            Corners::default(),
            stamp,
            || Some("Recovered".into()),
        );
        assert_eq!(
            recovered.font,
            Some("Recovered".into()),
            "a failed lookup retries on the next cycle instead of being stuck forever"
        );
    }

    fn watch(paths: &Paths) -> (FolderWatcher, async_channel::Receiver<()>) {
        let watcher = FolderWatcher::new(paths.folders().to_vec(), true).unwrap();
        let events = events(&watcher);
        (watcher, events)
    }

    #[test]
    fn a_change_of_mode_is_noticed() {
        let (_dir, paths) = omarchy();
        let (_watcher, events) = watch(&paths);
        touch(paths.toggles.join("window-glassy.lua"));
        wait_for_event(&events);
        assert_eq!(paths.transparency(), Transparency::Glassy);
    }

    #[test]
    fn a_toggles_folder_created_later_is_noticed() {
        let (_dir, paths) = omarchy();
        fs::remove_dir_all(paths.toggles.parent().unwrap()).unwrap();
        let (mut watcher, events) = watch(&paths);

        fs::create_dir_all(&paths.toggles).unwrap();
        take_change(&mut watcher);

        touch(paths.toggles.join("window-glassy.lua"));
        wait_for_event(&events);
        assert_eq!(paths.transparency(), Transparency::Glassy);
    }

    #[test]
    fn a_replaced_theme_folder_is_still_watched() {
        let (dir, paths) = omarchy();
        let (mut watcher, events) = watch(&paths);

        let next = dir.path().join(".local/state/omarchy/current/next-theme");
        fs::create_dir_all(&next).unwrap();
        fs::remove_dir_all(paths.theme()).unwrap();
        #[expect(
            clippy::disallowed_methods,
            reason = "test simulates external atomic theme swap"
        )]
        fs::rename(&next, paths.theme()).unwrap();
        take_change(&mut watcher);

        fs::write(paths.theme().join("shell.toml"), "[font]\nbase-size = 18").unwrap();
        wait_for_event(&events);
        assert_eq!(paths.text_scale().get(), 1.5);
    }

    #[test]
    fn a_file_renamed_into_place_is_noticed() {
        let (_dir, paths) = omarchy();
        let (_watcher, events) = watch(&paths);
        let temporary = paths.config.join(".shell.toml.tmp");
        fs::write(&temporary, "[font]\nbase-size = 24").unwrap();
        settle(&events);

        #[expect(
            clippy::disallowed_methods,
            reason = "test simulates external atomic config rename"
        )]
        fs::rename(&temporary, paths.config.join("shell.toml")).unwrap();
        wait_for_event(&events);
        assert_eq!(paths.text_scale().get(), 2.0);
    }

    #[test]
    fn reading_the_settings_does_not_set_off_the_watcher() {
        let (_dir, paths) = omarchy();
        fs::write(paths.config.join("shell.toml"), "[font]\nbase-size = 18").unwrap();
        let (_watcher, events) = watch(&paths);
        settle(&events);

        Desktop::read_from(&paths, Corners::default(), None);
        nothing_arrives(&events);
    }
}
