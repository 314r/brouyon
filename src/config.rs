use crate::{
    checked::{IdleDelay, NotesDir, TextPercent, TextScale},
    store::replace_settings_file_atomically,
};
use serde::Deserialize;
use std::{
    env, fmt, fs, io,
    path::{Path, PathBuf},
};
use toml_edit::DocumentMut;

const DEFAULT_IDLE_MINUTES: f64 = 5.;
pub const BASE_REM_SIZE: f32 = 16.;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    Omarchy,
    Light,
    Dark,
}

impl ThemeMode {
    fn key(self) -> &'static str {
        match self {
            ThemeMode::Omarchy => "omarchy",
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum CopyFormat {
    #[default]
    Markdown,
    Text,
}

impl CopyFormat {
    pub const ALL: [Self; 2] = [Self::Markdown, Self::Text];

    fn key(self) -> &'static str {
        match self {
            CopyFormat::Markdown => "markdown",
            CopyFormat::Text => "text",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CopyFormat::Markdown => "Markdown",
            CopyFormat::Text => "text",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    path: PathBuf,
    pub default_notes_dir: NotesDir,
    pub notes_dir: NotesDir,
    pub idle: Option<IdleDelay>,
    pub theme: ThemeMode,
    pub text_percent: TextPercent,
    pub copy_as: CopyFormat,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct FileConfig {
    idle_minutes: Option<f64>,
    notes_dir: Option<String>,
    theme: Option<ThemeMode>,
    text_percent: Option<u32>,
    copy_as: Option<CopyFormat>,
}

impl Config {
    pub fn load() -> (Self, Option<String>) {
        let home = home_dir();
        let path = xdg_dir("XDG_CONFIG_HOME", ".config", &home).join("brouyon/config.toml");
        let data_home = xdg_dir("XDG_DATA_HOME", ".local/share", &home);
        Self::load_from(path, &data_home, &home)
    }

    fn load_from(path: PathBuf, data_home: &Path, home: &Path) -> (Self, Option<String>) {
        let (file, problem) = read_file_config(&path);
        (Self::resolve(file, path, data_home, home), problem)
    }

    fn resolve(file: FileConfig, path: PathBuf, data_home: &Path, home: &Path) -> Self {
        let default_notes_dir = NotesDir::try_new(data_home.join("brouyon"))
            .or_else(|| NotesDir::try_new(home.join(".local/share/brouyon")))
            .unwrap_or_else(|| {
                NotesDir::try_new(env::temp_dir().join("brouyon"))
                    .expect("temp_dir/brouyon is an absolute path")
            });
        let notes_dir = file
            .notes_dir
            .filter(|dir| !dir.trim().is_empty())
            .map(|dir| match dir.strip_prefix('~') {
                Some("") => home.to_owned(),
                Some(rest) if rest.starts_with('/') => home.join(rest.trim_start_matches('/')),
                _ => home.join(dir),
            })
            .and_then(NotesDir::try_new)
            .unwrap_or_else(|| default_notes_dir.clone());
        let minutes = file
            .idle_minutes
            .filter(|minutes| minutes.is_finite() && *minutes >= 0.)
            .unwrap_or(DEFAULT_IDLE_MINUTES);
        Self {
            path,
            default_notes_dir,
            notes_dir,
            idle: IdleDelay::from_minutes(minutes),
            theme: file.theme.unwrap_or_default(),
            text_percent: file
                .text_percent
                .map(TextPercent::nearest)
                .unwrap_or_default(),
            copy_as: file.copy_as.unwrap_or_default(),
        }
    }

    #[cfg(test)]
    pub fn for_test(notes_dir: &Path) -> Self {
        let dir = NotesDir::try_new(notes_dir).expect("test notes_dir must be absolute");
        Self {
            path: notes_dir.join(".settings/config.toml"),
            default_notes_dir: dir.clone(),
            notes_dir: dir,
            idle: IdleDelay::from_minutes(5.),
            theme: ThemeMode::default(),
            text_percent: TextPercent::default(),
            copy_as: CopyFormat::default(),
        }
    }

    #[cfg(test)]
    pub fn saved_text(&self) -> String {
        fs::read_to_string(&self.path).unwrap_or_default()
    }

    pub fn rem_px(&self, desktop_text_scale: TextScale) -> f32 {
        BASE_REM_SIZE * desktop_text_scale.get() * self.text_percent.get() as f32 / 100.
    }

    pub fn set_theme(&mut self, theme: ThemeMode) -> io::Result<()> {
        self.theme = theme;
        self.save("theme", Some(theme.key().into()))
    }

    pub fn set_text_percent(&mut self, percent: TextPercent) -> io::Result<()> {
        self.text_percent = percent;
        self.save("text_percent", Some(i64::from(percent.get()).into()))
    }

    pub fn set_copy_as(&mut self, format: CopyFormat) -> io::Result<()> {
        self.copy_as = format;
        self.save("copy_as", Some(format.key().into()))
    }

    pub fn set_idle(&mut self, idle: Option<IdleDelay>) -> io::Result<()> {
        self.idle = idle;
        let minutes = idle.map_or(0., |idle| idle.get().as_secs_f64() / 60.);
        let value = if minutes.fract() == 0. {
            (minutes as i64).into()
        } else {
            minutes.into()
        };
        self.save("idle_minutes", Some(value))
    }

    pub fn set_notes_dir(&mut self, dir: Option<NotesDir>) -> io::Result<()> {
        self.notes_dir = dir
            .clone()
            .unwrap_or_else(|| self.default_notes_dir.clone());
        let value = match &dir {
            Some(dir) => Some(
                dir.to_str()
                    .ok_or_else(|| invalid(&self.path, "the folder's name isn't UTF-8"))?
                    .into(),
            ),
            None => None,
        };
        self.save("notes_dir", value)
    }

    fn save(&self, key: &str, value: Option<toml_edit::Value>) -> io::Result<()> {
        let path = resolve_symlink_target(&self.path);
        let contents = match fs::read_to_string(&path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error),
        };
        toml::from_str::<FileConfig>(&contents).map_err(|error| invalid(&self.path, error))?;
        let mut document: DocumentMut = contents
            .parse()
            .map_err(|error| invalid(&self.path, error))?;
        match value {
            Some(mut value) => {
                if let Some(previous) = document.get(key).and_then(|item| item.as_value()) {
                    *value.decor_mut() = previous.decor().clone();
                }
                document[key] = toml_edit::Item::Value(value);
            }
            None => {
                document.remove(key);
            }
        }
        let updated = document.to_string();
        toml::from_str::<FileConfig>(&updated).map_err(|error| invalid(&self.path, error))?;

        let dir = path.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(dir)?;
        let name = path.file_name().and_then(|name| name.to_str());
        replace_settings_file_atomically(dir, name.unwrap_or("config.toml"), &updated)
    }
}

fn read_file_config(path: &Path) -> (FileConfig, Option<String>) {
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return (FileConfig::default(), Some(unreadable(path, error))),
    };
    match toml::from_str(&contents) {
        Ok(file) => (file, None),
        Err(error) => (
            FileConfig::default(),
            Some(unreadable(path, error.message())),
        ),
    }
}

fn unreadable(path: &Path, error: impl fmt::Display) -> String {
    format!(
        "Can't read {}: {error}. Using the default settings.",
        path.display()
    )
}

fn invalid(path: &Path, error: impl fmt::Display) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{}: {error}", path.display()),
    )
}

pub(crate) fn home_dir() -> PathBuf {
    env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

pub(crate) fn xdg_dir(variable: &str, fallback: &str, home: &Path) -> PathBuf {
    env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(fallback))
}

fn resolve_symlink_target(path: &Path) -> PathBuf {
    if let Ok(resolved) = fs::canonicalize(path) {
        return resolved;
    }
    let mut current = path.to_path_buf();
    for _ in 0..16 {
        let Ok(target) = fs::read_link(&current) else {
            break;
        };
        current = if target.is_absolute() {
            target
        } else {
            current.parent().unwrap_or(Path::new(".")).join(target)
        };
    }
    current
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn resolve(toml_text: &str) -> Config {
        let file: FileConfig = toml::from_str(toml_text).unwrap();
        Config::resolve(
            file,
            "/config/config.toml".into(),
            Path::new("/data"),
            Path::new("/home/me"),
        )
    }

    fn load(path: &Path) -> (Config, Option<String>) {
        Config::load_from(path.into(), Path::new("/data"), Path::new("/home/me"))
    }

    fn defaults(path: &Path) -> Config {
        Config {
            path: path.into(),
            ..resolve("")
        }
    }

    fn in_temp_dir(contents: Option<&str>) -> (tempfile::TempDir, Config) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("brouyon/config.toml");
        if let Some(contents) = contents {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, contents).unwrap();
        }
        let config = Config::resolve(FileConfig::default(), path, dir.path(), dir.path());
        (dir, config)
    }

    fn saved(config: &Config) -> String {
        fs::read_to_string(&config.path).unwrap()
    }

    fn reloaded(config: &Config) -> Config {
        let file = toml::from_str(&saved(config)).unwrap();
        Config::resolve(
            file,
            config.path.clone(),
            config.default_notes_dir.parent().unwrap(),
            config.default_notes_dir.parent().unwrap(),
        )
    }

    #[test]
    fn defaults_use_the_data_folder_five_minutes_and_the_desktop_theme() {
        let config = resolve("");
        assert_eq!(&*config.notes_dir, PathBuf::from("/data/brouyon"));
        assert_eq!(&*config.default_notes_dir, PathBuf::from("/data/brouyon"));
        assert_eq!(
            config.idle.map(IdleDelay::get),
            Some(Duration::from_secs(300))
        );
        assert_eq!(config.theme, ThemeMode::Omarchy);
        assert_eq!(config.text_percent.get(), 100);
        assert_eq!(config.copy_as, CopyFormat::Markdown);
    }

    #[test]
    fn idle_minutes_accepts_fractions_and_zero_disables_it() {
        assert_eq!(
            resolve("idle_minutes = 0.5").idle.map(IdleDelay::get),
            Some(Duration::from_secs(30))
        );
        assert_eq!(resolve("idle_minutes = 0").idle, None);
    }

    #[test]
    fn a_negative_idle_delay_falls_back_to_the_default() {
        assert_eq!(
            resolve("idle_minutes = -3.0").idle.map(IdleDelay::get),
            Some(Duration::from_secs(300))
        );
    }

    #[test]
    fn notes_dir_expands_a_leading_tilde() {
        assert_eq!(
            &*resolve(r#"notes_dir = "~/Notes""#).notes_dir,
            PathBuf::from("/home/me/Notes")
        );
        assert_eq!(
            &*resolve(r#"notes_dir = "/srv/notes""#).notes_dir,
            PathBuf::from("/srv/notes")
        );
    }

    #[test]
    fn an_idle_delay_too_long_or_too_short_to_count_is_brought_within_reach() {
        for (minutes, seconds) in [
            ("1e300", 31_536_000),
            ("1e17", 31_536_000),
            ("1e-9", 1),
            ("inf", 300),
            ("nan", 300),
        ] {
            let config = resolve(&format!("idle_minutes = {minutes}"));
            assert_eq!(
                config.idle.map(IdleDelay::get),
                Some(Duration::from_secs(seconds)),
                "{minutes}"
            );
        }
    }

    #[test]
    fn notes_dir_is_never_relative_to_wherever_the_app_was_launched() {
        assert_eq!(
            &*resolve(r#"notes_dir = "~""#).notes_dir,
            PathBuf::from("/home/me")
        );
        assert_eq!(
            &*resolve(r#"notes_dir = "Notes""#).notes_dir,
            PathBuf::from("/home/me/Notes")
        );
        assert_eq!(
            &*resolve(r#"notes_dir = """#).notes_dir,
            PathBuf::from("/data/brouyon")
        );
    }

    #[test]
    fn invalid_config_is_rejected_rather_than_half_applied() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        for invalid in [
            "idle_minutes = \"soon\"",
            "unknown_key = 1",
            "theme = \"blue\"",
            "copy_as = \"html\"",
        ] {
            fs::write(&path, format!("text_percent = 150\n{invalid}\n")).unwrap();
            let (config, problem) = load(&path);
            assert_eq!(config, defaults(&path), "{invalid}");
            assert!(problem.is_some(), "{invalid}");
        }
    }

    #[test]
    fn text_size_snaps_to_whole_steps_within_the_limits() {
        assert_eq!(resolve("text_percent = 134").text_percent.get(), 130);
        assert_eq!(resolve("text_percent = 135").text_percent.get(), 140);
        assert_eq!(resolve("text_percent = 10").text_percent.get(), 80);
        assert_eq!(resolve("text_percent = 900").text_percent.get(), 200);
        assert_eq!(resolve("text_percent = 4294967295").text_percent.get(), 200);
    }

    #[test]
    fn rem_size_combines_the_desktop_size_and_the_chosen_scale() {
        let config = resolve("text_percent = 150");
        assert_eq!(config.rem_px(TextScale::new(1.).unwrap()), 24.);
        assert_eq!(config.rem_px(TextScale::new(2.).unwrap()), 48.);
    }

    #[test]
    fn a_missing_settings_file_is_not_a_problem() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        assert_eq!(load(&path), (defaults(&path), None));
    }

    #[test]
    fn an_invalid_settings_file_gives_the_defaults_and_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "idle_minutes = 7\nunknown_key = 1\n").unwrap();

        let (config, problem) = load(&path);
        assert_eq!(config, defaults(&path), "not half applied");
        let problem = problem.unwrap();
        assert!(problem.contains(path.to_str().unwrap()), "{problem}");
        assert!(problem.contains("unknown_key"), "{problem}");
        assert!(problem.contains("default settings"), "{problem}");
    }

    #[test]
    fn a_settings_file_that_cannot_be_opened_is_a_problem_too() {
        let dir = tempfile::tempdir().unwrap();
        let (config, problem) = load(dir.path());
        assert_eq!(config, defaults(dir.path()));
        assert!(problem.unwrap().contains("default settings"));
    }

    #[test]
    fn saving_creates_the_file_and_every_setting_survives_a_restart() {
        let (_dir, mut config) = in_temp_dir(None);
        config.set_theme(ThemeMode::Light).unwrap();
        config.set_text_percent(TextPercent::nearest(120)).unwrap();
        config.set_idle(IdleDelay::from_minutes(10.)).unwrap();
        config
            .set_notes_dir(Some(NotesDir::try_new("/srv/notes").unwrap()))
            .unwrap();
        config.set_copy_as(CopyFormat::Text).unwrap();
        assert_eq!(reloaded(&config), config);
        assert_eq!(config.copy_as, CopyFormat::Text);
        assert_eq!(config.theme, ThemeMode::Light);
        assert_eq!(config.text_percent.get(), 120);
        assert_eq!(
            config.idle.map(IdleDelay::get),
            Some(Duration::from_secs(600))
        );
        assert_eq!(&*config.notes_dir, PathBuf::from("/srv/notes"));
    }

    #[test]
    fn idle_minutes_are_written_as_people_would_write_them() {
        let (_dir, mut config) = in_temp_dir(None);
        config.set_idle(IdleDelay::from_minutes(10.)).unwrap();
        assert_eq!(saved(&config), "idle_minutes = 10\n");
        config.set_idle(None).unwrap();
        assert_eq!(saved(&config), "idle_minutes = 0\n");
        config.set_idle(IdleDelay::from_minutes(1.5)).unwrap();
        assert_eq!(saved(&config), "idle_minutes = 1.5\n");
        assert_eq!(
            reloaded(&config).idle.map(IdleDelay::get),
            Some(Duration::from_secs(90))
        );
    }

    #[test]
    fn the_default_folder_is_stored_by_having_no_key() {
        let (_dir, mut config) = in_temp_dir(None);
        config
            .set_notes_dir(Some(NotesDir::try_new("/srv/notes").unwrap()))
            .unwrap();
        assert!(saved(&config).contains("notes_dir"));
        config.set_notes_dir(None).unwrap();
        assert!(!saved(&config).contains("notes_dir"));
        assert_eq!(config.notes_dir, config.default_notes_dir);
    }

    #[test]
    fn saving_keeps_comments_and_other_settings() {
        let (_dir, mut config) = in_temp_dir(Some(
            "# my setup\nnotes_dir = \"~/Notes\" # synced\nidle_minutes = 5\n",
        ));
        config.set_theme(ThemeMode::Dark).unwrap();
        config.set_idle(IdleDelay::from_minutes(1.)).unwrap();
        let text = saved(&config);
        assert!(text.contains("# my setup"), "{text}");
        assert!(text.contains("notes_dir = \"~/Notes\" # synced"), "{text}");
        assert!(text.contains("theme = \"dark\""), "{text}");
        assert!(text.contains("idle_minutes = 1"), "{text}");
    }

    #[test]
    fn saving_keeps_the_comment_beside_the_setting_it_changes() {
        let (_dir, mut config) = in_temp_dir(Some(
            "theme = \"light\" # easier in the sun\nnotes_dir = \"~/Notes\" # synced\n",
        ));
        config.set_theme(ThemeMode::Dark).unwrap();
        config
            .set_notes_dir(Some(NotesDir::try_new("/srv/notes").unwrap()))
            .unwrap();
        assert_eq!(
            saved(&config),
            "theme = \"dark\" # easier in the sun\nnotes_dir = \"/srv/notes\" # synced\n"
        );
    }

    #[test]
    fn a_folder_whose_name_cannot_be_saved_is_still_used_this_session() {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
        let (_dir, mut config) = in_temp_dir(None);
        let folder = PathBuf::from(OsStr::from_bytes(b"/srv/not\xffutf8"));
        assert!(
            config
                .set_notes_dir(Some(NotesDir::try_new(&folder).unwrap()))
                .is_err()
        );
        assert_eq!(&*config.notes_dir, folder);
    }

    #[test]
    fn a_settings_file_that_is_a_link_stays_one() {
        let (dir, mut config) = in_temp_dir(None);
        let real = dir.path().join("dotfiles/config.toml");
        fs::create_dir_all(real.parent().unwrap()).unwrap();
        fs::write(&real, "# kept in a repository\nidle_minutes = 5\n").unwrap();
        fs::create_dir_all(config.path.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&real, &config.path).unwrap();

        config.set_theme(ThemeMode::Dark).unwrap();
        assert!(fs::symlink_metadata(&config.path).unwrap().is_symlink());
        assert_eq!(
            fs::read_to_string(&real).unwrap(),
            "# kept in a repository\nidle_minutes = 5\ntheme = \"dark\"\n"
        );
    }

    #[test]
    fn a_dangling_symlink_config_stays_a_symlink_and_writes_target() {
        let (dir, mut config) = in_temp_dir(None);
        let real = dir.path().join("dotfiles/config.toml");
        fs::create_dir_all(config.path.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&real, &config.path).unwrap();

        config.set_theme(ThemeMode::Dark).unwrap();
        assert!(fs::symlink_metadata(&config.path).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&real).unwrap(), "theme = \"dark\"\n");
    }

    #[test]
    fn a_config_with_invalid_table_for_a_known_key_is_never_overwritten() {
        let original = "[theme]\nfoo = 1\n";
        let (_dir, mut config) = in_temp_dir(Some(original));
        assert!(config.set_theme(ThemeMode::Dark).is_err());
        assert_eq!(saved(&config), original);
    }

    #[test]
    fn a_file_the_app_cannot_read_is_never_replaced() {
        for broken in ["this is not toml =", "unknown_key = 1\n"] {
            let (_dir, mut config) = in_temp_dir(Some(broken));
            let error = config.set_theme(ThemeMode::Dark).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            assert_eq!(saved(&config), broken, "the file is untouched");
            assert_eq!(config.theme, ThemeMode::Dark, "still applies this session");
        }
    }

    #[test]
    fn saving_leaves_no_temporary_file() {
        let (_dir, mut config) = in_temp_dir(None);
        config.set_theme(ThemeMode::Dark).unwrap();
        let names: Vec<_> = fs::read_dir(config.path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["config.toml"]);
    }
}
