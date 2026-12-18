use crate::{
    app::Brouyon,
    checked::{IdleDelay, NotesDir, TextPercent},
    config::{Config, ThemeMode},
    desktop::{self, Desktop},
    icons, kept,
    look::MAC,
    macos,
    shortcuts::is_primary,
    theme,
    title_bar::{self, BAR_HEIGHT},
    ui::{ButtonVariant, Ui},
};
use rune::{
    Align, App, AppHandle, AppSpec, Color, Cursor, Cx, El, FileDialogOptions, Icon, Key, KeyEvent,
    ScrollSpec, Side, SystemMaterial, Tx, WindowHandle, WindowOptions, WindowSpec, col, el, icon,
    row, text,
};
use rune_kit::ScrollBar;
use std::sync::{Arc, Mutex};

const IDLE_MINUTES: [f64; 8] = [0.0, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0];

const DESKTOP_THEME: &str = if MAC { "System" } else { "Omarchy" };

const THEME_HELP: &str = if MAC {
    "System follows macOS between light and dark as it changes. Light and Dark stay put."
} else {
    "Omarchy follows the current desktop theme and its changes. Light and Dark only set the \
     colours: window transparency, the corners, the font and the text size still follow the \
     desktop."
};

const TEXT_SIZE_HELP: &str = if MAC {
    "Scales the text throughout Brouyon. In the main window, ⌘+, ⌘− and ⌘0 do the same."
} else {
    "Scales the desktop's text size throughout Brouyon. In the main window, Ctrl+Plus, \
     Ctrl+Minus and Ctrl+0 do the same."
};

#[derive(Clone, Debug, PartialEq)]
pub struct SettingsSnapshot {
    pub config: Config,
    pub desktop: Desktop,
    pub settings_problem: Option<String>,
}

pub struct SettingsBridge {
    pub snapshot: SettingsSnapshot,
    pub rev: u64,
    pub main_app: Option<AppHandle<Brouyon>>,
    pub main_window: Option<WindowHandle>,
    pub settings_window: Option<WindowHandle>,
    pub settings_app: Option<AppHandle<SettingsState>>,
}

impl SettingsBridge {
    pub fn new(config: Config, desktop: Desktop, settings_problem: Option<String>) -> Self {
        Self {
            snapshot: SettingsSnapshot {
                config,
                desktop,
                settings_problem,
            },
            rev: 0,
            main_app: None,
            main_window: None,
            settings_window: None,
            settings_app: None,
        }
    }

    pub fn wake_settings(&self) {
        if let Some(app) = &self.settings_app {
            app.wake();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Appearance,
    Notes,
    About,
}

impl Section {
    const ALL: [Self; 3] = [Self::Appearance, Self::Notes, Self::About];

    fn title(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Notes => "Notes",
            Self::About => "About",
        }
    }

    fn icon(self) -> &'static Icon {
        match self {
            Self::Appearance => &icons::PALETTE,
            Self::Notes => &icons::FILE_TEXT,
            Self::About => &icons::INFO,
        }
    }
}

pub fn idle_options(current: Option<IdleDelay>) -> Vec<Option<IdleDelay>> {
    let mut options = IDLE_MINUTES.map(IdleDelay::from_minutes).to_vec();
    if !options.contains(&current) {
        options.push(current);
        options.sort();
    }
    options
}

pub fn idle_label(idle: Option<IdleDelay>) -> String {
    match idle.map(|idle| idle.get().as_secs()) {
        None => "Never".into(),
        Some(60) => "After 1 minute".into(),
        Some(3600) => "After 1 hour".into(),
        Some(seconds) if seconds % 60 == 0 => format!("After {} minutes", seconds / 60),
        Some(seconds) => format!("After {seconds} seconds"),
    }
}

pub struct SettingsState {
    bridge: Arc<Mutex<SettingsBridge>>,
    snapshot: SettingsSnapshot,
    synced_rev: u64,
    section: Section,
    idle_options: Vec<Option<IdleDelay>>,
    idle_open: bool,
    window_focused: bool,
    applied_font: String,
}

impl SettingsState {
    pub fn new(bridge: Arc<Mutex<SettingsBridge>>) -> Self {
        let (snapshot, synced_rev) = {
            let guard = bridge.lock().unwrap_or_else(|e| e.into_inner());
            (guard.snapshot.clone(), guard.rev)
        };
        let options = idle_options(snapshot.config.idle);
        let applied_font = snapshot
            .desktop
            .font
            .clone()
            .unwrap_or_else(theme::default_mono_font);
        Self {
            bridge,
            snapshot,
            synced_rev,
            section: Section::Appearance,
            idle_options: options,
            idle_open: false,
            window_focused: true,
            applied_font,
        }
    }

    fn main_app(&self) -> Option<AppHandle<Brouyon>> {
        self.bridge
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .main_app
            .clone()
    }

    fn set_theme(&mut self, mode: ThemeMode) {
        self.snapshot.config.theme = mode;
        if let Some(main) = self.main_app() {
            main.update(move |app, tx| app.set_theme(mode, tx));
        }
    }

    fn set_text_percent(&mut self, percent: TextPercent) {
        self.snapshot.config.text_percent = percent;
        if let Some(main) = self.main_app() {
            main.update(move |app, tx| app.set_text_percent(percent, tx));
        }
    }

    fn step_text_percent(&mut self, larger: bool) {
        self.snapshot.config.text_percent = if larger {
            self.snapshot.config.text_percent.larger()
        } else {
            self.snapshot.config.text_percent.smaller()
        };
        if let Some(main) = self.main_app() {
            main.update(move |app, tx| app.step_text_percent(larger, tx));
        }
    }

    fn set_idle(&mut self, idle: Option<IdleDelay>) {
        self.snapshot.config.idle = idle;
        self.idle_open = false;
        if let Some(main) = self.main_app() {
            main.update(move |app, tx| app.set_idle(idle, tx));
        }
    }

    fn set_notes_dir(&mut self, dir: Option<NotesDir>) {
        if let Some(main) = self.main_app() {
            main.update(move |app, tx| app.set_notes_dir(dir.clone(), tx));
        }
    }

    fn choose_folder(&mut self, tx: &mut Tx) {
        let mut options = FileDialogOptions::new();
        options.title = "Choose notes folder".into();
        options.directory = Some(self.snapshot.config.notes_dir.to_path_buf());
        tx.open_folder(options, |s: &mut Self, result, _| match result {
            Ok(Some(path)) => {
                if let Some(dir) = NotesDir::try_new(path) {
                    s.set_notes_dir(Some(dir));
                }
            }
            Ok(None) => {}
            Err(error) => {
                let message = format!("Couldn't choose a folder: {error}");
                s.snapshot.settings_problem = Some(message.clone());
                if let Some(main) = s.main_app() {
                    main.update(move |app, _| {
                        app.settings_problem = Some(message.clone());
                        app.sync_bridge();
                    });
                }
            }
        });
    }

    fn request_quit(&mut self) {
        if let Some(main) = self.main_app() {
            main.update(|app, tx| app.quit(tx));
        }
    }

    fn on_close(&mut self) {
        let mut guard = self.bridge.lock().unwrap_or_else(|e| e.into_inner());
        guard.settings_window = None;
        guard.settings_app = None;
    }

    fn sync_from_bridge(&mut self, tx: &mut Tx) -> bool {
        let (latest, rev) = {
            let guard = self.bridge.lock().unwrap_or_else(|e| e.into_inner());
            if guard.rev == self.synced_rev {
                return false;
            }
            (guard.snapshot.clone(), guard.rev)
        };
        self.synced_rev = rev;
        if latest == self.snapshot {
            return false;
        }
        self.snapshot = latest;
        self.idle_options = idle_options(self.snapshot.config.idle);
        let desired_font = self
            .snapshot
            .desktop
            .font
            .clone()
            .unwrap_or_else(theme::default_mono_font);
        if !MAC && desired_font != self.applied_font {
            self.applied_font = desired_font.clone();
            tx.set_font_families(desired_font.clone(), desired_font);
        }
        true
    }
}

static PENDING_BRIDGE: Mutex<Option<Arc<Mutex<SettingsBridge>>>> = Mutex::new(None);
static INTERNED_FONTS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

fn intern_font_family(font: String) -> &'static str {
    let mut cache = INTERNED_FONTS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&existing) = cache.iter().find(|&&entry| entry == font) {
        return existing;
    }
    let leaked: &'static str = Box::leak(font.into_boxed_str());
    cache.push(leaked);
    leaked
}

fn init_settings() -> SettingsState {
    let bridge = PENDING_BRIDGE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .expect("settings bridge initialized before opening window");
    SettingsState::new(bridge)
}

pub fn open_settings_window(bridge: Arc<Mutex<SettingsBridge>>) -> WindowHandle {
    let (rem, main_window, initial_font) = {
        let guard = bridge.lock().unwrap_or_else(|e| e.into_inner());
        let rem = guard
            .snapshot
            .config
            .rem_px(guard.snapshot.desktop.text_scale);
        let font = guard
            .snapshot
            .desktop
            .font
            .clone()
            .unwrap_or_else(theme::default_mono_font);
        (rem, guard.main_window.clone(), font)
    };
    let width = (30.0 * rem).max(760.0);
    let height = 560.0;

    *PENDING_BRIDGE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::clone(&bridge));
    let font_ref: &'static str = intern_font_family(initial_font);
    let spec = AppSpec {
        min_size: Some((600.0, 400.0)),
        families: (font_ref, font_ref),
        poll: Some(|s: &mut SettingsState, _t, tx| s.sync_from_bridge(tx)),
        ..AppSpec::new("Settings", (width, height), init_settings, view)
    };

    let mut app = App::new(spec)
        .window_options(WindowOptions {
            transparent: true,
            min_size: Some((600.0, 400.0)),
            ..Default::default()
        })
        .centered()
        .on_focus(|s: &mut SettingsState, focused, _| {
            s.window_focused = focused;
        })
        .on_key_capture(on_key_capture)
        .on_close(|s: &mut SettingsState, _| s.on_close());

    if title_bar::DRAWN {
        app = app.titlebar(title_bar::titlebar(BAR_HEIGHT * rem));
    }

    let settings_app_handle = app.handle();
    let mut win_spec = WindowSpec::from_app("settings", app).app_id("brouyon-settings");
    if !title_bar::DRAWN {
        win_spec = win_spec.float_on_open();
        if let Some(parent) = main_window {
            win_spec = win_spec.transient_for(parent);
        }
    }

    let handle = rune::open_window(win_spec);
    if !handle.is_closed() {
        let mut guard = bridge.lock().unwrap_or_else(|e| e.into_inner());
        guard.settings_window = Some(handle.clone());
        guard.settings_app = Some(settings_app_handle);
    }
    handle
}

fn on_key_capture(s: &mut SettingsState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match &ev.key {
        Key::Escape => {
            if s.idle_open {
                s.idle_open = false;
            } else {
                kept::close_textless(tx);
            }
            true
        }
        Key::Command('w') if is_primary(ev.mods) && !ev.mods.shift => {
            kept::close_textless(tx);
            true
        }
        Key::Command('q') if is_primary(ev.mods) && !ev.mods.shift => {
            s.request_quit();
            true
        }
        _ => false,
    }
}

pub fn view(s: &SettingsState, cx: &mut Cx<SettingsState>) -> El {
    let rem = s.snapshot.config.rem_px(s.snapshot.desktop.text_scale);
    if title_bar::DRAWN {
        cx.set_titlebar(title_bar::titlebar(BAR_HEIGHT * rem));
    }
    let accent = macos::accent_from(cx.accent());
    let active_theme = theme::resolve(
        s.snapshot.config.theme,
        cx.system_dark(),
        accent,
        &s.snapshot.desktop.omarchy_theme,
        s.snapshot.desktop.font.as_deref(),
    );
    let corners = desktop::corners(&s.snapshot.desktop);
    let ui = Ui::new(rem, &active_theme, corners);

    cx.foreground(active_theme.foreground);
    cx.focus_ring(1.5, 1.0, active_theme.focus_border());
    cx.press_cursor(Cursor::Pointer);

    let sidebar = render_sidebar(s, &ui, cx.is_full_screen());
    let header = render_header(s, &ui);
    let page_content = match s.section {
        Section::Appearance => render_appearance_page(s, &ui),
        Section::Notes => render_notes_page(s, &ui),
        Section::About => render_about_page(&ui),
    };

    let mut content_col = col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .fill(desktop::content_background(&active_theme))
        .child(header);

    if let Some(problem) = &s.snapshot.settings_problem {
        content_col = content_col.child(
            el().px(ui.rems(1.25))
                .py(ui.rems(0.5))
                .border_sides([0.0, 0.0, 1.0, 0.0], active_theme.divider())
                .child(
                    text(problem.as_str())
                        .font(ui.font(0.75))
                        .color(active_theme.danger)
                        .wrap(),
                ),
        );
    }

    content_col = content_col.child(
        col()
            .key("settings-page")
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(page_content)
            .scroll_bar_styled(ui.scroll_bar()),
    );

    let mut root = row()
        .key("settings-root")
        .w_full()
        .h_full()
        .fill(desktop::root_background(
            &active_theme,
            &s.snapshot.desktop,
            s.window_focused,
        ))
        .child(sidebar)
        .child(content_col);

    if s.idle_open {
        let options = s.idle_options.clone();
        let current = s.snapshot.config.idle;
        let mut menu = ui.menu_surface("idle-menu").w(ui.rems(15.0));
        for (idx, option) in options.into_iter().enumerate() {
            let label = idle_label(option);
            let checked = option == current;
            menu = menu.child(
                ui.menu_row(format!("idle-opt-{idx}"), &label, checked)
                    .on_press(move |s: &mut SettingsState| s.set_idle(option)),
            );
        }
        let backdrop = el()
            .key("idle-backdrop")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .on_press(|s: &mut SettingsState| s.idle_open = false);
        root = root.child(backdrop).child(
            menu.anchored("idle-choice", Side::Bottom, Align::Start, 4.0)
                .anchored_margin(8.0),
        );
    }

    root
}

fn render_sidebar(s: &SettingsState, ui: &Ui<'_>, fullscreen: bool) -> El {
    let t = ui.theme;
    let mut title = row()
        .h(ui.rems(BAR_HEIGHT))
        .center_y()
        .px(ui.rems(0.75))
        .child(ui.heading("Settings"));
    if let Some(buttons) = title_bar::buttons_width(fullscreen) {
        title = title.pl(buttons);
    }
    if title_bar::DRAWN {
        title = title.window_drag();
    }

    let mut nav = col().px(ui.rems(0.125)).gap(ui.rems(0.125));
    for section in Section::ALL {
        let selected = s.section == section;
        let btn = ui
            .button_base(
                format!("section-{}", section.title()),
                "",
                ButtonVariant::Secondary,
                selected,
                false,
            )
            .label(section.title())
            .w_full()
            .child(icon(section.icon(), ui.rems(0.9375)).color(t.foreground))
            .child(
                text(section.title())
                    .font(ui.font(0.75))
                    .color(t.foreground),
            )
            .on_press_tx(move |s: &mut SettingsState, tx: &mut Tx| {
                s.section = section;
                s.idle_open = false;
                tx.scroll_to_y("settings-page", 0.0);
            });
        nav = nav.child(btn);
    }

    let sidebar_fill = if MAC {
        t.background.alpha(macos::sidebar_opacity(t))
    } else {
        t.normal_fill()
    };

    let content = col()
        .w_full()
        .h_full()
        .fill(sidebar_fill)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.divider())
        .child(title)
        .child(nav);

    if MAC {
        el().w(ui.rems(13.0))
            .h_full()
            .child(
                el().absolute(0.0, 0.0)
                    .w_full()
                    .h_full()
                    .system_material(SystemMaterial::Sidebar),
            )
            .child(content)
    } else {
        content.w(ui.rems(13.0))
    }
}

fn render_header(s: &SettingsState, ui: &Ui<'_>) -> El {
    let t = ui.theme;
    let mut bar = row()
        .h(ui.rems(BAR_HEIGHT))
        .w_full()
        .center_y()
        .justify_between()
        .pl(ui.rems(1.25))
        .pr(ui.rems(0.125))
        .border_sides([0.0, 0.0, 1.0, 0.0], t.divider())
        .child(
            text(s.section.title())
                .font(ui.font_bold(0.75))
                .color(t.foreground),
        );

    if !title_bar::DRAWN {
        bar = bar.child(
            ui.icon_button("close-settings", &icons::CLOSE, "Close settings", "", false)
                .on_press_tx(|_: &mut SettingsState, tx: &mut Tx| {
                    kept::close_textless(tx);
                }),
        );
    } else {
        bar = bar.window_drag();
    }
    bar
}

fn render_appearance_page(s: &SettingsState, ui: &Ui<'_>) -> El {
    let config = &s.snapshot.config;
    let mut theme_row = row().wrap().gap(ui.rems(0.375));
    for (mode, id, label) in [
        (ThemeMode::Omarchy, "Omarchy", DESKTOP_THEME),
        (ThemeMode::Light, "Light", "Light"),
        (ThemeMode::Dark, "Dark", "Dark"),
    ] {
        theme_row = theme_row.child(
            ui.button_base(
                format!("theme-{id}"),
                label,
                ButtonVariant::Outline,
                config.theme == mode,
                false,
            )
            .on_press(move |s: &mut SettingsState| s.set_theme(mode)),
        );
    }

    let percent = config.text_percent;
    let smaller = {
        let disabled = percent == TextPercent::MIN;
        let mut b = ui
            .button_base("text-smaller", "−", ButtonVariant::Outline, false, disabled)
            .label("Decrease text size");
        if !disabled {
            b = b.on_press(|s: &mut SettingsState| s.step_text_percent(false));
        }
        b
    };
    let reset = ui
        .button_base(
            "text-reset",
            &format!("{} %", percent.get()),
            ButtonVariant::Outline,
            false,
            false,
        )
        .label("Reset text size to the desktop's")
        .on_press(|s: &mut SettingsState| s.set_text_percent(TextPercent::default()));
    let larger = {
        let disabled = percent == TextPercent::MAX;
        let mut b = ui
            .button_base("text-larger", "+", ButtonVariant::Outline, false, disabled)
            .label("Increase text size");
        if !disabled {
            b = b.on_press(|s: &mut SettingsState| s.step_text_percent(true));
        }
        b
    };

    page_container(ui)
        .child(
            section_box("Theme", ui)
                .child(theme_row)
                .child(ui.description(THEME_HELP)),
        )
        .child(
            section_box("Text size", ui)
                .child(
                    row()
                        .wrap()
                        .gap(ui.rems(0.375))
                        .child(smaller)
                        .child(reset)
                        .child(larger),
                )
                .child(ui.description(TEXT_SIZE_HELP)),
        )
}

fn render_notes_page(s: &SettingsState, ui: &Ui<'_>) -> El {
    let config = &s.snapshot.config;
    let t = ui.theme;
    let folder = config.notes_dir.clone();
    let is_default = config.notes_dir == config.default_notes_dir;

    let choose = ui
        .button_base("choose-folder", "", ButtonVariant::Outline, false, false)
        .label("Choose folder…")
        .child(icon(&icons::FOLDER, ui.rems(0.875)).color(t.foreground))
        .child(
            text("Choose folder…")
                .font(ui.font(0.75))
                .color(t.foreground),
        )
        .on_press_tx(|s: &mut SettingsState, tx: &mut Tx| s.choose_folder(tx));

    let mut default_btn = ui.button_base(
        "default-folder",
        "Use the default folder",
        ButtonVariant::Outline,
        false,
        is_default,
    );
    if !is_default {
        default_btn = default_btn.on_press(|s: &mut SettingsState| s.set_notes_dir(None));
    }

    let open_btn = ui
        .button_base("open-folder", "", ButtonVariant::Outline, false, false)
        .label("Open folder")
        .child(icon(&icons::EXTERNAL_LINK, ui.rems(0.875)).color(t.foreground))
        .child(text("Open folder").font(ui.font(0.75)).color(t.foreground))
        .on_press_tx(move |_: &mut SettingsState, tx: &mut Tx| {
            let _ = tx.open_path(&*folder);
        });

    let idle_trigger = row()
        .key("idle-choice")
        .role("combobox")
        .label("Blank note")
        .focusable(true)
        .w(ui.rems(15.0))
        .center_y()
        .justify_between()
        .py(ui.rems(0.375))
        .px(ui.rems(0.625))
        .radius(ui.corners.md)
        .border(1.0, t.control_border())
        .fill(if s.idle_open {
            t.selected_fill()
        } else {
            Color::TRANSPARENT
        })
        .hover_fill(t.hover_fill())
        .press_fill(t.pressed_fill())
        .child(
            text(idle_label(config.idle))
                .font(ui.font(0.75))
                .color(t.foreground),
        )
        .child(icon(&icons::CHEVRON_DOWN, ui.rems(0.875)).color(t.secondary))
        .on_press(|s: &mut SettingsState| s.idle_open = !s.idle_open);

    page_container(ui)
        .child(
            section_box("Folder", ui)
                .child(
                    text(config.notes_dir.display().to_string())
                        .font(ui.font_bold(0.75))
                        .color(t.foreground)
                        .wrap(),
                )
                .child(
                    row()
                        .wrap()
                        .gap(ui.rems(0.375))
                        .child(choose)
                        .child(default_btn)
                        .child(open_btn),
                )
                .child(ui.description(
                    "Each note is a Markdown file in this folder, named after the moment it \
                     was begun, and the trash is its .trash folder. Notes already written \
                     stay where they are when you choose another folder.",
                )),
        )
        .child(
            section_box("Blank note", ui)
                .child(idle_trigger)
                .child(ui.description(
                    "When nothing is typed or clicked for this long, Brouyon saves the note \
                     and puts a blank one in its place, as when it opens.",
                )),
        )
}

fn render_about_page(ui: &Ui<'_>) -> El {
    let t = ui.theme;
    let source = ui
        .button_base("source-code", "", ButtonVariant::Outline, false, false)
        .label("Source code")
        .child(icon(&icons::EXTERNAL_LINK, ui.rems(0.875)).color(t.foreground))
        .child(text("Source code").font(ui.font(0.75)).color(t.foreground))
        .on_press_tx(|_: &mut SettingsState, tx: &mut Tx| {
            let _ = tx.open_url(env!("CARGO_PKG_REPOSITORY"));
        });

    page_container(ui)
        .child(
            section_box("Brouyon", ui)
                .child(
                    text(concat!("Version ", env!("CARGO_PKG_VERSION")))
                        .font(ui.font_bold(0.75))
                        .color(t.foreground),
                )
                .child(ui.description("Quick notes in Markdown, always on a blank page."))
                .child(
                    text(concat!("Made by ", env!("CARGO_PKG_AUTHORS"), "."))
                        .font(ui.font(0.75))
                        .color(t.foreground),
                )
                .child(row().wrap().gap(ui.rems(0.375)).child(source)),
        )
        .child(section_box("Thanks to", ui).child(ui.description(
            "Rune for the interface, Omarchy for the look, Flexoki by Steph Ango and Tokyo \
             Night by Enkia for the Light and Dark colours, pulldown-cmark for the Markdown, \
             and Lucide for the icons.",
        )))
}

fn page_container(ui: &Ui<'_>) -> El {
    col()
        .w_full()
        .gap(ui.rems(1.5))
        .pt(ui.rems(1.25))
        .pb(ui.rems(1.25))
        .pl(ui.rems(1.25))
        .pr(ui.rems(1.75))
}

fn section_box(title: &'static str, ui: &Ui<'_>) -> El {
    col().gap(ui.rems(0.5)).child(ui.heading(title))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn idle_labels_cover_standard_and_custom_durations() {
        assert_eq!(idle_label(None), "Never");
        assert_eq!(idle_label(IdleDelay::from_minutes(1.0)), "After 1 minute");
        assert_eq!(idle_label(IdleDelay::from_minutes(5.0)), "After 5 minutes");
        assert_eq!(idle_label(IdleDelay::from_minutes(60.0)), "After 1 hour");
        assert_eq!(idle_label(IdleDelay::from_minutes(0.5)), "After 30 seconds");
    }

    #[test]
    fn custom_idle_duration_is_inserted_in_sorted_order() {
        let custom = IdleDelay::from_minutes(7.0);
        let opts = idle_options(custom);
        assert!(opts.contains(&custom));
        let idx = opts.iter().position(|&o| o == custom).unwrap();
        assert_eq!(opts[idx - 1], IdleDelay::from_minutes(5.0));
        assert_eq!(opts[idx + 1], IdleDelay::from_minutes(10.0));
    }

    #[test]
    fn rapid_text_size_clicks_are_not_reverted_by_stale_bridge_poll() {
        let dir = tempfile::tempdir().unwrap();
        let config = Config::for_test(dir.path());
        let bridge = Arc::new(Mutex::new(SettingsBridge::new(
            config,
            Desktop::default(),
            None,
        )));
        let mut rt = Runtime::new(
            SettingsState::new(Arc::clone(&bridge)),
            view,
            (760.0, 560.0),
            Env::new(true, 1.0),
        );
        rt.frame(0.0);

        let (x, y) = rt.find("text-larger").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.05);
        rt.update(|s, tx| {
            assert!(!s.sync_from_bridge(tx));
        });
        assert_eq!(rt.state.snapshot.config.text_percent.get(), 110);

        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.10);
        rt.update(|s, tx| {
            assert!(!s.sync_from_bridge(tx));
        });
        assert_eq!(rt.state.snapshot.config.text_percent.get(), 120);
    }

    #[test]
    fn settings_controls_update_theme_text_size_and_idle_choice() {
        let dir = tempfile::tempdir().unwrap();
        let config = Config::for_test(dir.path());
        let bridge = Arc::new(Mutex::new(SettingsBridge::new(
            config,
            Desktop::default(),
            None,
        )));
        let mut rt = Runtime::new(
            SettingsState::new(bridge),
            view,
            (760.0, 560.0),
            Env::new(true, 1.0),
        );
        rt.frame(0.0);

        let (x, y) = rt.find("theme-Dark").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.05);
        assert_eq!(rt.state.snapshot.config.theme, ThemeMode::Dark);

        let (x, y) = rt.find("text-larger").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.10);
        assert_eq!(rt.state.snapshot.config.text_percent.get(), 110);

        let (x, y) = rt.find("text-reset").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.15);
        assert_eq!(rt.state.snapshot.config.text_percent.get(), 100);

        let (x, y) = rt.find("section-Notes").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.20);
        let (x, y) = rt.find("idle-choice").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.25);
        assert!(rt.state.idle_open);

        let (x, y) = rt.find("idle-opt-0").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.30);
        assert!(!rt.state.idle_open);
        assert_eq!(rt.state.snapshot.config.idle, None);
    }

    #[test]
    fn settings_page_shows_a_scrollbar_when_its_content_overflows() {
        let dir = tempfile::tempdir().unwrap();
        let config = Config::for_test(dir.path());
        let bridge = Arc::new(Mutex::new(SettingsBridge::new(
            config,
            Desktop::default(),
            None,
        )));
        let mut rt = Runtime::new(
            SettingsState::new(bridge),
            view,
            (600.0, 220.0),
            Env::new(true, 1.0),
        );
        rt.frame(0.0);
        rt.frame(0.05);

        let elements = rt.elements();
        let bar = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("scroll-bar"))
            .expect("settings scrollbar present");
        let thumb = elements
            .iter()
            .find(|e| e.key.as_deref() == Some("thumb"))
            .expect("settings scrollbar thumb present");
        assert!(thumb.rect[3] > 0.0, "thumb must be sized when overflowing");
        assert!(
            bar.opacity < 0.05,
            "settings scrollbar should auto-hide at rest, got {}",
            bar.opacity
        );
        rt.pointer_move(
            thumb.rect[0] + thumb.rect[2] * 0.5,
            thumb.rect[1] + thumb.rect[3] * 0.5,
        );
        rt.frame(0.25);
        rt.frame(0.45);
        let revealed = rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("scroll-bar"))
            .expect("settings scrollbar present");
        assert!(
            revealed.opacity > 0.5,
            "hovering the right edge should reveal the settings scrollbar, got {}",
            revealed.opacity
        );
    }
}
