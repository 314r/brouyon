mod app;
mod checked;
mod config;
mod desktop;
mod icons;
mod kept;
mod lists;
mod look;
mod macos;
mod markdown;
mod settings;
mod shortcuts;
mod store;
mod theme;
mod title_bar;
mod ui;
mod watch;

use app::Brouyon;
use config::Config;
use desktop::Desktop;
use look::MAC;
use rune::{App, AppSpec, WindowOptions};
use std::{io, process::ExitCode, sync::Mutex};
use store::Store;

static STARTUP: Mutex<Option<Brouyon>> = Mutex::new(None);

fn init_main() -> Brouyon {
    STARTUP
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .expect("main state initialized before App::run")
}

fn open_store(config: &mut Config) -> io::Result<(Store, Option<String>)> {
    match Store::open(&config.notes_dir) {
        Ok(store) => Ok((store, None)),
        Err(error) if config.notes_dir == config.default_notes_dir => Err(error),
        Err(error) => {
            let message = format!(
                "Can't use {}: {error}. Using the default folder for now.",
                config.notes_dir.display()
            );
            config.notes_dir = config.default_notes_dir.clone();
            Store::open(&config.notes_dir).map(|store| (store, Some(message)))
        }
    }
}

fn startup_problem(problems: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    let problems: Vec<_> = problems.into_iter().flatten().collect();
    (!problems.is_empty()).then(|| problems.join(" "))
}

fn main() -> ExitCode {
    rune::prewarm_gpu();

    let (mut config, config_problem) = Config::load();
    let (store, folder_problem) = match open_store(&mut config) {
        Ok(opened) => opened,
        Err(error) => {
            eprintln!("brouyon: can't use {}: {error}", config.notes_dir.display());
            return ExitCode::FAILURE;
        }
    };
    let desktop = Desktop::read_initial();
    let initial_font = desktop.font.clone();
    let initial_rem = config.rem_px(desktop.text_scale);
    let problem = startup_problem([config_problem, folder_problem]);

    *STARTUP.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(Brouyon::new(store, config, desktop, problem));

    let font_ref: &'static str = match initial_font {
        Some(font) => Box::leak(font.into_boxed_str()),
        None => theme::default_mono_font(),
    };
    let spec = AppSpec {
        min_size: Some((480.0, 320.0)),
        families: (font_ref, font_ref),
        poll: Some(|s: &mut Brouyon, now, tx| s.poll(now, tx)),
        ..AppSpec::new("Brouyon", (1060.0, 760.0), init_main, app::view)
    };

    let mut app = App::new(spec)
        .app_id("brouyon")
        .window_options(WindowOptions {
            transparent: true,
            min_size: Some((480.0, 320.0)),
            ..Default::default()
        })
        .centered()
        .on_focus(|s: &mut Brouyon, focused, tx| s.on_focus(focused, tx))
        .on_key_capture(|s: &mut Brouyon, ev, tx| s.on_key_capture(ev, tx))
        .on_close_request(|s: &mut Brouyon, tx| s.on_close_request(tx))
        .on_close(|s: &mut Brouyon, _| s.on_close());

    if title_bar::DRAWN {
        app = app.titlebar(title_bar::titlebar(title_bar::BAR_HEIGHT * initial_rem));
    }
    if MAC {
        app = macos::apply_menus(app);
    }

    let app_handle = app.handle();
    let handle_for_window = app_handle.clone();
    let handle_for_ready = app_handle;
    app.on_window(move |window_handle| {
        let main_app = handle_for_window.clone();
        let window_handle = window_handle.clone();
        handle_for_window.update(move |s, _| {
            s.attach_handles(main_app.clone(), window_handle.clone());
        });
    })
    .on_ready(move |_| {
        handle_for_ready.update(|s, _| s.start_watchers());
    })
    .run();
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;
    use checked::NotesDir;
    use std::fs;

    #[test]
    fn a_missing_folder_falls_back_to_the_default_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::for_test(&dir.path().join("default"));
        let blocked = dir.path().join("blocked");
        fs::write(&blocked, "").unwrap();
        config.notes_dir = NotesDir::try_new(blocked.join("notes")).unwrap();

        let (_store, problem) = open_store(&mut config).unwrap();
        assert_eq!(&*config.notes_dir, dir.path().join("default"));
        assert!(problem.unwrap().contains("Using the default folder"));
        assert!(config.saved_text().is_empty(), "the setting is left alone");
    }

    #[test]
    fn a_usable_folder_has_nothing_to_report() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = Config::for_test(dir.path());
        let (_store, problem) = open_store(&mut config).unwrap();
        assert_eq!(problem, None);
        assert_eq!(&*config.notes_dir, dir.path());
    }

    #[test]
    fn an_unusable_default_folder_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("blocked");
        fs::write(&blocked, "").unwrap();
        let mut config = Config::for_test(&blocked.join("notes"));
        assert!(open_store(&mut config).is_err());
    }
}
