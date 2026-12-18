use crate::{
    checked::{IdleDelay, NotesDir, TextPercent},
    config::{Config, CopyFormat, ThemeMode},
    desktop::{self, Desktop},
    icons,
    kept::{self, Kept, MayLeave, SaveState, Warned},
    lists,
    look::MAC,
    macos, markdown,
    settings::{self, SettingsBridge, SettingsSnapshot},
    shortcuts::{self, is_primary},
    store::{self, Note, NoteId, Removed, Saved, Store},
    theme::{self, Theme},
    title_bar::{self, BAR_HEIGHT},
    ui::{BAR_BUTTON_HEIGHT, ButtonVariant, TAB_PADDING, Ui},
    watch::{FolderWatcher, WatchStop},
};
use chrono::Datelike;
use rune::{
    Align, AppHandle, CloseResponse, Color, Cursor, Cx, El, GrowthSpec, Key, KeyEvent, ScrollSpec,
    Side, SystemMaterial, TextEdit, Tx, WindowHandle, col, el, icon, row, text, text_input,
};
use rune_kit::ScrollBar;
use std::{
    borrow::Cow,
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime},
};

const SAVE_DELAY_SECS: f64 = 0.4;
const COPIED_NOTICE_SECS: f64 = 2.0;
const CHANGE_NOTICE_SECS: f64 = 8.0;
const FOLDER_SETTLE: Duration = Duration::from_millis(100);

const ROW_INSET: f32 = if MAC { 0.375 } else { 0.0 };
const ROW_PADDING: f32 = if MAC { 0.625 } else { 0.75 };
const ROW_PADDING_RIGHT: f32 = if MAC { 0.625 } else { 0.875 };
const ROW_GAP: f32 = if MAC { 0.25 } else { 0.0 };
const LIST_END: f32 = if MAC { 0.375 } else { 0.0 };
const NOTE_RIGHT: f32 = 1.0;

struct RowColors {
    fill: Option<Color>,
    title: Color,
    detail: Color,
}

fn row_colors(t: &Theme, selected: bool, active: bool) -> RowColors {
    match (selected, MAC, active) {
        (false, ..) => RowColors {
            fill: None,
            title: t.foreground,
            detail: t.secondary,
        },
        (true, false, _) => RowColors {
            fill: Some(t.hover_fill()),
            title: t.accent,
            detail: t.secondary,
        },
        (true, true, true) => RowColors {
            fill: Some(t.accent),
            title: t.on_accent,
            detail: t.on_accent.alpha(0.8),
        },
        (true, true, false) => RowColors {
            fill: Some(t.selected_fill()),
            title: t.foreground,
            detail: t.secondary,
        },
    }
}

fn row_spacing(row: usize, count: usize) -> (f32, f32) {
    let half = ROW_GAP / 2.0;
    let end = |at_end: bool| if at_end { half + LIST_END } else { half };
    (end(row == 0), end(row + 1 == count))
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Selection {
    Blank,
    Note(NoteId),
    Trashed(NoteId),
}

impl Selection {
    fn in_trash(&self) -> bool {
        matches!(self, Selection::Trashed(_))
    }
}

struct Loaded {
    text: String,
    modified: SystemTime,
}

enum Flushed {
    Nothing,
    Wrote(NoteId),
    Removed,
    KeptTheirs,
    KeptBoth(NoteId),
}

#[derive(Clone)]
enum Confirm {
    DeleteForever { id: NoteId, shown: String },
    EmptyTrash,
}

pub struct Brouyon {
    store: Store,
    config: Config,
    desktop: Desktop,
    desktop_shared: Arc<Mutex<Desktop>>,
    notes: Vec<Note>,
    trash: Vec<Note>,
    selection: Selection,
    before_trash: Option<NoteId>,
    editor: TextEdit,
    seen: String,
    parsed: markdown::Parsed,
    filter: TextEdit,
    filter_open: bool,
    listed_for: Vec<String>,
    save_state: SaveState,
    loaded: Option<Loaded>,
    problem: Option<String>,
    notice: Option<String>,
    pub settings_problem: Option<String>,
    words: usize,
    copied: Option<CopyFormat>,
    copy_menu_open: bool,
    confirm: Option<Confirm>,
    confirm_cancel_focused: bool,
    shortcuts_open: bool,
    list_rev: u64,
    window_focused: bool,
    applied_font: String,
    initial_focus_pending: bool,
    save_due: Option<f64>,
    idle_due: Option<f64>,
    copied_due: Option<f64>,
    notice_due: Option<f64>,
    notes_dirty: Arc<AtomicBool>,
    notes_watch: Option<WatchStop>,
    watchers_started: bool,
    bridge: Arc<Mutex<SettingsBridge>>,
}

impl Brouyon {
    pub fn new(
        store: Store,
        config: Config,
        desktop: Desktop,
        startup_problem: Option<String>,
    ) -> Self {
        let applied_font = desktop
            .font
            .clone()
            .unwrap_or_else(theme::default_mono_font);
        let desktop_shared = Arc::new(Mutex::new(desktop.clone()));
        let bridge = Arc::new(Mutex::new(SettingsBridge::new(
            config.clone(),
            desktop.clone(),
            startup_problem.clone(),
        )));
        let mut this = Self {
            store,
            config,
            desktop,
            desktop_shared,
            notes: Vec::new(),
            trash: Vec::new(),
            selection: Selection::Blank,
            before_trash: None,
            editor: TextEdit::new(""),
            seen: String::new(),
            parsed: markdown::Parsed::default(),
            filter: TextEdit::new(""),
            filter_open: false,
            listed_for: Vec::new(),
            save_state: SaveState::default(),
            loaded: None,
            problem: None,
            notice: None,
            settings_problem: startup_problem,
            words: 0,
            copied: None,
            copy_menu_open: false,
            confirm: None,
            confirm_cancel_focused: false,
            shortcuts_open: false,
            list_rev: 0,
            window_focused: true,
            applied_font,
            initial_focus_pending: true,
            save_due: None,
            idle_due: None,
            copied_due: None,
            notice_due: None,
            notes_dirty: Arc::new(AtomicBool::new(false)),
            notes_watch: None,
            watchers_started: false,
            bridge,
        };
        this.reload_lists();
        this
    }

    pub fn attach_handles(&mut self, app_handle: AppHandle<Self>, window_handle: WindowHandle) {
        let mut guard = self.bridge.lock().unwrap_or_else(|e| e.into_inner());
        guard.main_app = Some(app_handle);
        guard.main_window = Some(window_handle);
    }

    pub fn start_watchers(&mut self) {
        let main_app = self
            .bridge
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .main_app
            .clone();
        let bridge = Arc::clone(&self.bridge);
        desktop::spawn_watcher(Arc::clone(&self.desktop_shared), move || {
            if let Some(app) = &main_app {
                app.wake();
            }
            bridge
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .wake_settings();
        });
        self.watchers_started = true;
        self.watch_notes();
    }

    pub fn watch_notes(&mut self) {
        self.notes_watch = None;
        let dirty = Arc::clone(&self.notes_dirty);
        let main_app = self
            .bridge
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .main_app
            .clone();
        let folders = self.store.folders();
        match FolderWatcher::new(folders, false) {
            Ok(mut watcher) => {
                let stop = watcher.stop_handle();
                if std::thread::Builder::new()
                    .name("notes-watcher".into())
                    .spawn(move || {
                        while watcher.recv_settled(FOLDER_SETTLE) {
                            dirty.store(true, Ordering::Release);
                            if let Some(app) = &main_app {
                                app.wake();
                            }
                        }
                    })
                    .is_ok()
                {
                    self.notes_watch = Some(stop);
                }
            }
            Err(error) => {
                eprintln!("brouyon: can't watch the notes: {error}");
            }
        }
    }

    #[cfg(test)]
    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn sync_bridge(&self) {
        let mut guard = self.bridge.lock().unwrap_or_else(|e| e.into_inner());
        guard.snapshot = SettingsSnapshot {
            config: self.config.clone(),
            desktop: self.desktop.clone(),
            settings_problem: self.settings_problem.clone(),
        };
        guard.rev = guard.rev.wrapping_add(1);
        guard.wake_settings();
    }

    fn focus_content(&self, tx: &mut Tx) {
        tx.focus("note-editor", false);
    }

    fn sync_seen(&mut self) {
        self.seen = self.editor.text.clone();
        let (parsed, words) = markdown::analyze(&self.seen);
        self.parsed = parsed;
        self.words = words;
    }

    fn replace_editor(&mut self, text: &str, tx: &mut Tx) {
        self.editor = TextEdit::new(text);
        self.sync_seen();
        self.focus_content(tx);
    }

    fn check_editor_changed(&mut self, tx: &mut Tx) -> bool {
        if self.editor.text == self.seen {
            return false;
        }
        self.sync_seen();
        self.save_state.changed();
        self.restart_idle_timer(tx);
        let due = tx.clock() + SAVE_DELAY_SECS;
        self.save_due = Some(due);
        tx.wake_at(due);
        true
    }

    fn restart_idle_timer(&mut self, tx: &mut Tx) {
        let Some(delay) = self.config.idle else {
            self.idle_due = None;
            return;
        };
        let due = tx.clock() + delay.get().as_secs_f64();
        self.idle_due = Some(due);
        tx.wake_at(due);
    }

    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = false;

        if self.initial_focus_pending {
            self.initial_focus_pending = false;
            self.focus_content(tx);
            self.restart_idle_timer(tx);
            changed = true;
        }

        {
            let latest = self
                .desktop_shared
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            if latest != self.desktop {
                self.desktop = latest;
                let desired_font = self
                    .desktop
                    .font
                    .clone()
                    .unwrap_or_else(theme::default_mono_font);
                if !MAC && desired_font != self.applied_font {
                    self.applied_font = desired_font.clone();
                    tx.set_font_families(desired_font.clone(), desired_font);
                }
                self.sync_bridge();
                changed = true;
            }
        }

        if self.check_editor_changed(tx) {
            changed = true;
        }

        if self.notes_dirty.swap(false, Ordering::AcqRel) {
            self.sync_with_disk(tx);
            changed = true;
        }

        if let Some(due) = self.save_due
            && now >= due
        {
            self.save_due = None;
            if self.flush(tx).is_some() {
                self.refresh_open_note(tx);
            }
            changed = true;
        }

        if let Some(due) = self.copied_due
            && now >= due
        {
            self.copied_due = None;
            self.copied = None;
            changed = true;
        }

        if let Some(due) = self.notice_due
            && now >= due
        {
            self.notice_due = None;
            self.notice = None;
            changed = true;
        }

        if let Some(due) = self.idle_due
            && now >= due
        {
            self.idle_due = None;
            self.on_idle(tx);
            changed = true;
        }

        if let Some(next) = [
            self.save_due,
            self.copied_due,
            self.notice_due,
            self.idle_due,
        ]
        .into_iter()
        .flatten()
        .reduce(f64::min)
        {
            tx.wake_at(next);
        }

        changed
    }

    pub fn on_focus(&mut self, focused: bool, tx: &mut Tx) {
        self.window_focused = focused;
        if focused {
            self.sync_with_disk(tx);
        } else {
            self.flush(tx);
        }
    }

    fn flush(&mut self, tx: &mut Tx) -> Option<Kept> {
        self.flush_inner(tx, false)
    }

    fn flush_inner(&mut self, tx: &mut Tx, on_leave: bool) -> Option<Kept> {
        self.save_due = None;
        if self.editor.text != self.seen {
            self.sync_seen();
            self.save_state.changed();
        }
        if let Some(kept) = self.save_state.kept() {
            return Some(kept);
        }
        let text = self.editor.text.clone();
        let empty = text.trim().is_empty();
        let loaded = self.loaded.as_ref().map_or("", |loaded| &loaded.text);
        let flushed = match &self.selection {
            Selection::Note(_) if loaded == text => Ok(Flushed::Nothing),
            Selection::Note(id) if empty => {
                self.store
                    .remove_unchanged(id, loaded)
                    .map(|removed| match removed {
                        Removed::Gone => Flushed::Removed,
                        Removed::Changed => Flushed::KeptTheirs,
                    })
            }
            Selection::Note(id) => match self.store.save(id, loaded, &text) {
                Ok(Saved::Written) => Ok(Flushed::Wrote(id.clone())),
                Ok(Saved::Changed) => self.store.create(&text).map(Flushed::KeptBoth),
                Err(error) => Err(error),
            },
            Selection::Blank if !empty => self.store.create(&text).map(Flushed::Wrote),
            _ => Ok(Flushed::Nothing),
        };
        match flushed {
            Ok(flushed) => {
                let kept = self.save_state.saved();
                self.problem = None;
                self.record_save(flushed, &text, tx);
                Some(kept)
            }
            Err(error) => {
                if on_leave {
                    self.save_state.leave_refused();
                } else {
                    self.save_state.background_refused();
                }
                self.problem = Some(format!("Couldn't save: {error}"));
                None
            }
        }
    }

    fn record_save(&mut self, flushed: Flushed, text: &str, tx: &mut Tx) {
        let (id, kept_both) = match flushed {
            Flushed::Nothing => return,
            Flushed::Removed | Flushed::KeptTheirs => {
                if matches!(flushed, Flushed::KeptTheirs) {
                    self.reload_lists();
                    self.say("Changed elsewhere, so it wasn't removed.", tx);
                } else if let Selection::Note(id) = &self.selection {
                    self.notes.retain(|note| note.id != *id);
                    self.list_rev = self.list_rev.wrapping_add(1);
                }
                self.selection = Selection::Blank;
                self.loaded = None;
                return;
            }
            Flushed::Wrote(id) => (id, false),
            Flushed::KeptBoth(id) => (id, true),
        };
        let previous_row = match &self.selection {
            Selection::Note(open) => self.notes.iter().position(|note| note.id == *open),
            _ => None,
        };
        if self.selection == Selection::Blank {
            self.close_filter();
        }
        let modified = self
            .store
            .modified(&id)
            .unwrap_or_else(|_| SystemTime::now());
        if kept_both {
            self.reload_lists();
            self.say("Changed elsewhere. Your version is a new note.", tx);
        } else {
            self.notes.retain(|note| note.id != id);
            self.notes
                .insert(0, Note::new(id.clone(), text.to_owned(), modified));
            self.list_rev = self.list_rev.wrapping_add(1);
        }
        self.selection = Selection::Note(id);
        self.loaded = Some(Loaded {
            text: text.to_owned(),
            modified,
        });
        if kept_both || previous_row != Some(0) {
            self.reveal_selection(tx);
        }
    }

    fn say(&mut self, notice: &'static str, tx: &mut Tx) {
        self.notice = Some(notice.into());
        let due = tx.clock() + CHANGE_NOTICE_SECS;
        self.notice_due = Some(due);
        tx.wake_at(due);
    }

    fn reload_lists(&mut self) -> bool {
        match self
            .store
            .list()
            .and_then(|notes| Ok((notes, self.store.list_trash()?)))
        {
            Ok((notes, trash)) => {
                self.notes = notes;
                self.trash = trash;
                self.list_rev = self.list_rev.wrapping_add(1);
                if self.save_state.kept().is_some() {
                    self.problem = None;
                }
                true
            }
            Err(error) => {
                self.problem = Some(format!("Couldn't read notes: {error}"));
                false
            }
        }
    }

    fn select(&mut self, selection: Selection, tx: &mut Tx) {
        let Some(kept) = self.flush(tx) else {
            return;
        };
        if selection == self.selection && selection != Selection::Blank {
            self.focus_content(tx);
            return;
        }
        self.open(selection, kept, tx);
    }

    fn open(&mut self, selection: Selection, kept: Kept, tx: &mut Tx) {
        self.open_preserving_problem(selection, kept, false, tx);
    }

    fn open_preserving_problem(
        &mut self,
        selection: Selection,
        _: Kept,
        keep_problem: bool,
        tx: &mut Tx,
    ) {
        let text = match &selection {
            Selection::Blank => Ok(String::new()),
            Selection::Note(id) => self.store.read(id),
            Selection::Trashed(id) => self.store.read_trashed(id),
        };
        let text = match text {
            Ok(text) => text,
            Err(error) => {
                self.problem = Some(format!("Couldn't open note: {error}"));
                self.reload_lists();
                return;
            }
        };
        if !keep_problem {
            self.problem = None;
        }
        let readonly = selection.in_trash();
        if !readonly {
            self.before_trash = None;
        }
        if selection == Selection::Blank || readonly != self.selection.in_trash() {
            self.close_filter();
        }
        self.loaded = match &selection {
            Selection::Note(id) => Some(self.loaded_now(id, text.clone())),
            _ => None,
        };
        self.selection = selection;
        self.copied = None;
        self.copied_due = None;
        self.copy_menu_open = false;
        self.replace_editor(&text, tx);
        self.reveal_selection(tx);
        self.restart_idle_timer(tx);
    }

    fn on_idle(&mut self, tx: &mut Tx) {
        if self.dialog_is_open() {
            self.restart_idle_timer(tx);
            return;
        }
        let pending = self.save_state.kept().is_none();
        if self.selection == Selection::Blank && !pending {
            if self.filter_open {
                self.close_filter();
                self.focus_content(tx);
            }
            return;
        }
        self.select(Selection::Blank, tx);
        if self.save_state.kept().is_none() {
            self.restart_idle_timer(tx);
        }
    }

    fn loaded_now(&self, id: &NoteId, text: String) -> Loaded {
        let modified = self
            .store
            .modified(id)
            .unwrap_or_else(|_| SystemTime::now());
        Loaded { text, modified }
    }

    fn sync_with_disk(&mut self, tx: &mut Tx) {
        self.check_editor_changed(tx);
        self.reload_lists();
        self.refresh_open_note(tx);
    }

    fn refresh_open_note(&mut self, tx: &mut Tx) {
        let Some(kept) = self.save_state.kept() else {
            return;
        };
        match self.selection.clone() {
            Selection::Note(id) => match self.store.read(&id) {
                Ok(text) => {
                    if self
                        .loaded
                        .as_ref()
                        .is_none_or(|loaded| loaded.text != text)
                    {
                        self.show_in_place(&text, kept);
                    }
                    self.loaded = Some(self.loaded_now(&id, text));
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    self.selection = Selection::Blank;
                    self.loaded = None;
                    self.show_in_place("", kept);
                }
                Err(_) => {}
            },
            Selection::Trashed(id)
                if !self.dialog_is_open() && !self.trash.iter().any(|note| note.id == id) =>
            {
                self.show_next_trashed(kept, tx);
            }
            _ => {}
        }
    }

    fn show_in_place(&mut self, text: &str, _: Kept) {
        self.editor.replace_text(text);
        self.sync_seen();
        self.copied = None;
        self.copied_due = None;
        self.copy_menu_open = false;
    }

    fn may_leave(&mut self, tx: &mut Tx) -> Option<MayLeave> {
        self.check_editor_changed(tx);
        let warned = self.save_state.warned();
        let kept = self.flush_inner(tx, true);
        kept.map(Kept::may_leave)
            .or_else(|| warned.map(Warned::may_leave_anyway))
    }

    fn close_settings_if_open(&self) {
        let settings = self
            .bridge
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .settings_window
            .clone();
        if let Some(handle) = settings {
            kept::close_textless_handle(&handle);
        }
    }

    pub fn quit(&mut self, tx: &mut Tx) {
        if let Some(leave) = self.may_leave(tx) {
            self.close_settings_if_open();
            leave.quit(tx);
        }
    }

    pub fn close_window(&mut self, tx: &mut Tx) {
        if let Some(leave) = self.may_leave(tx) {
            self.close_settings_if_open();
            leave.close(tx);
        }
    }

    pub fn on_close_request(&mut self, tx: &mut Tx) -> CloseResponse {
        match self.may_leave(tx) {
            Some(leave) => {
                self.close_settings_if_open();
                leave.allow_close()
            }
            None => CloseResponse::Defer,
        }
    }

    pub fn on_close(&mut self) {
        self.close_settings_if_open();
    }

    fn open_filter(&mut self, tx: &mut Tx) {
        let nothing_kept = self.terms().is_empty();
        self.filter_open = true;
        if nothing_kept {
            self.filter.clear();
        } else {
            let len = self.filter.text.len();
            self.filter.set_selection(0, len);
        }
        tx.focus("note-filter", false);
    }

    fn close_filter(&mut self) {
        self.filter_open = false;
    }

    fn terms(&self) -> Vec<String> {
        if !self.filter_open {
            return Vec::new();
        }
        store::terms(&self.filter.text)
    }

    fn rows(&self) -> Vec<Selection> {
        let terms = self.terms();
        let found = |note: &&Note| note.matches(&terms);
        if self.selection.in_trash() {
            self.trash
                .iter()
                .filter(found)
                .map(|note| Selection::Trashed(note.id.clone()))
                .collect()
        } else {
            let blank = self.selection == Selection::Blank && terms.is_empty();
            let notes = self.notes.iter().filter(found);
            blank
                .then_some(Selection::Blank)
                .into_iter()
                .chain(notes.map(|note| Selection::Note(note.id.clone())))
                .collect()
        }
    }

    fn selected_row(&self) -> Option<usize> {
        self.rows().iter().position(|row| *row == self.selection)
    }

    fn reveal_selection(&self, tx: &mut Tx) {
        if let Some(row) = self.selected_row() {
            let rem = self.config.rem_px(self.desktop.text_scale);
            let step = (3.25 + ROW_GAP) * rem;
            tx.scroll_to_y("note-list-scroll", row as f32 * step);
        }
    }

    fn step(&mut self, down: bool, tx: &mut Tx) {
        if self.flush(tx).is_none() {
            return;
        }
        let rows = self.rows();
        let target = match (self.selected_row(), down) {
            (Some(row), true) => row + 1,
            (None, true) => 0,
            (Some(0), false) => {
                if !self.selection.in_trash() {
                    self.select(Selection::Blank, tx);
                }
                return;
            }
            (Some(row), false) => row - 1,
            (None, false) => return,
        };
        if let Some(selection) = rows.get(target) {
            self.select(selection.clone(), tx);
        }
    }

    fn move_to_trash(&mut self, tx: &mut Tx) {
        let before = self.selection.clone();
        let Some(kept) = self.flush(tx) else {
            return;
        };
        let Selection::Note(id) = self.selection.clone() else {
            return;
        };
        if matches!(before, Selection::Note(_)) && before != self.selection {
            return;
        }
        match self.store.trash(&id) {
            Ok(_) => {
                let reloaded = self.reload_lists();
                self.open_preserving_problem(Selection::Blank, kept, !reloaded, tx);
            }
            Err(error) => {
                self.problem = Some(format!("Couldn't move to Trash: {error}"));
            }
        }
    }

    fn show_notes(&mut self, tx: &mut Tx) {
        if !self.selection.in_trash() {
            self.focus_content(tx);
            return;
        }
        let before = self
            .before_trash
            .take()
            .filter(|id| self.notes.iter().any(|note| note.id == *id));
        self.select(before.map_or(Selection::Blank, Selection::Note), tx);
        if self.selection.in_trash() {
            self.select(Selection::Blank, tx);
        }
    }

    fn show_trash(&mut self, tx: &mut Tx) {
        if self.selection.in_trash() {
            return;
        }
        let Some(kept) = self.flush(tx) else {
            return;
        };
        let reloaded = self.reload_lists();
        let Some(first) = self.trash.first().map(|note| note.id.clone()) else {
            return;
        };
        self.before_trash = match &self.selection {
            Selection::Note(id) => Some(id.clone()),
            _ => None,
        };
        self.open_preserving_problem(Selection::Trashed(first), kept, !reloaded, tx);
    }

    fn toggle_trash(&mut self, tx: &mut Tx) {
        if self.selection.in_trash() {
            self.show_notes(tx);
        } else {
            self.show_trash(tx);
        }
    }

    fn show_next_trashed(&mut self, kept: Kept, tx: &mut Tx) {
        if self.rows().is_empty() {
            self.close_filter();
        }
        match self.rows().into_iter().next() {
            Some(next) => self.open(next, kept, tx),
            None => self.show_notes(tx),
        }
    }

    fn restore(&mut self, id: NoteId, tx: &mut Tx) {
        let Some(kept) = self.flush(tx) else {
            return;
        };
        match self.store.restore(&id) {
            Ok(restored) => {
                let reloaded = self.reload_lists();
                self.open_preserving_problem(Selection::Note(restored), kept, !reloaded, tx);
            }
            Err(error) => {
                self.problem = Some(format!("Couldn't restore: {error}"));
            }
        }
    }

    fn copy_note(&mut self, format: CopyFormat, tx: &mut Tx) {
        let text = self.editor.text.clone();
        if text.trim().is_empty() {
            return;
        }
        let payload = match format {
            CopyFormat::Markdown => text,
            CopyFormat::Text => markdown::plain_text(&text),
        };
        tx.copy(payload);
        self.set_copy_as(format);
        self.copied = Some(format);
        self.copy_menu_open = false;
        let due = tx.clock() + COPIED_NOTICE_SECS;
        self.copied_due = Some(due);
        tx.wake_at(due);
    }

    fn ask(&mut self, confirm: Confirm) {
        self.confirm = Some(confirm);
        self.confirm_cancel_focused = false;
        self.copy_menu_open = false;
    }

    fn ask_to_delete_forever(&mut self, id: NoteId) {
        self.ask(Confirm::DeleteForever {
            id,
            shown: self.seen.clone(),
        });
    }

    fn dialog_is_open(&self) -> bool {
        self.confirm.is_some() || self.shortcuts_open
    }

    fn toggle_shortcuts(&mut self, tx: &mut Tx) {
        self.shortcuts_open = !self.shortcuts_open;
        if self.shortcuts_open {
            self.copy_menu_open = false;
        } else {
            self.focus_content(tx);
        }
    }

    fn answer(&mut self, confirmed: bool, tx: &mut Tx) {
        let Some(confirm) = self.confirm.take() else {
            return;
        };
        self.confirm_cancel_focused = false;
        if confirmed && let Some(kept) = self.flush(tx) {
            let result = match &confirm {
                Confirm::DeleteForever { id, shown } => self.store.purge(id, shown),
                Confirm::EmptyTrash => self.store.empty_trash().map(|()| Removed::Gone),
            };
            let reloaded = self.reload_lists();
            match result {
                Ok(Removed::Gone) => self.show_next_trashed(kept, tx),
                Ok(Removed::Changed) => {
                    self.open_preserving_problem(self.selection.clone(), kept, !reloaded, tx);
                    self.say("Changed elsewhere, so it wasn't deleted.", tx);
                }
                Err(error) => {
                    self.problem = Some(format!("Couldn't delete: {error}"));
                    self.focus_content(tx);
                }
            }
        } else {
            self.focus_content(tx);
        }
    }

    pub fn open_settings(&mut self, _tx: &mut Tx) {
        let existing = self
            .bridge
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .settings_window
            .clone();
        if let Some(handle) = existing
            && !handle.is_closed()
        {
            handle.focus();
            return;
        }
        self.sync_bridge();
        settings::open_settings_window(Arc::clone(&self.bridge));
    }

    fn report_setting(&mut self, result: io::Result<()>) {
        self.settings_problem = result
            .err()
            .map(|error| format!("Couldn't save settings: {error}"));
        self.sync_bridge();
    }

    pub fn set_theme(&mut self, theme: ThemeMode, _tx: &mut Tx) {
        if theme != self.config.theme {
            let saved = self.config.set_theme(theme);
            self.report_setting(saved);
        }
    }

    fn set_copy_as(&mut self, format: CopyFormat) {
        if format != self.config.copy_as {
            let saved = self.config.set_copy_as(format);
            self.report_setting(saved);
        }
    }

    pub fn set_text_percent(&mut self, percent: TextPercent, _tx: &mut Tx) {
        if percent != self.config.text_percent {
            let saved = self.config.set_text_percent(percent);
            self.report_setting(saved);
        }
    }

    pub fn step_text_percent(&mut self, larger: bool, tx: &mut Tx) {
        let next = if larger {
            self.config.text_percent.larger()
        } else {
            self.config.text_percent.smaller()
        };
        self.set_text_percent(next, tx);
    }

    pub fn set_idle(&mut self, idle: Option<IdleDelay>, tx: &mut Tx) {
        if idle != self.config.idle {
            let saved = self.config.set_idle(idle);
            self.idle_due = None;
            self.restart_idle_timer(tx);
            self.report_setting(saved);
        }
    }

    pub fn set_notes_dir(&mut self, dir: Option<NotesDir>, tx: &mut Tx) {
        let target = dir
            .clone()
            .unwrap_or_else(|| self.config.default_notes_dir.clone());
        if target == self.config.notes_dir {
            return;
        }
        let Some(kept) = self.flush(tx) else {
            self.settings_problem =
                Some("The open note couldn't be saved, so the folder didn't change.".into());
            self.sync_bridge();
            return;
        };
        let store = match Store::open(&target) {
            Ok(store) => store,
            Err(error) => {
                self.settings_problem = Some(format!("Couldn't use {}: {error}", target.display()));
                self.sync_bridge();
                return;
            }
        };
        self.store = store;
        if self.watchers_started {
            self.watch_notes();
        }
        self.confirm = None;
        self.confirm_cancel_focused = false;
        let saved = self.config.set_notes_dir(dir);
        let reloaded = self.reload_lists();
        self.open_preserving_problem(Selection::Blank, kept, !reloaded, tx);
        self.report_setting(saved);
    }

    fn edit_list(&mut self, edit_fn: fn(&str, usize) -> Option<lists::Edit>, tx: &mut Tx) {
        if self.selection.in_trash() {
            return;
        }
        let (a, b) = self.editor.range();
        if a != b {
            return;
        }
        let Some(edit) = edit_fn(&self.editor.text, a) else {
            return;
        };
        let cursor = edit.moved(a);
        self.editor.undo_group(|e| {
            e.set_selection(edit.range.start, edit.range.end);
            e.insert(&edit.text);
            e.set_caret(cursor);
        });
        self.check_editor_changed(tx);
    }

    fn handle_enter_in_editor(&mut self, shift: bool, tx: &mut Tx) {
        if self.selection.in_trash() {
            return;
        }
        if shift {
            self.editor.insert("\n");
            self.check_editor_changed(tx);
            return;
        }
        self.editor.undo_group(|e| {
            e.insert("\n");
            let (a, b) = e.range();
            if a == b
                && let Some(edit) = lists::after_enter(&e.text, a)
            {
                let cursor = edit.moved(a);
                e.set_selection(edit.range.start, edit.range.end);
                e.insert(&edit.text);
                e.set_caret(cursor);
            }
        });
        self.check_editor_changed(tx);
    }

    pub fn menu_new_note(&mut self, tx: &mut Tx) {
        if !self.dialog_is_open() {
            self.select(Selection::Blank, tx);
        }
    }

    pub fn menu_find_note(&mut self, tx: &mut Tx) {
        if !self.dialog_is_open() {
            self.open_filter(tx);
        }
    }

    pub fn menu_step_note(&mut self, down: bool, tx: &mut Tx) {
        if !self.dialog_is_open() {
            self.step(down, tx);
        }
    }

    pub fn menu_copy_note(&mut self, tx: &mut Tx) {
        if !self.dialog_is_open() {
            self.copy_note(self.config.copy_as, tx);
        }
    }

    pub fn menu_move_to_trash(&mut self, tx: &mut Tx) {
        if !self.dialog_is_open() {
            self.move_to_trash(tx);
        }
    }

    pub fn menu_toggle_trash(&mut self, tx: &mut Tx) {
        if !self.dialog_is_open() {
            self.toggle_trash(tx);
        }
    }

    pub fn menu_increase_text_size(&mut self, tx: &mut Tx) {
        if !self.dialog_is_open() {
            self.set_text_percent(self.config.text_percent.larger(), tx);
        }
    }

    pub fn menu_decrease_text_size(&mut self, tx: &mut Tx) {
        if !self.dialog_is_open() {
            self.set_text_percent(self.config.text_percent.smaller(), tx);
        }
    }

    pub fn menu_reset_text_size(&mut self, tx: &mut Tx) {
        if !self.dialog_is_open() {
            self.set_text_percent(TextPercent::default(), tx);
        }
    }

    pub fn menu_toggle_shortcuts(&mut self, tx: &mut Tx) {
        if self.confirm.is_none() {
            self.toggle_shortcuts(tx);
        }
    }

    pub fn on_key_capture(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        self.restart_idle_timer(tx);

        if self.confirm.is_some() {
            return match &ev.key {
                Key::Escape => {
                    self.answer(false, tx);
                    true
                }
                Key::Enter if !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt && !ev.mods.shift => {
                    self.answer(!self.confirm_cancel_focused, tx);
                    true
                }
                Key::Tab => false,
                Key::Command('q') if is_primary(ev.mods) && !ev.mods.shift => {
                    self.quit(tx);
                    true
                }
                Key::Command('w') if MAC && is_primary(ev.mods) && !ev.mods.shift => {
                    self.close_window(tx);
                    true
                }
                _ => true,
            };
        }

        if self.shortcuts_open {
            return match &ev.key {
                Key::Escape | Key::Function(1) => {
                    self.toggle_shortcuts(tx);
                    true
                }
                Key::Command('/') if is_primary(ev.mods) => {
                    self.toggle_shortcuts(tx);
                    true
                }
                Key::Tab | Key::Up | Key::Down | Key::PageUp | Key::PageDown => false,
                Key::Command('q') if is_primary(ev.mods) && !ev.mods.shift => {
                    self.quit(tx);
                    true
                }
                Key::Command('w') if MAC && is_primary(ev.mods) && !ev.mods.shift => {
                    self.close_window(tx);
                    true
                }
                _ => true,
            };
        }

        match &ev.key {
            Key::Command('n') if is_primary(ev.mods) && !ev.mods.shift => {
                self.select(Selection::Blank, tx);
                true
            }
            Key::Command('f') if is_primary(ev.mods) && !ev.mods.shift => {
                self.open_filter(tx);
                true
            }
            Key::Up if ev.mods.alt && !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.shift => {
                self.step(false, tx);
                true
            }
            Key::Down if ev.mods.alt && !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.shift => {
                self.step(true, tx);
                true
            }
            Key::Command('c') if is_primary(ev.mods) && ev.mods.shift => {
                self.copy_note(self.config.copy_as, tx);
                true
            }
            Key::Backspace if is_primary(ev.mods) && ev.mods.shift => {
                self.move_to_trash(tx);
                true
            }
            Key::Command('t') if is_primary(ev.mods) && ev.mods.shift => {
                self.toggle_trash(tx);
                true
            }
            Key::Escape => {
                if self.copy_menu_open {
                    self.copy_menu_open = false;
                    self.focus_content(tx);
                    true
                } else if self.filter_open {
                    self.close_filter();
                    self.focus_content(tx);
                    true
                } else if self.selection.in_trash() {
                    self.show_notes(tx);
                    true
                } else {
                    false
                }
            }
            Key::Command(',') if is_primary(ev.mods) && !ev.mods.shift => {
                self.open_settings(tx);
                true
            }
            Key::Command('=' | '+') if is_primary(ev.mods) => {
                self.set_text_percent(self.config.text_percent.larger(), tx);
                true
            }
            Key::Command('-') if is_primary(ev.mods) => {
                self.set_text_percent(self.config.text_percent.smaller(), tx);
                true
            }
            Key::Command('0') if is_primary(ev.mods) => {
                self.set_text_percent(TextPercent::default(), tx);
                true
            }
            Key::Function(1) if !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt => {
                self.toggle_shortcuts(tx);
                true
            }
            Key::Command('/') if is_primary(ev.mods) => {
                self.toggle_shortcuts(tx);
                true
            }
            Key::Command('q') if is_primary(ev.mods) && !ev.mods.shift => {
                self.quit(tx);
                true
            }
            Key::Command('w') if MAC && is_primary(ev.mods) && !ev.mods.shift => {
                self.close_window(tx);
                true
            }
            _ => false,
        }
    }

    fn on_editor_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        match &ev.key {
            Key::Enter if is_primary(ev.mods) && !ev.mods.shift => {
                self.edit_list(lists::toggle_task, tx);
                true
            }
            Key::Enter if !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt => {
                self.handle_enter_in_editor(ev.mods.shift, tx);
                true
            }
            _ => false,
        }
    }

    fn on_filter_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if matches!(ev.key, Key::Enter) && !ev.mods.cmd && !ev.mods.ctrl && !ev.mods.alt {
            if self.terms().is_empty() {
                self.close_filter();
                self.focus_content(tx);
            } else if let Some(first) = self.rows().into_iter().next() {
                self.select(first, tx);
            }
            return true;
        }
        false
    }

    fn is_narrow(&self, viewport_w: f32) -> bool {
        viewport_w < 45.0 * self.config.rem_px(self.desktop.text_scale)
    }

    fn render_sidebar(&self, ui: &Ui<'_>, viewport_w: f32, fullscreen: bool) -> El {
        let t = ui.theme;
        let in_trash = self.selection.in_trash();
        let narrow = self.is_narrow(viewport_w);
        let buttons = title_bar::buttons_width(fullscreen);
        let mut width = ui.rems(if narrow { 11.25 } else { 20.0 });
        if narrow && let Some(buttons) = buttons {
            width += buttons - ui.rems(0.75);
        }

        let tabs = row()
            .key("note-tabs")
            .role("tablist")
            .h_full()
            .ml(-ui.rems(TAB_PADDING))
            .child(
                ui.panel_tab("notes-tab", "Notes", self.notes.len(), !in_trash, true)
                    .on_press_tx(|s: &mut Self, tx: &mut Tx| s.show_notes(tx)),
            )
            .child({
                let enabled = in_trash || !self.trash.is_empty();
                let mut tab =
                    ui.panel_tab("trash-tab", "Trash", self.trash.len(), in_trash, enabled);
                if enabled {
                    tab = tab.on_press_tx(|s: &mut Self, tx: &mut Tx| s.show_trash(tx));
                }
                tab
            });

        let new_note = ui
            .icon_button(
                "new-note",
                &icons::PLUS,
                "New note",
                &format!("New note ({})", shortcuts::NEW_NOTE),
                false,
            )
            .on_press_tx(|s: &mut Self, tx: &mut Tx| s.select(Selection::Blank, tx));

        let mut header_actions = row().center_y();
        if !narrow {
            header_actions = header_actions.child(
                ui.icon_button(
                    "find-note",
                    &icons::SEARCH,
                    "Find a note",
                    &format!("Find a note ({})", shortcuts::FIND_NOTE),
                    false,
                )
                .on_press_tx(|s: &mut Self, tx: &mut Tx| s.open_filter(tx)),
            );
        }
        header_actions = header_actions.child(new_note);

        let mut header = row()
            .h(ui.rems(BAR_HEIGHT))
            .w_full()
            .center_y()
            .justify_between()
            .pl(if buttons.is_some() {
                0.0
            } else {
                ui.rems(0.75)
            })
            .pr(ui.rems(0.125))
            .border_sides([0.0, 0.0, 1.0, 0.0], t.divider());

        if let Some(buttons) = buttons {
            header = header.child(title_bar::drag_area().w(buttons).h_full());
        }
        header = header.child(tabs);
        if buttons.is_some() {
            header = header.child(title_bar::drag_area().grow(1.0).h_full());
        }
        header = header.child(header_actions);

        let mut sidebar_col = col()
            .w_full()
            .h_full()
            .border_sides([0.0, 1.0, 0.0, 0.0], t.divider())
            .child(header);

        if self.filter_open {
            let filter_field = row()
                .w_full()
                .center_y()
                .gap(ui.rems(0.375))
                .px(ui.rems(0.5))
                .py(ui.rems(0.25))
                .radius(ui.corners.md)
                .border(1.0, t.control_border())
                .fill(t.normal_fill())
                .child(icon(&icons::SEARCH, ui.rems(0.875)).color(t.secondary))
                .child(
                    text_input(&self.filter, ui.font(0.75))
                        .key("note-filter")
                        .label("Find a note")
                        .grow(1.0)
                        .min_w(0.0)
                        .single_line()
                        .select_all_on_focus(true)
                        .color(t.foreground)
                        .placeholder("Find", t.placeholder())
                        .caret_color(t.foreground)
                        .selection_color(t.editor_selection())
                        .on_edit(|s: &mut Self| &mut s.filter)
                        .on_input_change(|s: &mut Self, tx: &mut Tx| {
                            s.restart_idle_timer(tx);
                            let terms = s.terms();
                            if terms != s.listed_for {
                                if !terms.is_empty() {
                                    tx.scroll_to_y("note-list-scroll", 0.0);
                                }
                                s.listed_for = terms;
                            }
                        })
                        .on_input_key(|s: &mut Self, ev, tx| s.on_filter_key(ev, tx)),
                );
            sidebar_col = sidebar_col.child(
                el().w_full()
                    .padding(ui.rems(0.375))
                    .border_sides([0.0, 0.0, 1.0, 0.0], t.divider())
                    .child(filter_field),
            );
        }

        let terms = self.terms();
        let source = if in_trash { &self.trash } else { &self.notes };
        let has_blank = !in_trash && self.selection == Selection::Blank && terms.is_empty();
        let filtered: Option<Arc<[usize]>> = if terms.is_empty() {
            None
        } else {
            Some(
                source
                    .iter()
                    .enumerate()
                    .filter(|(_, note)| note.matches(&terms))
                    .map(|(i, _)| i)
                    .collect(),
            )
        };
        let count = match &filtered {
            Some(indices) => indices.len(),
            None => usize::from(has_blank) + source.len(),
        };
        let nothing_found = count == 0 && !terms.is_empty();
        let list_body = if nothing_found {
            el().key("note-list")
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .px(ui.rems(0.75))
                .py(ui.rems(1.0))
                .child(text("Nothing found").font(ui.font(0.75)).color(t.secondary))
        } else {
            let row_height = ui.rems(3.25);
            let rem = ui.rem;
            let theme_copy = t.clone();
            let corners = ui.corners;
            let active_window = self.window_focused;
            let now = chrono::Local::now();
            let filtered_for_key = filtered.clone();
            let filtered_for_build = filtered;
            let terms_for_build = terms;
            let list_version = (
                self.list_rev,
                count,
                self.selection.clone(),
                terms_for_build.clone(),
                active_window,
                rem.to_bits(),
                theme_copy.accent,
                theme_copy.foreground,
            );
            let row_pitch = row_height + ui.rems(ROW_GAP);
            col()
                .key("note-list-scroll")
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .scroll(ScrollSpec::default())
                .child(
                    col()
                        .key("note-list")
                        .w_full()
                        .growth(GrowthSpec::default())
                        .virtual_rows_version(list_version)
                        .virtual_rows(
                            count,
                            row_pitch,
                            move |s: &Self, idx| {
                                let suffix = match s.row_note(
                                    in_trash,
                                    has_blank,
                                    filtered_for_key.as_deref(),
                                    idx,
                                ) {
                                    Some(Some(note)) => note.id.as_str(),
                                    Some(None) => "blank",
                                    None => "missing",
                                };
                                Cow::Owned(format!("note-row-{idx}-{suffix}"))
                            },
                            move |s: &Self, idx| {
                                let Some(note) = s.row_note(
                                    in_trash,
                                    has_blank,
                                    filtered_for_build.as_deref(),
                                    idx,
                                ) else {
                                    return el();
                                };
                                let row_ui = Ui::new(rem, &theme_copy, corners);
                                s.render_row(
                                    idx,
                                    count,
                                    in_trash,
                                    note,
                                    row_height,
                                    &terms_for_build,
                                    now,
                                    active_window,
                                    &row_ui,
                                )
                            },
                        ),
                )
                .scroll_bar_styled(ui.scroll_bar().row_pitch(row_pitch))
        };

        let settings_btn = ui
            .icon_button(
                "settings",
                &icons::SETTINGS,
                "Settings",
                &format!("Settings ({})", shortcuts::SETTINGS),
                true,
            )
            .on_press_tx(|s: &mut Self, tx: &mut Tx| s.open_settings(tx));

        let mut footer = row()
            .h(ui.rems(BAR_HEIGHT))
            .w_full()
            .center_y()
            .justify_between()
            .pl(if MAC { ui.bar_inset() } else { ui.rems(0.0625) })
            .pr(ui.rems(0.5))
            .border_sides([1.0, 0.0, 0.0, 0.0], t.divider())
            .child(settings_btn);

        if in_trash {
            footer = footer.child(
                ui.button_base(
                    "empty-trash",
                    "Empty Trash",
                    ButtonVariant::Outline,
                    false,
                    false,
                )
                .h(ui.rems(BAR_BUTTON_HEIGHT))
                .radius(ui.bar_button_radius())
                .on_press(|s: &mut Self| s.ask(Confirm::EmptyTrash)),
            );
        }

        sidebar_col = sidebar_col.child(list_body).child(footer);

        if MAC {
            el().w(width)
                .h_full()
                .child(
                    el().absolute(0.0, 0.0)
                        .w_full()
                        .h_full()
                        .system_material(SystemMaterial::Sidebar),
                )
                .child(sidebar_col.fill(t.background.alpha(macos::sidebar_opacity(t))))
        } else {
            sidebar_col.w(width)
        }
    }

    fn row_note(
        &self,
        in_trash: bool,
        has_blank: bool,
        filtered: Option<&[usize]>,
        idx: usize,
    ) -> Option<Option<&Note>> {
        let list = if in_trash { &self.trash } else { &self.notes };
        if let Some(indices) = filtered {
            return Some(Some(list.get(*indices.get(idx)?)?));
        }
        if has_blank {
            if idx == 0 {
                return Some(None);
            }
            return Some(Some(list.get(idx - 1)?));
        }
        Some(Some(list.get(idx)?))
    }

    #[allow(clippy::too_many_arguments)]
    fn render_row(
        &self,
        row_idx: usize,
        count: usize,
        in_trash: bool,
        note: Option<&Note>,
        height: f32,
        terms: &[String],
        now: chrono::DateTime<chrono::Local>,
        active_window: bool,
        ui: &Ui<'_>,
    ) -> El {
        let t = ui.theme;
        let selected = match (&self.selection, note) {
            (Selection::Blank, None) => !in_trash,
            (Selection::Note(id), Some(note)) => !in_trash && *id == note.id,
            (Selection::Trashed(id), Some(note)) => in_trash && *id == note.id,
            _ => false,
        };
        let (title, date, preview) = match note {
            Some(note) if note.title.is_empty() => (
                "Untitled".to_owned(),
                format_date(note.modified, now),
                String::new(),
            ),
            Some(note) => (
                note.title.clone(),
                format_date(note.modified, now),
                note.found_line(terms)
                    .unwrap_or_else(|| note.preview.clone()),
            ),
            None => ("New note".to_owned(), String::new(), String::new()),
        };

        let colors = row_colors(t, selected, active_window);
        let (above, below) = row_spacing(row_idx, count);
        let sel_click = match note {
            Some(note) if in_trash => Selection::Trashed(note.id.clone()),
            Some(note) => Selection::Note(note.id.clone()),
            None => Selection::Blank,
        };

        let title_el = text(title)
            .font(if selected {
                ui.font_bold(0.75)
            } else {
                ui.font(0.75)
            })
            .color(colors.title)
            .grow(1.0)
            .min_w(0.0)
            .truncate();

        let top_line = row()
            .w_full()
            .center_y()
            .gap(ui.rems(0.5))
            .child(title_el)
            .child(text(date).font(ui.font(0.6875)).color(colors.detail));

        let mut inner = col()
            .key(format!("note-row-{row_idx}"))
            .role("option")
            .a11y_selected(selected)
            .w_full()
            .h(height)
            .justify_center()
            .pl(ui.rems(ROW_PADDING))
            .pr(ui.rems(ROW_PADDING_RIGHT))
            .clip_soft(0.0)
            .on_press_tx(move |s: &mut Self, tx: &mut Tx| {
                s.restart_idle_timer(tx);
                s.select(sel_click.clone(), tx);
            })
            .child(top_line);

        if !preview.is_empty() {
            inner = inner.child(
                text(preview)
                    .font(ui.font(0.6875))
                    .color(colors.detail)
                    .w_full()
                    .truncate(),
            );
        }

        if ROW_INSET > 0.0 {
            inner = inner.radius(ui.corners.md);
        }
        if let Some(fill) = colors.fill {
            inner = inner.fill(fill);
        } else {
            inner = inner.fill(Color::TRANSPARENT).hover_fill(t.hover_fill());
        }

        el().w_full()
            .px(ui.rems(ROW_INSET))
            .pt(ui.rems(above))
            .pb(ui.rems(below))
            .child(inner)
    }

    fn render_editor_pane(&self, ui: &Ui<'_>, viewport_w: f32) -> El {
        let t = ui.theme;
        let dec = if self.editor.text == self.seen {
            markdown::decorations_from(&self.parsed, t)
        } else {
            markdown::decorations(&self.editor.text, t)
        };
        let readonly = self.selection.in_trash();

        let editor_field = text_input(&self.editor, ui.font(0.875))
            .key("note-editor")
            .label("Note")
            .w_full()
            .min_h(ui.rems(12.0))
            .color(t.foreground)
            .placeholder("Start typing…", t.placeholder())
            .caret_color(t.foreground)
            .selection_color(t.editor_selection())
            .return_inserts_newline(true)
            .read_only(readonly)
            .wrap()
            .spans(dec.spans)
            .strikes(dec.strikes)
            .on_edit(|s: &mut Self| &mut s.editor)
            .on_input_change(|s: &mut Self, tx: &mut Tx| {
                s.check_editor_changed(tx);
            })
            .on_input_key(|s: &mut Self, ev, tx| s.on_editor_key(ev, tx));

        let editor_bar = if title_bar::DRAWN {
            ui.scroll_bar().track_offset(ui.rems(1.25), 0.0)
        } else {
            ui.scroll_bar()
        };
        let mut editor_area = col()
            .key("editor-scroll")
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .pl(ui.rems(1.5))
            .pt(ui.rems(1.25))
            .pr(ui.rems(NOTE_RIGHT))
            .pb(ui.rems(1.25))
            .scroll(ScrollSpec::default())
            .on_press_tx(|s: &mut Self, tx: &mut Tx| {
                s.restart_idle_timer(tx);
                s.focus_content(tx);
            })
            .child(editor_field)
            .scroll_bar_styled(editor_bar);

        if title_bar::DRAWN {
            editor_area = el()
                .grow(1.0)
                .min_h(0.0)
                .w_full()
                .child(editor_area.w_full().h_full())
                .child(
                    title_bar::drag_area()
                        .absolute(0.0, 0.0)
                        .w_full()
                        .h(ui.rems(1.25)),
                );
        }

        col()
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .fill(desktop::content_background(t))
            .child(editor_area)
            .child(self.render_status_strip(ui, viewport_w))
    }

    fn render_status_strip(&self, ui: &Ui<'_>, viewport_w: f32) -> El {
        let t = ui.theme;
        let narrow = self.is_narrow(viewport_w);
        let problem = self.problem.as_deref().or(self.settings_problem.as_deref());

        let status = match (
            problem,
            self.notice.as_deref(),
            self.copied,
            &self.selection,
        ) {
            (Some(problem), ..) => text(problem)
                .key("status-problem")
                .font(ui.font(0.6875))
                .color(t.danger)
                .truncate(),
            (None, Some(notice), ..) => text(notice)
                .key("status-notice")
                .font(ui.font(0.6875))
                .color(t.secondary)
                .truncate(),
            (None, None, Some(format), _) => text(format!("Copied as {}", format.label()))
                .key("status-copied")
                .font(ui.font(0.6875))
                .color(t.secondary)
                .truncate(),
            (None, None, None, Selection::Note(_)) => match &self.loaded {
                Some(loaded) => text(format!(
                    "Saved · {}",
                    format_date(loaded.modified, chrono::Local::now())
                ))
                .key("status-saved")
                .font(ui.font(0.6875))
                .color(t.secondary)
                .truncate(),
                None => el().key("status-empty"),
            },
            (None, None, None, Selection::Trashed(_)) => text("In the Trash")
                .key("status-trashed")
                .font(ui.font(0.6875))
                .color(t.secondary)
                .truncate(),
            _ => el().key("status-empty"),
        };

        let show_copy = match self.selection {
            Selection::Blank => false,
            Selection::Note(_) => true,
            Selection::Trashed(_) => !narrow,
        };
        let noted = self.selection != Selection::Blank;

        let mut left = row().grow(1.0).min_w(0.0).center_y().gap(ui.rems(0.75));
        if show_copy {
            left = left.child(self.render_copy_buttons(ui));
        }
        left = left.child(status);

        let mut actions = row().center_y().gap(ui.rems(0.25));
        match self.selection.clone() {
            Selection::Note(_) => {
                actions = actions.child(
                    ui.icon_button(
                        "move-to-trash",
                        &icons::TRASH,
                        "Move to Trash",
                        &format!("Move to Trash ({})", shortcuts::MOVE_TO_TRASH),
                        true,
                    )
                    .on_press_tx(|s: &mut Self, tx: &mut Tx| s.move_to_trash(tx)),
                );
            }
            Selection::Trashed(id) => {
                let restore_id = id.clone();
                actions = actions
                    .child(
                        ui.button_base(
                            "restore",
                            "Restore",
                            ButtonVariant::Secondary,
                            false,
                            false,
                        )
                        .h(ui.rems(BAR_BUTTON_HEIGHT))
                        .radius(ui.bar_button_radius())
                        .on_press_tx(move |s: &mut Self, tx: &mut Tx| {
                            s.restore(restore_id.clone(), tx);
                        }),
                    )
                    .child(
                        ui.button_base(
                            "delete-forever",
                            "Delete forever",
                            ButtonVariant::Danger,
                            false,
                            false,
                        )
                        .h(ui.rems(BAR_BUTTON_HEIGHT))
                        .radius(ui.bar_button_radius())
                        .on_press(move |s: &mut Self| {
                            s.ask_to_delete_forever(id.clone());
                        }),
                    );
            }
            Selection::Blank => {}
        }

        let mut right =
            row()
                .center_y()
                .gap(ui.rems(0.5))
                .pr(if !noted { ui.rems(0.625) } else { 0.0 });
        if !narrow && (noted || self.words > 0) {
            let label = match self.words {
                1 => "1 word".to_owned(),
                n => format!("{n} words"),
            };
            right = right.child(
                text(label)
                    .key("word-count")
                    .font(ui.font(0.6875))
                    .color(t.secondary),
            );
        }
        right = right.child(actions);

        row()
            .h(ui.rems(BAR_HEIGHT))
            .w_full()
            .center_y()
            .justify_between()
            .gap(ui.rems(0.75))
            .pl(ui.rems(if show_copy { 0.8125 } else { 1.5 }))
            .pr(if MAC { ui.bar_inset() } else { ui.rems(0.125) })
            .border_sides([1.0, 0.0, 0.0, 0.0], t.divider())
            .child(left)
            .child(right)
    }

    fn render_copy_buttons(&self, ui: &Ui<'_>) -> El {
        let t = ui.theme;
        let format = self.config.copy_as;
        let label = format!("Copy as {}", format.label());
        let glyph = if self.copied.is_some() {
            &icons::CHECK
        } else {
            &icons::COPY
        };
        let copy = ui
            .button_base("copy-note", "", ButtonVariant::Secondary, false, false)
            .label(&label)
            .help(format!("{label} ({})", shortcuts::COPY_NOTE))
            .h(ui.rems(BAR_BUTTON_HEIGHT))
            .radius(ui.bar_button_radius())
            .child(icon(glyph, ui.rems(0.875)).color(t.foreground))
            .child(text("Copy").font(ui.font(0.75)).color(t.foreground))
            .on_press_tx(move |s: &mut Self, tx: &mut Tx| {
                s.copy_note(format, tx);
                s.focus_content(tx);
            });

        let mut trigger = ui
            .button_base(
                "copy-as",
                "",
                ButtonVariant::Secondary,
                self.copy_menu_open,
                false,
            )
            .label("Choose what to copy")
            .h(ui.rems(BAR_BUTTON_HEIGHT))
            .px(ui.rems(0.25))
            .radius(ui.bar_button_radius())
            .child(icon(&icons::CHEVRON_UP, ui.rems(0.875)).color(t.foreground))
            .on_press_tx(|s: &mut Self, tx: &mut Tx| {
                s.copy_menu_open = !s.copy_menu_open;
                if !s.copy_menu_open {
                    s.focus_content(tx);
                }
            });
        if !self.copy_menu_open {
            trigger = trigger.help("Copy as…");
        }
        if self.copy_menu_open {
            trigger = trigger.fill(t.pressed_fill());
        }

        row()
            .key("copy-buttons")
            .center_y()
            .child(copy)
            .child(trigger)
    }

    fn render_copy_menu(&self, ui: &Ui<'_>) -> Option<El> {
        if !self.copy_menu_open || self.selection == Selection::Blank {
            return None;
        }
        let current = self.config.copy_as;
        let mut menu = ui.menu_surface("copy-formats");
        for option in CopyFormat::ALL {
            let label = format!("Copy as {}", option.label());
            menu = menu.child(
                ui.menu_row(
                    format!("copy-format-{}", option.label()),
                    &label,
                    option == current,
                )
                .on_press_tx(move |s: &mut Self, tx: &mut Tx| {
                    s.copy_note(option, tx);
                    s.focus_content(tx);
                }),
            );
        }
        Some(
            el().key("copy-menu-layer")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .child(
                    el().key("copy-menu-backdrop")
                        .absolute(0.0, 0.0)
                        .w_full()
                        .h_full()
                        .on_press_tx(|s: &mut Self, tx: &mut Tx| {
                            s.copy_menu_open = false;
                            s.focus_content(tx);
                        }),
                )
                .child(
                    menu.anchored("copy-as", Side::Top, Align::Start, 4.0)
                        .anchored_margin(8.0),
                ),
        )
    }

    fn render_confirm_dialog(&self, ui: &Ui<'_>) -> Option<El> {
        let confirm = self.confirm.as_ref()?;
        let (title, description, label) = match confirm {
            Confirm::DeleteForever { .. } => (
                "Delete this note forever?",
                "This removes its file from the Trash and can't be undone.",
                "Delete forever",
            ),
            Confirm::EmptyTrash => (
                "Empty the Trash?",
                "This removes every file in the Trash and can't be undone.",
                "Empty Trash",
            ),
        };
        let popup = ui
            .dialog_popup("confirm-surface", 26.25)
            .role("alertdialog")
            .label(title)
            .modal_tx(false, |s: &mut Self, tx: &mut Tx| s.answer(false, tx))
            .child(ui.dialog_title(title))
            .child(ui.dialog_description(description))
            .child(
                row()
                    .w_full()
                    .justify_end()
                    .gap(ui.rems(0.5))
                    .child(
                        ui.dialog_button("cancel", "Cancel", ButtonVariant::Secondary)
                            .on_focus_change(|s: &mut Self, focused, _| {
                                s.confirm_cancel_focused = focused;
                            })
                            .on_press_tx(|s: &mut Self, tx: &mut Tx| s.answer(false, tx)),
                    )
                    .child(
                        ui.dialog_button("confirm", label, ButtonVariant::Danger)
                            .autofocus()
                            .on_press_tx(|s: &mut Self, tx: &mut Tx| s.answer(true, tx)),
                    ),
            );
        Some(
            el().key("confirm-backdrop")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .center()
                .fill(Color::BLACK.alpha(0.6))
                .child(popup),
        )
    }

    fn render_shortcuts_dialog(&self, ui: &Ui<'_>, viewport_h: f32) -> Option<El> {
        if !self.shortcuts_open {
            return None;
        }
        let t = ui.theme;
        let room = (viewport_h - ui.rems(7.0)).max(ui.rems(3.0));
        let mut rows = col()
            .key("shortcut-rows")
            .w_full()
            .gap(ui.rems(0.375))
            .max_h(room)
            .scroll(ScrollSpec::default());
        for (keys, action) in shortcuts::ALL {
            rows = rows.child(
                row()
                    .w_full()
                    .gap(ui.rems(1.0))
                    .child(
                        el().w(ui.rems(15.0))
                            .child(text(keys).font(ui.font(0.75)).color(t.bright)),
                    )
                    .child(
                        text(action)
                            .font(ui.font(0.75))
                            .color(t.secondary)
                            .grow(1.0)
                            .min_w(0.0),
                    ),
            );
        }
        let popup = ui
            .dialog_popup("shortcuts-surface", 36.0)
            .role("dialog")
            .label("Keyboard shortcuts")
            .modal_tx(true, |s: &mut Self, tx: &mut Tx| s.toggle_shortcuts(tx))
            .child(ui.dialog_title("Keyboard shortcuts"))
            .child(rows.scroll_bar_styled(ui.scroll_bar()));
        Some(
            el().key("shortcuts-backdrop")
                .absolute(0.0, 0.0)
                .w_full()
                .h_full()
                .center()
                .fill(Color::BLACK.alpha(0.6))
                .on_press_tx(|s: &mut Self, tx: &mut Tx| s.toggle_shortcuts(tx))
                .child(popup),
        )
    }
}

pub fn view(s: &Brouyon, cx: &mut Cx<Brouyon>) -> El {
    let rem = s.config.rem_px(s.desktop.text_scale);
    if title_bar::DRAWN {
        cx.set_titlebar(title_bar::titlebar(BAR_HEIGHT * rem));
    }
    let accent = macos::accent_from(cx.accent());
    let active_theme = theme::resolve(
        s.config.theme,
        cx.system_dark(),
        accent,
        &s.desktop.omarchy_theme,
        s.desktop.font.as_deref(),
    );
    let corners = desktop::corners(&s.desktop);
    let ui = Ui::new(rem, &active_theme, corners);

    cx.foreground(active_theme.foreground);
    cx.focus_ring(1.5, 1.0, active_theme.focus_border());
    cx.press_cursor(Cursor::Pointer);

    let (viewport_w, viewport_h) = cx.window_size();
    let fullscreen = cx.is_full_screen();

    let mut root = row()
        .key("brouyon-root")
        .w_full()
        .h_full()
        .fill(desktop::root_background(
            &active_theme,
            &s.desktop,
            s.window_focused,
        ))
        .on_press_tx(|s: &mut Brouyon, tx: &mut Tx| s.restart_idle_timer(tx))
        .child(s.render_sidebar(&ui, viewport_w, fullscreen))
        .child(s.render_editor_pane(&ui, viewport_w));

    if let Some(copy_menu) = s.render_copy_menu(&ui) {
        root = root.child(copy_menu);
    }
    if let Some(confirm) = s.render_confirm_dialog(&ui) {
        root = root.child(confirm);
    }
    if let Some(shortcuts) = s.render_shortcuts_dialog(&ui, viewport_h) {
        root = root.child(shortcuts);
    }

    root
}

fn format_date(time: SystemTime, now: chrono::DateTime<chrono::Local>) -> String {
    let time: chrono::DateTime<chrono::Local> = time.into();
    let days_ago = (now.date_naive() - time.date_naive()).num_days();
    if days_ago == 0 {
        time.format("%H:%M").to_string()
    } else if days_ago == 1 {
        "Yesterday".to_string()
    } else if time.year() == now.year() {
        time.format("%-d %b").to_string()
    } else {
        time.format("%-d %b %Y").to_string()
    }
}

#[cfg(test)]
impl Brouyon {
    pub fn editor_text(&self) -> &str {
        &self.editor.text
    }

    pub fn is_blank(&self) -> bool {
        self.selection == Selection::Blank
    }

    pub fn note_titles(&self) -> Vec<String> {
        self.notes.iter().map(|note| note.title.clone()).collect()
    }

    pub fn set_desktop_for_test(&mut self, desktop: Desktop) {
        self.desktop = desktop.clone();
        *self.desktop_shared.lock().unwrap() = desktop;
    }

    pub fn open_shortcuts_for_test(&mut self) {
        self.shortcuts_open = true;
    }

    pub fn open_confirm_empty_trash_for_test(&mut self) {
        self.confirm = Some(Confirm::EmptyTrash);
    }

    pub fn load_markdown_demo_for_test(&mut self) {
        let now = SystemTime::now();
        let day = Duration::from_secs(86_400);
        let md_note = "# Ideas for the weekend\n\nWalk to the old mill if it stays dry.\n\nOtherwise the **market**, and the *bakery* on the way back.\n\n## To bring\n\n- [x] Thermos\n- [ ] Rain jacket\n- [ ] Map of the valley\n\n> Leave before the bakery sells out.\n\nAsk about the `opening hours` on Sunday.";
        self.notes = vec![
            Note::new(
                NoteId::parse("2026-11-18 13-06-00.md").unwrap(),
                md_note.into(),
                now,
            ),
            Note::new(
                NoteId::parse("2026-11-17 10-00-00.md").unwrap(),
                "# Book recommendations\nfrom the club".into(),
                now - day,
            ),
            Note::new(
                NoteId::parse("2026-11-15 10-00-00.md").unwrap(),
                "# Fix the shelf in the hallway\nTwo screws are missing".into(),
                now - day * 3,
            ),
            Note::new(
                NoteId::parse("2026-11-13 10-00-00.md").unwrap(),
                "# Questions for the plumber\nWhy does the tap drip at night?".into(),
                now - day * 5,
            ),
        ];
        self.selection = Selection::Note(NoteId::parse("2026-11-18 13-06-00.md").unwrap());
        self.loaded = Some(Loaded {
            text: md_note.into(),
            modified: now,
        });
        self.editor = TextEdit::new(md_note);
        self.sync_seen();
        self.initial_focus_pending = false;
    }

    pub fn set_theme_for_test(&mut self, mode: ThemeMode) {
        self.config.theme = mode;
    }

    pub fn open_find_for_test(&mut self, query: &str) {
        self.filter_open = true;
        self.filter = TextEdit::new(query);
        self.listed_for = store::terms(query);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::desktop::Transparency;
    use rune::{App, AppSpec, Env, Mods, Runtime, clipboard};
    use std::fs;

    thread_local! {
        static TEST_STATE: std::cell::RefCell<Option<Brouyon>> = const { std::cell::RefCell::new(None) };
    }

    fn init_test_brouyon() -> Brouyon {
        TEST_STATE
            .with(|slot| slot.borrow_mut().take())
            .expect("test state initialized")
    }

    fn test_app(dir: &std::path::Path) -> (App<Brouyon>, clipboard::MemoryClipboard) {
        let store = Store::open(&NotesDir::try_new(dir).unwrap()).unwrap();
        let config = Config::for_test(dir);
        let desktop = Desktop::default();
        TEST_STATE.with(|slot| {
            *slot.borrow_mut() = Some(Brouyon::new(store, config, desktop, None));
        });
        let spec = AppSpec {
            poll: Some(|s: &mut Brouyon, now, tx| s.poll(now, tx)),
            ..AppSpec::new("Brouyon", (1060.0, 760.0), init_test_brouyon, view)
        };
        let app = App::new(spec)
            .on_focus(|s: &mut Brouyon, focused, tx| s.on_focus(focused, tx))
            .on_key_capture(|s: &mut Brouyon, ev, tx| s.on_key_capture(ev, tx))
            .on_close_request(|s: &mut Brouyon, tx| s.on_close_request(tx))
            .on_close(|s: &mut Brouyon, _| s.on_close());
        (app, clipboard::memory())
    }

    fn headless(dir: &std::path::Path) -> (Runtime<Brouyon>, clipboard::MemoryClipboard) {
        let (app, board) = test_app(dir);
        let mut rt = app.headless_runtime((1060.0, 760.0), Env::new(true, 1.0));
        rt.use_clipboard(&board);
        rt.frame(0.0);
        rt.frame(0.01);
        (rt, board)
    }

    fn cmd_mods(shift: bool) -> Mods {
        Mods {
            cmd: true,
            ctrl: !MAC,
            logo: MAC,
            shift,
            alt: false,
        }
    }

    fn type_text(rt: &mut Runtime<Brouyon>, s: &str, t: &mut f64) {
        for ch in s.chars() {
            *t += 0.01;
            rt.key(KeyEvent {
                key: Key::Text(ch.to_string()),
                mods: Mods::default(),
            });
            rt.frame(*t);
        }
    }

    #[test]
    fn opens_blank_and_autosaves_typed_note() {
        let dir = tempfile::tempdir().unwrap();
        let (mut rt, _) = headless(dir.path());
        assert!(rt.state.is_blank());
        assert!(rt.state.editor.focused);

        let mut t = 0.02;
        type_text(&mut rt, "# Hello\nBody line", &mut t);
        assert_eq!(rt.state.editor_text(), "# Hello\nBody line");
        assert_eq!(rt.state.words, 3);

        t += 0.5;
        rt.frame(t);
        assert!(!rt.state.is_blank());
        assert_eq!(rt.state.note_titles(), vec!["Hello"]);
    }

    #[test]
    fn ime_commit_is_saved_and_counted() {
        let dir = tempfile::tempdir().unwrap();
        let (mut rt, _) = headless(dir.path());
        rt.ime(rune::Ime::Preedit(
            "にほん".into(),
            Some((9, 9)),
            Vec::new(),
        ));
        rt.frame(0.05);
        rt.ime(rune::Ime::Commit("日本語 テスト".into()));
        rt.frame(0.10);
        assert_eq!(rt.state.words, 2);

        rt.frame(0.60);
        assert!(!rt.state.is_blank());
        assert_eq!(rt.state.note_titles(), vec!["日本語 テスト"]);
    }

    #[test]
    fn enter_continues_lists_and_ctrl_enter_ticks_tasks() {
        let dir = tempfile::tempdir().unwrap();
        let (mut rt, _) = headless(dir.path());
        let mut t = 0.02;
        type_text(&mut rt, "- milk", &mut t);
        t += 0.01;
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        rt.frame(t);
        assert_eq!(rt.state.editor_text(), "- milk\n- ");

        type_text(&mut rt, "bread", &mut t);
        t += 0.01;
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: cmd_mods(false),
        });
        rt.frame(t);
        assert_eq!(rt.state.editor_text(), "- milk\n- [ ] bread");

        t += 0.01;
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: cmd_mods(false),
        });
        rt.frame(t);
        assert_eq!(rt.state.editor_text(), "- milk\n- [x] bread");

        t += 0.01;
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods {
                shift: true,
                ..Default::default()
            },
        });
        rt.frame(t);
        assert_eq!(rt.state.editor_text(), "- milk\n- [x] bread\n");
    }

    #[test]
    fn copy_as_markdown_and_copy_as_text_write_clipboard() {
        let dir = tempfile::tempdir().unwrap();
        let (mut rt, board) = headless(dir.path());
        let mut t = 0.02;
        type_text(&mut rt, "# Heading\n\nSome **bold** text", &mut t);
        t += 0.5;
        rt.frame(t);

        t += 0.01;
        rt.key(KeyEvent {
            key: Key::Command('c'),
            mods: cmd_mods(true),
        });
        rt.frame(t);
        assert_eq!(
            board.text().as_deref().map(String::as_str),
            Some("# Heading\n\nSome **bold** text")
        );

        let (x, y) = rt.find("copy-as").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        t += 0.02;
        rt.frame(t);
        let (x, y) = rt.find("copy-format-text").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        t += 0.02;
        rt.frame(t);
        assert_eq!(
            board.text().as_deref().map(String::as_str),
            Some("Heading\n\nSome bold text")
        );
        assert_eq!(rt.state.config().copy_as, CopyFormat::Text);
    }

    #[test]
    fn find_filters_notes_and_enter_opens_match() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&NotesDir::try_new(dir.path()).unwrap()).unwrap();
        store.create("# Alpha\napple pie").unwrap();
        store.create("# Beta\nbanana bread").unwrap();
        let (mut rt, _) = headless(dir.path());

        let mut t = 0.02;
        rt.key(KeyEvent {
            key: Key::Command('f'),
            mods: cmd_mods(false),
        });
        rt.frame(t);
        assert!(rt.state.filter_open);
        type_text(&mut rt, "banana", &mut t);
        assert_eq!(rt.state.rows().len(), 1);

        t += 0.01;
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        rt.frame(t);
        assert_eq!(rt.state.editor_text(), "# Beta\nbanana bread");

        t += 0.01;
        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        rt.frame(t);
        assert!(!rt.state.filter_open);
    }

    #[test]
    fn trash_restore_and_delete_forever_work() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&NotesDir::try_new(dir.path()).unwrap()).unwrap();
        let id = store.create("# Throwaway\nbody").unwrap();
        let (mut rt, _) = headless(dir.path());

        rt.update(move |s, tx| s.select(Selection::Note(id), tx));
        rt.frame(0.05);

        rt.key(KeyEvent {
            key: Key::Backspace,
            mods: cmd_mods(true),
        });
        rt.frame(0.10);
        assert!(rt.state.is_blank());
        assert_eq!(rt.state.trash.len(), 1);

        rt.key(KeyEvent {
            key: Key::Command('t'),
            mods: cmd_mods(true),
        });
        rt.frame(0.15);
        assert!(rt.state.selection.in_trash());

        let (x, y) = rt.find("restore").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.20);
        assert!(!rt.state.selection.in_trash());
        assert_eq!(rt.state.notes.len(), 1);
        assert_eq!(rt.state.trash.len(), 0);

        rt.key(KeyEvent {
            key: Key::Backspace,
            mods: cmd_mods(true),
        });
        rt.frame(0.25);
        rt.key(KeyEvent {
            key: Key::Command('t'),
            mods: cmd_mods(true),
        });
        rt.frame(0.30);
        let (x, y) = rt.find("delete-forever").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.35);
        assert!(rt.state.confirm.is_some());

        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        rt.frame(0.40);
        assert!(rt.state.confirm.is_none());
        assert!(rt.state.trash.is_empty());
        assert!(rt.state.is_blank());
    }

    #[test]
    fn external_change_keeps_both_versions() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&NotesDir::try_new(dir.path()).unwrap()).unwrap();
        let id = store.create("original").unwrap();
        let (mut rt, _) = headless(dir.path());

        let id_clone = id.clone();
        rt.update(move |s, tx| s.select(Selection::Note(id_clone), tx));
        rt.frame(0.05);

        fs::write(dir.path().join(&id), "from another device").unwrap();

        let mut t = 0.10;
        type_text(&mut rt, " + mine", &mut t);
        t += 0.5;
        rt.frame(t);

        assert_eq!(rt.state.notes.len(), 2);
        assert_eq!(
            rt.state.notice.as_deref(),
            Some("Changed elsewhere. Your version is a new note.")
        );
        assert_eq!(
            fs::read_to_string(dir.path().join(&id)).unwrap(),
            "from another device"
        );
    }

    #[test]
    fn idle_timer_resets_to_blank_note() {
        let dir = tempfile::tempdir().unwrap();
        let (mut rt, _) = headless(dir.path());
        let mut t = 0.02;
        type_text(&mut rt, "Quick thought", &mut t);
        t += 0.5;
        rt.frame(t);
        assert!(!rt.state.is_blank());

        t += 305.0;
        rt.frame(t);
        assert!(rt.state.is_blank());
        assert_eq!(rt.state.editor_text(), "");
        assert_eq!(rt.state.note_titles(), vec!["Quick thought"]);
    }

    #[test]
    fn background_save_failure_never_lets_first_close_drop_unsaved_edits() {
        let dir = tempfile::tempdir().unwrap();
        let notes_dir = dir.path().join("notes");
        let (mut rt, _) = headless(&notes_dir);

        let mut t = 0.02;
        type_text(&mut rt, "Important unsaved text", &mut t);
        fs::remove_dir_all(&notes_dir).unwrap();

        t += 0.5;
        rt.frame(t);
        assert!(rt.state.problem.is_some());

        let mut first_close = CloseResponse::Close;
        rt.update(|s, tx| {
            first_close = s.on_close_request(tx);
        });
        assert_eq!(
            first_close,
            CloseResponse::Defer,
            "first explicit close must defer even after background autosave failed"
        );

        type_text(&mut rt, " + more", &mut t);
        let mut close_after_new_edit = CloseResponse::Close;
        rt.update(|s, tx| {
            close_after_new_edit = s.on_close_request(tx);
        });
        assert_eq!(
            close_after_new_edit,
            CloseResponse::Defer,
            "typing new edits after leave refusal must require a fresh leave warning"
        );

        let mut close_after_unnotified_edit = CloseResponse::Close;
        rt.update(|s, tx| {
            s.editor.insert(" + IME");
            close_after_unnotified_edit = s.on_close_request(tx);
        });
        assert_eq!(
            close_after_unnotified_edit,
            CloseResponse::Defer,
            "an unnotified IME edit after leave refusal must invalidate the prior leave warning"
        );

        let mut second_close = CloseResponse::Defer;
        rt.update(|s, tx| {
            second_close = s.on_close_request(tx);
        });
        assert_eq!(
            second_close,
            CloseResponse::Close,
            "second consecutive close without new edits leaves as requested"
        );
    }

    #[test]
    fn regaining_focus_preserves_unsaved_unnotified_edit() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&NotesDir::try_new(dir.path()).unwrap()).unwrap();
        let id = store.create("Original on disk").unwrap();
        let (mut rt, _) = headless(dir.path());

        let id_clone = id.clone();
        rt.update(move |s, tx| s.select(Selection::Note(id_clone), tx));
        rt.frame(0.05);

        fs::write(dir.path().join(&id), "Changed externally").unwrap();
        rt.update(|s, tx| {
            s.editor.insert(" + local IME");
            s.on_focus(true, tx);
        });
        rt.frame(0.10);

        assert!(
            rt.state.editor_text().contains("+ local IME"),
            "focus sync must detect pending editor text instead of overwriting it"
        );
    }

    #[test]
    fn confirm_dialog_blocks_leaked_keys_and_respects_cancel_focus() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&NotesDir::try_new(dir.path()).unwrap()).unwrap();
        let id = store.create("Keep me").unwrap();
        store.trash(&id).unwrap();
        let (mut rt, _) = headless(dir.path());

        rt.key(KeyEvent {
            key: Key::Command('t'),
            mods: cmd_mods(true),
        });
        rt.frame(0.10);
        let (x, y) = rt.find("delete-forever").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.15);
        assert!(rt.state.confirm.is_some());

        rt.key(KeyEvent {
            key: Key::Text("x".into()),
            mods: Mods::default(),
        });
        rt.frame(0.20);
        assert_eq!(rt.state.editor_text(), "Keep me");

        rt.update(|_, tx| tx.focus("cancel", true));
        rt.frame(0.25);
        rt.key(KeyEvent {
            key: Key::Enter,
            mods: Mods::default(),
        });
        rt.frame(0.30);

        assert!(rt.state.confirm.is_none());
        assert_eq!(
            rt.state.trash.len(),
            1,
            "pressing Enter while Cancel is focused must cancel, not permanently delete"
        );

        rt.key(KeyEvent {
            key: Key::Command('n'),
            mods: cmd_mods(false),
        });
        rt.frame(0.35);
        rt.key(KeyEvent {
            key: Key::Function(1),
            mods: Mods::default(),
        });
        rt.frame(0.40);
        assert!(rt.state.shortcuts_open);
        rt.key(KeyEvent {
            key: Key::Text("leaked".into()),
            mods: Mods::default(),
        });
        rt.frame(0.45);
        assert_eq!(
            rt.state.editor_text(),
            "",
            "typing while shortcuts modal is open must not leak into the editor"
        );
    }

    #[test]
    fn shortcuts_dialog_toggles_via_keyboard_over_glassy_window() {
        let dir = tempfile::tempdir().unwrap();
        let (mut rt, _) = headless(dir.path());
        rt.update(|s, _| {
            s.set_desktop_for_test(Desktop {
                transparency: Transparency::Glassy,
                ..Desktop::default()
            });
        });
        rt.key(KeyEvent {
            key: Key::Function(1),
            mods: Mods::default(),
        });
        rt.frame(0.05);
        assert!(rt.find("shortcuts-surface").is_some());

        let t = Theme::tokyo_night();
        let root_bg = desktop::root_background(&t, &rt.state.desktop, true);
        if !MAC {
            assert!(root_bg.a < 1.0, "glassy background must be translucent");
        }
        assert_eq!(t.background.a, 1.0, "dialog surface stays opaque");

        rt.key(KeyEvent {
            key: Key::Escape,
            mods: Mods::default(),
        });
        rt.frame(0.10);
        assert!(rt.find("shortcuts-surface").is_none());
    }

    #[test]
    fn note_list_and_editor_render_working_scrollbars() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&NotesDir::try_new(dir.path()).unwrap()).unwrap();
        let mut long_body = String::from("# Long note\n");
        for i in 0..80 {
            long_body.push_str(&format!("Line {i} of the long note\n"));
        }
        let long_id = store.create(&long_body).unwrap();
        for i in 0..30 {
            fs::write(
                dir.path()
                    .join(format!("2026-11-{:02} 10-00-{:02}.md", 1 + (i % 28), i)),
                format!("# Note {i}\nPreview line {i}"),
            )
            .unwrap();
        }

        let (mut rt, _) = headless(dir.path());
        rt.state.selection = Selection::Note(long_id);
        rt.state.editor = TextEdit::new(&long_body);
        rt.state.sync_seen();
        rt.frame(0.05);
        rt.frame(0.10);

        let bar_in = |rt: &Runtime<Brouyon>, area: &str| {
            let elements = rt.elements();
            let area_info = elements
                .iter()
                .find(|e| e.key.as_deref() == Some(area))
                .expect("scroll area present");
            let in_area = |e: &&rune::ElementInfo| {
                e.rect[0] >= area_info.rect[0] - 1.0
                    && e.rect[0] + e.rect[2] <= area_info.rect[0] + area_info.rect[2] + 1.0
                    && e.rect[1] >= area_info.rect[1] - 1.0
                    && e.rect[1] + e.rect[3] <= area_info.rect[1] + area_info.rect[3] + 1.0
            };
            let bar = elements
                .iter()
                .find(|e| e.key.as_deref() == Some("scroll-bar") && in_area(e))
                .cloned()
                .expect("scroll-bar inside area");
            let thumb = elements
                .iter()
                .find(|e| e.key.as_deref() == Some("thumb") && in_area(e))
                .cloned()
                .expect("thumb inside area");
            (area_info.rect, bar, thumb)
        };

        let (list_area, list_bar, list_thumb) = bar_in(&rt, "note-list-scroll-scroll-area");
        assert!(
            list_thumb.rect[3] > 0.0 && list_thumb.rect[3] < list_area[3],
            "note list thumb should reflect overflow: thumb={:?} area={:?}",
            list_thumb.rect,
            list_area
        );
        assert!(
            list_bar.opacity < 0.05,
            "note list scrollbar should auto-hide at rest, got opacity={}",
            list_bar.opacity
        );

        // Hovering near the list's right edge reveals the overlay scrollbar, and dragging scrolls.
        let before_scroll = rt.find("note-row-0").map(|(_, y)| y);
        let drag_x = list_thumb.rect[0] + list_thumb.rect[2] * 0.5;
        let drag_y0 = list_thumb.rect[1] + list_thumb.rect[3] * 0.5;
        let drag_y1 = list_area[1] + list_area[3] - 20.0;
        rt.pointer_move(drag_x, drag_y0);
        rt.frame(0.30);
        rt.frame(0.50);
        let (_, revealed_bar, _) = bar_in(&rt, "note-list-scroll-scroll-area");
        assert!(
            revealed_bar.opacity > 0.5,
            "hovering the right edge should reveal the list scrollbar, got opacity={}",
            revealed_bar.opacity
        );
        rt.pointer_down(drag_x, drag_y0);
        rt.pointer_move(drag_x, drag_y1);
        rt.frame(0.55);
        rt.pointer_up(drag_x, drag_y1);
        rt.frame(0.60);
        let after_scroll = rt.find("note-row-0").map(|(_, y)| y);
        assert_ne!(
            before_scroll, after_scroll,
            "dragging the note list scrollbar thumb must scroll the list"
        );

        let (editor_area, editor_bar, editor_thumb) = bar_in(&rt, "editor-scroll-scroll-area");
        assert!(
            (editor_bar.rect[0] + editor_bar.rect[2] - 1060.0).abs() < 1.0,
            "editor scrollbar should run along the window's right edge: {:?}",
            editor_bar.rect
        );
        assert!(
            editor_thumb.rect[3] > 0.0 && editor_thumb.rect[3] < editor_area[3],
            "editor thumb should reflect overflow: thumb={:?} area={:?}",
            editor_thumb.rect,
            editor_area
        );
    }

    #[test]
    #[ignore = "renders PNG screenshots to BROUYON_SCREENSHOTS"]
    fn screenshots() {
        let out_dir = std::path::PathBuf::from(
            std::env::var("BROUYON_SCREENSHOTS")
                .unwrap_or_else(|_| "/tmp/brouyon-rune-shots".into()),
        );
        fs::create_dir_all(&out_dir).unwrap();
        let prefix = if MAC { "mac-" } else { "" };

        let snap = |name: &str, size: &str, setup: fn(&mut Brouyon)| -> std::path::PathBuf {
            let dir = tempfile::tempdir().unwrap();
            let path = out_dir.join(format!("{prefix}{name}.png"));
            let path_str = path.to_string_lossy().into_owned();
            let store = Store::open(&NotesDir::try_new(dir.path()).unwrap()).unwrap();
            let config = Config::for_test(dir.path());
            let desktop = Desktop::default();
            let mut state = Brouyon::new(store, config, desktop, None);
            setup(&mut state);
            TEST_STATE.with(|slot| {
                *slot.borrow_mut() = Some(state);
            });
            let font = if MAC {
                macos::mono_font()
            } else {
                "JetBrainsMono Nerd Font"
            };
            let spec_app = App::new(AppSpec {
                min_size: Some((480.0, 320.0)),
                families: (font, font),
                poll: Some(|s: &mut Brouyon, now, tx| s.poll(now, tx)),
                ..AppSpec::new("Brouyon", (1060.0, 760.0), init_test_brouyon, view)
            })
            .window_options(rune::WindowOptions {
                transparent: true,
                ..Default::default()
            });
            let spec_app = if title_bar::DRAWN {
                spec_app.titlebar(title_bar::titlebar(BAR_HEIGHT * 16.0))
            } else {
                spec_app
            };
            spec_app
                .args(
                    [
                        "brouyon", "--snap", &path_str, "--size", size, "--scale", "2", "--settle",
                    ]
                    .into_iter()
                    .map(str::to_owned),
                )
                .try_run()
                .expect("headless snap");
            path
        };

        snap("markdown-note", "1060x760", |s| {
            s.load_markdown_demo_for_test();
        });
        snap("light", "1060x760", |s| {
            s.load_markdown_demo_for_test();
            s.set_theme_for_test(ThemeMode::Light);
        });
        snap("find", "1060x760", |s| {
            s.load_markdown_demo_for_test();
            s.open_find_for_test("bakery");
        });
        snap("shortcuts", "1060x760", |s| {
            s.load_markdown_demo_for_test();
            s.open_shortcuts_for_test();
        });
        snap("confirm", "1060x760", |s| {
            s.load_markdown_demo_for_test();
            s.open_confirm_empty_trash_for_test();
        });
        snap("scroll-list", "1060x760", |s| {
            s.load_markdown_demo_for_test();
            let now = SystemTime::now();
            let day = Duration::from_secs(86_400);
            for i in 1..=25u32 {
                s.notes.push(Note::new(
                    NoteId::parse(format!("2026-10-{:02} 10-00-{:02}.md", 1 + (i % 28), i))
                        .unwrap(),
                    format!("# Older note {i}\nA second line of preview text"),
                    now - day * (i + 5),
                ));
            }
        });
        let glassy_path = snap("glassy", "1060x760", |s| {
            s.load_markdown_demo_for_test();
            s.set_desktop_for_test(Desktop {
                transparency: Transparency::Glassy,
                ..Desktop::default()
            });
            s.open_shortcuts_for_test();
        });

        if !MAC {
            let img = image::open(&glassy_path).unwrap().to_rgba8();
            let corner_alpha = img.get_pixel(20, 20)[3];
            let center_alpha = img.get_pixel(img.width() / 2, img.height() / 2)[3];
            assert!(
                corner_alpha < 255,
                "expected translucent glassy corner pixel, got alpha={corner_alpha}"
            );
            assert_eq!(
                center_alpha, 255,
                "expected opaque dialog center pixel, got alpha={center_alpha}"
            );
        }
    }
}
