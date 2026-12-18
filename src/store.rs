use crate::checked::NotesDir;
use std::{
    borrow::Borrow,
    collections::HashMap,
    fmt,
    fs::{self, File, Metadata},
    io::{self, Read, Write},
    iter,
    ops::Deref,
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime},
};

const TRASH_DIR: &str = ".trash";
const EXTENSION: &str = "md";
pub const TEMP_PREFIX: &str = ".~";
const PREVIEW_CHARS: usize = 200;
const CACHE_SETTLE: Duration = Duration::from_secs(2);
static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NoteId(String);

impl NoteId {
    pub fn parse(name: impl Into<String>) -> Option<Self> {
        let name = name.into();
        Self::is_valid(&name).then_some(Self(name))
    }

    fn is_valid(name: &str) -> bool {
        if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\', '\0']) {
            return false;
        }
        let mut components = Path::new(name).components();
        matches!(
            (components.next(), components.next()),
            (Some(Component::Normal(_)), None)
        )
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Deref for NoteId {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for NoteId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl AsRef<Path> for NoteId {
    fn as_ref(&self) -> &Path {
        Path::new(&self.0)
    }
}

impl Borrow<str> for NoteId {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for NoteId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl PartialEq<str> for NoteId {
    fn eq(&self, other: &str) -> bool {
        self.0 == other
    }
}

impl PartialEq<&str> for NoteId {
    fn eq(&self, other: &&str) -> bool {
        self.0 == *other
    }
}

impl PartialEq<String> for NoteId {
    fn eq(&self, other: &String) -> bool {
        self.0 == *other
    }
}

impl PartialEq<NoteId> for String {
    fn eq(&self, other: &NoteId) -> bool {
        *self == other.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileStamp {
    dev: u64,
    ino: u64,
    len: u64,
    modified: SystemTime,
    ctime: i64,
    ctime_nsec: i64,
    settled: bool,
}

impl FileStamp {
    fn from_metadata(meta: &Metadata, scan_now: SystemTime) -> Option<Self> {
        let modified = meta.modified().ok()?;
        let ctime = meta.ctime();
        let ctime_nsec = meta.ctime_nsec();
        let settled = u64::try_from(ctime)
            .ok()
            .zip(u32::try_from(ctime_nsec).ok())
            .and_then(|(secs, nanos)| {
                let ctime_sys = SystemTime::UNIX_EPOCH.checked_add(Duration::new(secs, nanos))?;
                scan_now.duration_since(ctime_sys).ok()
            })
            .is_some_and(|age| age >= CACHE_SETTLE);
        Some(Self {
            dev: meta.dev(),
            ino: meta.ino(),
            len: meta.len(),
            modified,
            ctime,
            ctime_nsec,
            settled,
        })
    }

    fn matches(self, other: Self) -> bool {
        self.settled
            && self.dev == other.dev
            && self.ino == other.ino
            && self.len == other.len
            && self.modified == other.modified
            && self.ctime == other.ctime
            && self.ctime_nsec == other.ctime_nsec
    }
}

#[derive(Clone, Debug)]
pub struct Note {
    pub id: NoteId,
    pub title: String,
    pub preview: String,
    pub modified: SystemTime,
    text: String,
    stamp: Option<FileStamp>,
}

impl PartialEq for Note {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.title == other.title
            && self.preview == other.preview
            && self.modified == other.modified
            && self.text == other.text
    }
}

impl Note {
    pub fn new(id: NoteId, text: String, modified: SystemTime) -> Self {
        Self::with_stamp(id, text, modified, None)
    }

    fn with_stamp(
        id: NoteId,
        text: String,
        modified: SystemTime,
        stamp: Option<FileStamp>,
    ) -> Self {
        let (title, preview) = {
            let mut lines = content_lines(&text);
            let title = lines.next().unwrap_or_default().to_owned();
            let preview =
                truncate_chars(lines.next().unwrap_or_default(), PREVIEW_CHARS).to_owned();
            (title, preview)
        };
        Self {
            id,
            title,
            preview,
            modified,
            text,
            stamp,
        }
    }

    #[cfg(test)]
    pub fn matches(&self, terms: &[String]) -> bool {
        let mut scratch = String::new();
        self.matches_with_buf(terms, &mut scratch)
    }

    pub fn matches_with_buf(&self, terms: &[String], scratch: &mut String) -> bool {
        let haystack = self.text.as_str();
        let ascii = haystack.is_ascii();
        if ascii && terms.iter().any(|t| !t.is_ascii()) {
            return false;
        }
        let mut lowered = false;
        terms
            .iter()
            .filter(|t| t.is_ascii())
            .chain(terms.iter().filter(|t| !t.is_ascii()))
            .all(|term| contains_term(haystack, ascii, term, scratch, &mut lowered))
    }

    pub fn found_line(&self, terms: &[String]) -> Option<String> {
        if terms.is_empty() {
            return None;
        }
        let mut scratch = String::new();
        content_lines(&self.text)
            .skip(1)
            .find(|line| {
                let ascii = line.is_ascii();
                let mut lowered = false;
                terms
                    .iter()
                    .any(|term| contains_term(line, ascii, term, &mut scratch, &mut lowered))
            })
            .map(|line| truncate_chars(line, PREVIEW_CHARS).to_owned())
    }
}

fn truncate_chars(s: &str, max_chars: usize) -> &str {
    if s.len() <= max_chars {
        return s;
    }
    match s.char_indices().nth(max_chars) {
        Some((idx, _)) => &s[..idx],
        None => s,
    }
}

/// Only U+0130 ('İ' -> "i\u{307}") and U+212A ('K' -> "k") are non-ASCII code points
/// whose Unicode lowercasing produces an ASCII letter.
fn may_match_unicode_to_ascii(haystack: &str, ascii_term: &str) -> bool {
    let bytes = ascii_term.as_bytes();
    (bytes.iter().any(|&b| (b | 0x20) == b'i') && haystack.contains('\u{0130}'))
        || (bytes.iter().any(|&b| (b | 0x20) == b'k') && haystack.contains('\u{212A}'))
}

fn to_lowercase_into(text: &str, buf: &mut String) {
    buf.clear();
    buf.reserve(text.len());
    for ch in text.chars() {
        if ch.is_ascii() {
            buf.push(ch.to_ascii_lowercase());
        } else {
            buf.extend(ch.to_lowercase());
        }
    }
}

fn contains_term(
    haystack: &str,
    haystack_ascii: bool,
    term: &str,
    scratch: &mut String,
    has_lowered: &mut bool,
) -> bool {
    if term.is_ascii() {
        if contains_ascii_ignore_case(haystack.as_bytes(), term.as_bytes()) {
            return true;
        }
        if haystack_ascii || !may_match_unicode_to_ascii(haystack, term) {
            return false;
        }
    } else if haystack_ascii {
        return false;
    }
    if !*has_lowered {
        to_lowercase_into(haystack, scratch);
        *has_lowered = true;
    }
    scratch.contains(term)
}

fn contains_ascii_ignore_case(haystack: &[u8], needle: &[u8]) -> bool {
    let Some((&first, tail)) = needle.split_first() else {
        return true;
    };
    if needle.len() > haystack.len() {
        return false;
    }
    let first_lower = first.to_ascii_lowercase();
    let limit = haystack.len() - tail.len();
    let search = &haystack[..limit];
    if first_lower.is_ascii_lowercase() {
        for (i, &b) in search.iter().enumerate() {
            if (b | 0x20) == first_lower
                && haystack[i + 1..i + 1 + tail.len()].eq_ignore_ascii_case(tail)
            {
                return true;
            }
        }
    } else {
        let mut offset = 0;
        while let Some(rel) = search[offset..].iter().position(|&b| b == first_lower) {
            let i = offset + rel;
            if haystack[i + 1..i + 1 + tail.len()].eq_ignore_ascii_case(tail) {
                return true;
            }
            offset = i + 1;
        }
    }
    false
}

pub fn terms(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_lowercase).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Saved {
    Written,
    Changed,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Removed {
    Gone,
    Changed,
}

pub struct Store {
    dir: PathBuf,
    trash: PathBuf,
}

impl Store {
    pub fn open(dir: &NotesDir) -> io::Result<Self> {
        let dir = dir.to_path_buf();
        let trash = dir.join(TRASH_DIR);
        fs::create_dir_all(&trash)?;
        Ok(Self { dir, trash })
    }

    pub fn folders(&self) -> Vec<PathBuf> {
        vec![self.dir.clone(), self.trash.clone()]
    }

    #[cfg(test)]
    pub fn list(&self) -> io::Result<Vec<Note>> {
        let mut notes = Vec::new();
        let entries = fs::read_dir(&self.dir)?;
        scan_into(&self.dir, entries, &mut notes);
        Ok(notes)
    }

    pub fn list_trash(&self) -> io::Result<Vec<Note>> {
        let mut trash = Vec::new();
        let entries = fs::read_dir(&self.trash)?;
        scan_into(&self.trash, entries, &mut trash);
        Ok(trash)
    }

    /// Refreshes both `notes` and `trash` in place, reusing unchanged cached notes.
    /// Returns `Ok(true)` if either list changed, `Ok(false)` if both are identical.
    /// If reading either directory fails, neither vector is modified.
    pub fn sync_lists(&self, notes: &mut Vec<Note>, trash: &mut Vec<Note>) -> io::Result<bool> {
        let notes_entries = fs::read_dir(&self.dir)?;
        let trash_entries = fs::read_dir(&self.trash)?;
        let notes_changed = scan_into(&self.dir, notes_entries, notes);
        let trash_changed = scan_into(&self.trash, trash_entries, trash);
        Ok(notes_changed || trash_changed)
    }

    pub fn read(&self, id: &NoteId) -> io::Result<String> {
        fs::read_to_string(self.dir.join(id))
    }

    pub fn read_trashed(&self, id: &NoteId) -> io::Result<String> {
        fs::read_to_string(self.trash.join(id))
    }

    pub fn modified(&self, id: &NoteId) -> io::Result<SystemTime> {
        fs::metadata(self.dir.join(id))?.modified()
    }

    pub fn create(&self, text: &str) -> io::Result<NoteId> {
        let stem = chrono::Local::now().format("%Y-%m-%d %H-%M-%S").to_string();
        Staged::write(&self.dir, &stem, text)?.into_note(&self.dir, &stem)
    }

    pub fn save(&self, id: &NoteId, loaded: &str, text: &str) -> io::Result<Saved> {
        let target = self.dir.join(id);
        let seen = [loaded, text];
        keep_stale(&self.dir, id.as_str())?;
        let staged = Staged::write(&self.dir, id.as_str(), text)?;
        match fs::read(&target) {
            Ok(held) if held == text.as_bytes() => return Ok(Saved::Written),
            Ok(held) if held != loaded.as_bytes() => return Ok(Saved::Changed),
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        gap();
        let taken = match staged.put(&target)? {
            Put::Written => return Ok(Saved::Written),
            Put::Changed => return Ok(Saved::Changed),
            Put::Swapped(taken) => taken,
        };
        let Some(unseen) = taken.drop_if_seen(&seen)? else {
            return Ok(Saved::Written);
        };
        gap();
        let back = swap(&unseen.0, &target);
        gap();
        let left = match back {
            Ok(()) => unseen.drop_if_seen(&seen)?,
            Err(_) => Some(unseen),
        };
        if let Some(left) = left {
            left.keep(&self.dir, id.as_str())?;
        }
        Ok(Saved::Changed)
    }

    pub fn remove_unchanged(&self, id: &NoteId, loaded: &str) -> io::Result<Removed> {
        remove_if_holds(&self.dir, id.as_str(), loaded)
    }

    pub fn trash(&self, id: &NoteId) -> io::Result<NoteId> {
        move_to_free_name(&self.dir.join(id), &self.trash, stem_of(id.as_str()))
    }

    pub fn restore(&self, id: &NoteId) -> io::Result<NoteId> {
        move_to_free_name(&self.trash.join(id), &self.dir, stem_of(id.as_str()))
    }

    pub fn purge(&self, id: &NoteId, shown: &str) -> io::Result<Removed> {
        remove_if_holds(&self.trash, id.as_str(), shown)
    }

    pub fn empty_trash(&self) -> io::Result<()> {
        for note in self.list_trash()? {
            let _ = remove_if_holds(&self.trash, note.id.as_str(), &note.text)?;
        }
        Ok(())
    }
}

fn remove_if_holds(dir: &Path, name: &str, text: &str) -> io::Result<Removed> {
    match fs::read(dir.join(name)) {
        Ok(held) if held != text.as_bytes() => return Ok(Removed::Changed),
        Ok(_) => {}
        Err(error) => return gone(Err(error)).map(|()| Removed::Gone),
    }
    gap();
    let Some(taken) = Taken::take(dir, name)? else {
        return Ok(Removed::Gone);
    };
    let Some(unseen) = taken.drop_if_seen(&[text])? else {
        return Ok(Removed::Gone);
    };
    gap();
    unseen.keep(dir, name).map(|_| Removed::Changed)
}

fn gone(removed: io::Result<()>) -> io::Result<()> {
    match removed {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

pub(crate) fn replace_settings_file_atomically(
    dir: &Path,
    name: &str,
    text: &str,
) -> io::Result<()> {
    Staged::write_raw(dir, name, text)?.replace(&dir.join(name))
}

enum Put {
    Written,
    Changed,
    Swapped(Taken),
}

struct Staged(PathBuf);

impl Staged {
    fn write_raw(dir: &Path, name: &str, text: &str) -> io::Result<Self> {
        let path = dir.join(unique_temp_name(name, "writing"));
        let mut file = File::create_new(&path)?;
        let staged = Self(path);
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        Ok(staged)
    }

    fn write(dir: &Path, name: &str, text: &str) -> io::Result<Self> {
        let mut writing = Self::write_raw(dir, name, text)?;
        let ready = dir.join(unique_temp_name(name, "swap"));
        move_new(&writing.0, &ready)?;
        writing.0 = ready;
        Ok(writing)
    }

    fn moved(mut self) {
        self.0 = PathBuf::new();
    }

    fn put(self, target: &Path) -> io::Result<Put> {
        use rustix::io::Errno;
        match swap(&self.0, target) {
            Ok(()) => {
                let taken = Taken(self.0.clone());
                self.moved();
                Ok(Put::Swapped(taken))
            }
            Err(Errno::NOENT) => {
                gap();
                match move_new(&self.0, target) {
                    Ok(()) => {
                        self.moved();
                        Ok(Put::Written)
                    }
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(Put::Changed),
                    Err(error) => Err(error),
                }
            }
            Err(error) => Err(error.into()),
        }
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "the settings file is atomically replaced in place"
    )]
    fn replace(self, target: &Path) -> io::Result<()> {
        fs::rename(&self.0, target)?;
        self.moved();
        Ok(())
    }

    fn into_note(self, dir: &Path, stem: &str) -> io::Result<NoteId> {
        let id = move_to_free_name(&self.0, dir, stem)?;
        self.moved();
        Ok(id)
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.0.as_os_str().is_empty() {
            let _ = fs::remove_file(&self.0);
        }
    }
}

#[must_use]
struct Taken(PathBuf);

impl Taken {
    fn take(dir: &Path, name: &str) -> io::Result<Option<Self>> {
        keep_stale(dir, name)?;
        let temp = dir.join(unique_temp_name(name, "taken"));
        match move_new(&dir.join(name), &temp) {
            Ok(()) => Ok(Some(Self(temp))),
            Err(error) => gone(Err(error)).map(|()| None),
        }
    }

    fn drop_if_seen(self, seen: &[&str]) -> io::Result<Option<Self>> {
        let held = fs::read(&self.0);
        if held.is_ok_and(|held| seen.iter().any(|text| held == text.as_bytes())) {
            fs::remove_file(&self.0).map(|()| None)
        } else {
            Ok(Some(self))
        }
    }

    fn keep(self, dir: &Path, name: &str) -> io::Result<NoteId> {
        move_to_free_name(&self.0, dir, stem_of(name))
    }
}

fn keep_stale(dir: &Path, name: &str) -> io::Result<()> {
    let prefix = format!("{TEMP_PREFIX}{name}.");
    let legacy = format!("{TEMP_PREFIX}{name}.tmp");
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for entry in entries.flatten() {
        let os_name = entry.file_name();
        let Some(file_name) = os_name.to_str() else {
            continue;
        };
        if file_name == legacy {
            gone(move_to_free_name(&entry.path(), dir, stem_of(name)).map(drop))?;
        } else if let Some(rest) = file_name.strip_prefix(&prefix) {
            match stale_temp_action(rest) {
                StaleTemp::Recover => {
                    gone(move_to_free_name(&entry.path(), dir, stem_of(name)).map(drop))?;
                }
                StaleTemp::Discard => {
                    gone(fs::remove_file(entry.path()))?;
                }
                StaleTemp::Keep => {}
            }
        }
    }
    Ok(())
}

enum StaleTemp {
    Recover,
    Discard,
    Keep,
}

fn stale_temp_action(rest: &str) -> StaleTemp {
    if rest == "taken" || rest == "swap" {
        return StaleTemp::Recover;
    }
    let Some((tag, kind)) = rest.rsplit_once('.') else {
        return StaleTemp::Keep;
    };
    let Some((pid_str, _seq)) = tag.split_once('-') else {
        return StaleTemp::Keep;
    };
    let Ok(pid) = pid_str.parse::<u32>() else {
        return StaleTemp::Keep;
    };
    if pid == std::process::id() || process_is_alive(pid) {
        return StaleTemp::Keep;
    }
    match kind {
        "taken" | "swap" => StaleTemp::Recover,
        "writing" => StaleTemp::Discard,
        _ => StaleTemp::Keep,
    }
}

fn process_is_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let proc_dir = Path::new("/proc");
    proc_dir.is_dir() && proc_dir.join(pid.to_string()).exists()
}

fn swap(one: &Path, other: &Path) -> rustix::io::Result<()> {
    use rustix::fs;
    fs::renameat_with(fs::CWD, one, fs::CWD, other, fs::RenameFlags::EXCHANGE)
}

#[cfg(test)]
thread_local! {
    static MEANWHILE: std::cell::RefCell<std::collections::VecDeque<Box<dyn FnOnce()>>> =
        const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
}

fn gap() {
    #[cfg(test)]
    if let Some(act) = MEANWHILE.with(|acts| acts.borrow_mut().pop_front()) {
        act();
    }
}

#[cfg(test)]
pub mod testing {
    use super::MEANWHILE;

    pub fn at_gap(nth: usize, act: impl FnOnce() + 'static) {
        MEANWHILE.with(|acts| {
            let mut acts = acts.borrow_mut();
            while acts.len() + 1 < nth {
                acts.push_back(Box::new(|| {}));
            }
            acts.push_back(Box::new(act));
        });
    }

    pub fn every_gap_was_reached() -> bool {
        MEANWHILE.with(|acts| acts.borrow().is_empty())
    }
}

fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::{fs, io::Errno};
    match fs::renameat_with(fs::CWD, from, fs::CWD, to, fs::RenameFlags::NOREPLACE) {
        Err(Errno::INVAL | Errno::NOSYS | Errno::NOTSUP) => move_new_in_two(from, to),
        moved => Ok(moved?),
    }
}

/// For a folder whose file system can't refuse to replace, such as NFS.
#[expect(clippy::disallowed_methods, reason = "asked just before")]
fn move_new_in_two(from: &Path, to: &Path) -> io::Result<()> {
    if fs::symlink_metadata(to).is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(from, to)
}

fn move_to_free_name(from: &Path, dir: &Path, stem: &str) -> io::Result<NoteId> {
    let numbered = (2..).map(|n| format!("{stem}-{n}.{EXTENSION}"));
    for candidate in iter::once(format!("{stem}.{EXTENSION}")).chain(numbered) {
        let id = NoteId::parse(candidate)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid note file name"))?;
        match move_new(from, &dir.join(&id)) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            moved => return moved.map(|()| id),
        }
    }
    unreachable!("an unbounded range always has another name")
}

fn stem_of(id: &str) -> &str {
    id.strip_suffix(".md").unwrap_or(id)
}

fn unique_temp_name(name: &str, kind: &str) -> String {
    let pid = std::process::id();
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{TEMP_PREFIX}{name}.{pid}-{seq}.{kind}")
}

fn read_note_file(
    entry: &fs::DirEntry,
    path: &Path,
    id: NoteId,
    known_meta: Option<Metadata>,
    scan_now: SystemTime,
) -> Option<Note> {
    let (mut file, meta) = match known_meta {
        Some(meta) => (File::open(path).ok()?, meta),
        None if entry.file_type().is_ok_and(|ft| ft.is_file()) => {
            let file = File::open(path).ok()?;
            let meta = file.metadata().ok()?;
            (file, meta)
        }
        None => {
            let meta = fs::metadata(path).ok()?;
            if !meta.is_file() {
                return None;
            }
            (File::open(path).ok()?, meta)
        }
    };
    if !meta.is_file() {
        return None;
    }
    let stamp = FileStamp::from_metadata(&meta, scan_now);
    let modified = stamp.map(|s| s.modified).or_else(|| meta.modified().ok())?;
    let mut text = String::with_capacity(usize::try_from(meta.len()).unwrap_or(0));
    file.read_to_string(&mut text).ok()?;
    Some(Note::with_stamp(id, text, modified, stamp))
}

fn scan_into(dir: &Path, entries: fs::ReadDir, notes: &mut Vec<Note>) -> bool {
    let scan_now = SystemTime::now();
    let prev_len = notes.len();
    let mut reused = vec![false; prev_len];
    let mut reused_count = 0usize;
    let mut updated_stamps: Vec<(usize, Option<FileStamp>)> = Vec::new();
    let mut fresh = Vec::new();
    let mut path_buf = dir.to_path_buf();

    {
        let mut existing: HashMap<&str, usize> = HashMap::with_capacity(prev_len);
        for (idx, note) in notes.iter().enumerate() {
            existing.insert(note.id.as_str(), idx);
        }

        for entry in entries {
            let Ok(entry) = entry else {
                continue;
            };
            let os_name = entry.file_name();
            let Some(name) = os_name.to_str() else {
                continue;
            };
            if !name.ends_with(".md") || !NoteId::is_valid(name) {
                continue;
            }
            path_buf.push(&os_name);
            let slot = existing.get(name).copied().filter(|&s| !reused[s]);
            let mut known_meta = None;
            if let Some(slot) = slot
                && let Some(prev_stamp) = notes[slot].stamp
            {
                let Ok(meta) = fs::metadata(&path_buf) else {
                    path_buf.pop();
                    continue;
                };
                if !meta.is_file() {
                    path_buf.pop();
                    continue;
                }
                if FileStamp::from_metadata(&meta, scan_now)
                    .is_some_and(|cur| prev_stamp.matches(cur))
                {
                    reused[slot] = true;
                    reused_count += 1;
                    path_buf.pop();
                    continue;
                }
                known_meta = Some(meta);
            }
            let id = NoteId(name.to_owned());
            let read = read_note_file(&entry, &path_buf, id, known_meta, scan_now);
            path_buf.pop();
            if let Some(note) = read {
                if let Some(slot) = slot
                    && notes[slot] == note
                {
                    reused[slot] = true;
                    reused_count += 1;
                    updated_stamps.push((slot, note.stamp));
                } else {
                    fresh.push(note);
                }
            }
        }
    }

    for (slot, stamp) in updated_stamps {
        notes[slot].stamp = stamp;
    }

    let order_cmp = |a: &Note, b: &Note| b.modified.cmp(&a.modified).then_with(|| b.id.cmp(&a.id));
    if fresh.is_empty()
        && reused_count == prev_len
        && notes.windows(2).all(|w| order_cmp(&w[0], &w[1]).is_le())
    {
        return false;
    }

    if prev_len > 0 {
        let mut idx = 0;
        notes.retain(|_| {
            let keep = reused[idx];
            idx += 1;
            keep
        });
    }
    notes.extend(fresh);
    notes.sort_by(order_cmp);
    true
}

fn content_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .filter(|line| !is_fence(line))
        .map(clean_line)
        .filter(|line| !line.is_empty())
}

pub(crate) fn is_fence(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("```") || line.starts_with("~~~")
}

fn clean_line(line: &str) -> &str {
    let mut s = line.trim().trim_start_matches(['#', '>', ' ', '\t']);
    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = s.strip_prefix(marker) {
            s = rest;
            break;
        }
    }
    if let Some((number, rest)) = s.split_once(". ")
        && !number.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit())
    {
        s = rest;
    }
    for task in ["[ ] ", "[x] ", "[X] "] {
        if let Some(rest) = s.strip_prefix(task) {
            s = rest;
            break;
        }
    }
    let s = unwrapped(s.trim()).trim();
    if s.bytes().all(|b| matches!(b, b'-' | b'=' | b' ')) {
        return "";
    }
    s
}

fn unwrapped(s: &str) -> &str {
    let is_mark = |c: char| matches!(c, '*' | '_' | '`' | '~');
    let opening = &s[..s.len() - s.trim_start_matches(is_mark).len()];
    let closing = &s[s.trim_end_matches(is_mark).len()..];
    let inner = s.trim_matches(is_mark);
    if opening.chars().rev().eq(closing.chars()) && !inner.contains(is_mark) {
        inner
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::{
        testing::{at_gap, every_gap_was_reached},
        *,
    };
    use crate::watch::testing::QUIET;
    use std::{
        os::unix::fs::{MetadataExt, PermissionsExt},
        time::Duration,
    };

    fn store() -> (tempfile::TempDir, Store) {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&NotesDir::try_new(dir.path()).unwrap()).unwrap();
        (dir, store)
    }

    fn note_id(name: &str) -> NoteId {
        NoteId::parse(name).unwrap()
    }

    fn set_modified(path: &Path, secs: u64) {
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(secs);
        File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(time)
            .unwrap();
    }

    #[test]
    fn a_new_folder_has_no_notes_and_a_trash_folder() {
        let (dir, store) = store();
        assert!(store.list().unwrap().is_empty());
        assert!(dir.path().join(".trash").is_dir());
    }

    #[test]
    fn create_writes_the_exact_text_as_a_plain_md_file() {
        let (dir, store) = store();
        let id = store.create("# Héllo\n\nwörld").unwrap();
        assert!(id.ends_with(".md"));
        assert_eq!(
            fs::read_to_string(dir.path().join(&id)).unwrap(),
            "# Héllo\n\nwörld"
        );
        assert_eq!(store.read(&id).unwrap(), "# Héllo\n\nwörld");
    }

    #[test]
    fn new_notes_are_named_after_their_creation_time() {
        let (_dir, store) = store();
        let id = store.create("x").unwrap();
        let stem = id.strip_suffix(".md").unwrap();
        assert!(chrono::NaiveDateTime::parse_from_str(stem, "%Y-%m-%d %H-%M-%S").is_ok());
    }

    #[test]
    fn notes_from_earlier_versions_of_the_app_work_like_any_other() {
        let (dir, store) = store();
        let name = note_id("2026-10-28 00-15-15.md");
        fs::write(dir.path().join(&name), "# Older note\nbody").unwrap();
        fs::write(dir.path().join(".trash/2026-10-28 00-13-49.md"), "binned").unwrap();

        let notes = store.list().unwrap();
        assert_eq!(notes[0].id, name);
        assert_eq!(notes[0].title, "Older note");
        assert_eq!(store.list_trash().unwrap().len(), 1);

        assert_eq!(
            store.save(&name, "# Older note\nbody", "edited").unwrap(),
            Saved::Written
        );
        assert_eq!(store.read(&name).unwrap(), "edited");
        let trashed = store.trash(&name).unwrap();
        assert_eq!(trashed, name, "keeps its name through the trash");
        assert_eq!(store.restore(&trashed).unwrap(), name);
    }

    #[test]
    fn notes_created_in_the_same_second_get_different_files() {
        let (_dir, store) = store();
        let ids: Vec<_> = (0..3)
            .map(|n| store.create(&format!("note {n}")).unwrap())
            .collect();
        assert_ne!(ids[0], ids[1]);
        assert_ne!(ids[1], ids[2]);
        assert_ne!(ids[0], ids[2]);
        assert_eq!(store.list().unwrap().len(), 3);
    }

    fn files(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name != ".trash")
            .collect();
        names.sort();
        names
    }

    #[test]
    fn saving_replaces_the_contents_and_leaves_no_temp_file() {
        let (dir, store) = store();
        let id = store.create("old").unwrap();
        assert_eq!(store.save(&id, "old", "new").unwrap(), Saved::Written);
        assert_eq!(store.read(&id).unwrap(), "new");
        assert_eq!(files(dir.path()), [id]);
    }

    #[test]
    fn a_failed_save_keeps_the_previous_contents_and_cleans_up() {
        let (dir, store) = store();
        let id = store.create("old").unwrap();
        if fs::metadata(dir.path()).unwrap().uid() != 0 {
            let set_mode = |mode| {
                fs::set_permissions(dir.path(), fs::Permissions::from_mode(mode)).unwrap();
            };
            set_mode(0o500);
            let saved = store.save(&id, "old", "new");
            set_mode(0o700);
            assert!(saved.is_err());
            assert_eq!(store.read(&id).unwrap(), "old");
            assert_eq!(files(dir.path()), [id.as_str()]);
        }

        let blocked = note_id("blocked.md");
        fs::create_dir(dir.path().join(&blocked)).unwrap();
        assert!(store.save(&blocked, "", "new").is_err());
        assert!(replace_settings_file_atomically(dir.path(), "blocked.md", "new").is_err());
        assert_eq!(store.read(&id).unwrap(), "old");
        assert_eq!(files(dir.path()), [id, blocked]);
    }

    #[test]
    fn a_save_in_progress_has_a_name_dropbox_never_syncs() {
        use notify::{RecursiveMode, Watcher};
        let (dir, store) = store();
        let id = store.create("old").unwrap();
        let (sender, events) = std::sync::mpsc::channel();
        let mut watcher = notify::recommended_watcher(sender).unwrap();
        watcher
            .watch(dir.path(), RecursiveMode::NonRecursive)
            .unwrap();
        while events.recv_timeout(QUIET).is_ok() {}

        store.save(&id, "old", "new").unwrap();
        let names: Vec<_> = iter::from_fn(|| events.recv_timeout(Duration::from_secs(1)).ok())
            .flat_map(|event| event.unwrap().paths)
            .filter(|path| path != dir.path())
            .map(|path| path.file_name().unwrap().to_str().unwrap().to_owned())
            .collect();
        let never_synced = |name: &String| name.starts_with(".~");
        assert!(names.iter().any(never_synced), "{names:?}");
        assert!(
            names.iter().all(|name| *name == id || never_synced(name)),
            "{names:?}"
        );
    }

    #[test]
    fn saving_leaves_a_file_changed_elsewhere_alone() {
        let (dir, store) = store();
        let id = store.create("as loaded").unwrap();
        fs::write(dir.path().join(&id), "changed elsewhere").unwrap();

        assert_eq!(
            store.save(&id, "as loaded", "typed here").unwrap(),
            Saved::Changed
        );
        assert_eq!(store.read(&id).unwrap(), "changed elsewhere");
        assert_eq!(files(dir.path()), [id]);
    }

    #[test]
    fn saving_a_note_deleted_elsewhere_brings_it_back() {
        let (dir, store) = store();
        let id = store.create("as loaded").unwrap();
        fs::remove_file(dir.path().join(&id)).unwrap();

        assert_eq!(
            store.save(&id, "as loaded", "typed here").unwrap(),
            Saved::Written
        );
        assert_eq!(store.read(&id).unwrap(), "typed here");
    }

    #[test]
    fn saving_text_the_file_already_holds_keeps_its_date() {
        let (dir, store) = store();
        let id = store.create("as loaded").unwrap();
        fs::write(dir.path().join(&id), "the same on both").unwrap();
        set_modified(&dir.path().join(&id), 1000);

        assert_eq!(
            store.save(&id, "as loaded", "the same on both").unwrap(),
            Saved::Written
        );
        assert_eq!(
            store.modified(&id).unwrap(),
            SystemTime::UNIX_EPOCH + Duration::from_secs(1000)
        );
    }

    #[test]
    fn a_file_that_is_no_longer_text_is_never_overwritten() {
        let (dir, store) = store();
        let id = store.create("as loaded").unwrap();
        fs::write(dir.path().join(&id), [0xff, 0xfe, 0x00]).unwrap();

        assert_eq!(
            store.save(&id, "as loaded", "typed here").unwrap(),
            Saved::Changed
        );
        assert_eq!(fs::read(dir.path().join(&id)).unwrap(), [0xff, 0xfe, 0x00]);
    }

    #[test]
    fn an_emptied_note_is_removed_unless_it_changed_elsewhere() {
        let (dir, store) = store();
        let id = store.create("as loaded").unwrap();
        fs::write(dir.path().join(&id), "changed elsewhere").unwrap();
        assert_eq!(
            store.remove_unchanged(&id, "as loaded").unwrap(),
            Removed::Changed
        );
        assert_eq!(store.read(&id).unwrap(), "changed elsewhere");

        assert_eq!(
            store.remove_unchanged(&id, "changed elsewhere").unwrap(),
            Removed::Gone
        );
        assert!(files(dir.path()).is_empty());
        assert_eq!(
            store.remove_unchanged(&id, "changed elsewhere").unwrap(),
            Removed::Gone,
            "one already gone is as gone as was asked"
        );
    }

    fn they_write(path: PathBuf, text: &'static str) -> impl FnOnce() + 'static {
        move || fs::write(path, text).unwrap()
    }

    fn texts(dir: &Path) -> Vec<String> {
        let mut texts: Vec<_> = files(dir)
            .iter()
            .map(|name| fs::read_to_string(dir.join(name)).unwrap())
            .collect();
        texts.sort();
        texts
    }

    #[test]
    fn a_file_that_changes_between_the_look_and_the_save_is_put_back() {
        let (dir, store) = store();
        let id = store.create("as loaded").unwrap();
        at_gap(1, they_write(dir.path().join(&id), "theirs"));

        assert_eq!(
            store.save(&id, "as loaded", "typed here").unwrap(),
            Saved::Changed
        );
        assert!(every_gap_was_reached());
        assert_eq!(store.read(&id).unwrap(), "theirs");
        assert_eq!(files(dir.path()), [id]);
    }

    #[test]
    fn a_file_that_changes_again_while_it_is_put_back_is_kept_too() {
        let (dir, store) = store();
        let id = store.create("as loaded").unwrap();
        at_gap(1, they_write(dir.path().join(&id), "theirs"));
        at_gap(2, they_write(dir.path().join(&id), "theirs again"));

        assert_eq!(
            store.save(&id, "as loaded", "typed here").unwrap(),
            Saved::Changed
        );
        assert!(every_gap_was_reached());
        assert_eq!(store.read(&id).unwrap(), "theirs");
        assert_eq!(texts(dir.path()), ["theirs", "theirs again"]);
    }

    #[test]
    fn a_file_deleted_between_the_look_and_the_save_is_written_again() {
        let (dir, store) = store();
        let id = store.create("as loaded").unwrap();
        let path = dir.path().join(&id);
        at_gap(1, move || fs::remove_file(path).unwrap());

        assert_eq!(
            store.save(&id, "as loaded", "typed here").unwrap(),
            Saved::Written
        );
        assert!(every_gap_was_reached());
        assert_eq!(texts(dir.path()), ["typed here"]);
    }

    #[test]
    fn a_file_that_comes_back_during_the_save_is_never_replaced() {
        for gap in [1, 2] {
            let (dir, store) = store();
            let id = store.create("as loaded").unwrap();
            fs::remove_file(dir.path().join(&id)).unwrap();
            at_gap(gap, they_write(dir.path().join(&id), "theirs"));

            let saved = store.save(&id, "as loaded", "typed here");
            assert!(every_gap_was_reached());
            assert_eq!(saved.unwrap(), Saved::Changed, "in gap {gap}");
            assert_eq!(store.read(&id).unwrap(), "theirs");
            assert_eq!(files(dir.path()), [id]);
        }
    }

    #[test]
    fn a_file_that_changes_between_the_look_and_the_removal_is_put_back() {
        let (dir, store) = store();
        let id = store.create("as loaded").unwrap();
        at_gap(1, they_write(dir.path().join(&id), "theirs"));

        assert_eq!(
            store.remove_unchanged(&id, "as loaded").unwrap(),
            Removed::Changed
        );
        assert!(every_gap_was_reached());
        assert_eq!(store.read(&id).unwrap(), "theirs");
        assert_eq!(files(dir.path()), [id]);
    }

    #[test]
    fn a_file_put_back_never_replaces_one_that_took_its_name() {
        let (dir, store) = store();
        let id = store.create("as loaded").unwrap();
        at_gap(1, they_write(dir.path().join(&id), "theirs"));
        at_gap(2, they_write(dir.path().join(&id), "newer"));

        assert_eq!(
            store.remove_unchanged(&id, "as loaded").unwrap(),
            Removed::Changed
        );
        assert!(every_gap_was_reached());
        assert_eq!(store.read(&id).unwrap(), "newer");
        assert_eq!(texts(dir.path()), ["newer", "theirs"]);
    }

    #[test]
    fn a_trashed_note_that_changes_between_the_look_and_the_purge_is_put_back() {
        let (dir, store) = store();
        let path = dir.path().join(".trash/one.md");
        fs::write(&path, "shown").unwrap();
        at_gap(1, they_write(path, "theirs"));

        let one = note_id("one.md");
        assert_eq!(store.purge(&one, "shown").unwrap(), Removed::Changed);
        assert!(every_gap_was_reached());
        assert_eq!(store.read_trashed(&one).unwrap(), "theirs");
        assert_eq!(files(&dir.path().join(".trash")), ["one.md"]);
    }

    #[test]
    fn a_displaced_file_left_by_a_crashed_process_becomes_a_note_on_next_operation() {
        let (dir, store) = store();
        let id = store.create("as loaded").unwrap();
        let left_save = dir.path().join(format!("{TEMP_PREFIX}{id}.0-1.swap"));

        fs::write(&left_save, "left by a save").unwrap();
        assert_eq!(
            store.save(&id, "as loaded", "typed here").unwrap(),
            Saved::Written
        );
        assert_eq!(texts(dir.path()), ["left by a save", "typed here"]);

        let left_remove = dir.path().join(format!("{TEMP_PREFIX}{id}.0-2.taken"));
        fs::write(&left_remove, "left by a removal").unwrap();
        assert_eq!(
            store.remove_unchanged(&id, "typed here").unwrap(),
            Removed::Gone
        );
        assert_eq!(texts(dir.path()), ["left by a removal", "left by a save"]);
    }

    #[test]
    fn list_is_newest_modified_first() {
        let (dir, store) = store();
        for (name, secs) in [("a.md", 100), ("b.md", 300), ("c.md", 200)] {
            fs::write(dir.path().join(name), name).unwrap();
            set_modified(&dir.path().join(name), secs);
        }
        let ids: Vec<_> = store.list().unwrap().into_iter().map(|n| n.id).collect();
        assert_eq!(ids, ["b.md", "c.md", "a.md"]);
    }

    #[test]
    fn list_ignores_dotfiles_other_extensions_folders_and_non_utf8_files() {
        let (dir, store) = store();
        fs::write(dir.path().join(".hidden.md"), "x").unwrap();
        fs::write(
            dir.path().join(format!("{TEMP_PREFIX}note.md.0-0.swap")),
            "x",
        )
        .unwrap();
        fs::write(dir.path().join("image.png"), "x").unwrap();
        fs::create_dir(dir.path().join("folder.md")).unwrap();
        fs::write(dir.path().join("binary.md"), [0xff, 0xfe, 0x00]).unwrap();
        fs::write(dir.path().join("real.md"), "real").unwrap();
        let ids: Vec<_> = store.list().unwrap().into_iter().map(|n| n.id).collect();
        assert_eq!(ids, ["real.md"]);
        assert_eq!(
            fs::read(dir.path().join("binary.md")).unwrap(),
            [0xff, 0xfe, 0x00]
        );
    }

    #[test]
    fn trash_and_restore_round_trip_keeps_text_and_date() {
        let (dir, store) = store();
        let id = store.create("keep me").unwrap();
        set_modified(&dir.path().join(&id), 1000);
        let trashed = store.trash(&id).unwrap();
        assert!(store.list().unwrap().is_empty());
        assert_eq!(store.list_trash().unwrap().len(), 1);
        assert_eq!(store.read_trashed(&trashed).unwrap(), "keep me");

        let restored = store.restore(&trashed).unwrap();
        assert!(store.list_trash().unwrap().is_empty());
        assert_eq!(store.read(&restored).unwrap(), "keep me");
        assert_eq!(
            store.list().unwrap()[0].modified,
            SystemTime::UNIX_EPOCH + Duration::from_secs(1000)
        );
    }

    #[test]
    fn restoring_never_overwrites_a_note_with_the_same_name() {
        let (dir, store) = store();
        let same = note_id("same.md");
        fs::write(dir.path().join(".trash/same.md"), "trashed").unwrap();
        fs::write(dir.path().join("same.md"), "current").unwrap();
        fs::write(dir.path().join("same-2.md"), "second").unwrap();
        let restored = store.restore(&same).unwrap();
        assert_ne!(restored, same);
        assert_ne!(restored, "same-2.md");
        assert_eq!(store.read(&same).unwrap(), "current");
        assert_eq!(store.read(&note_id("same-2.md")).unwrap(), "second");
        assert_eq!(store.read(&restored).unwrap(), "trashed");
    }

    #[test]
    fn purging_leaves_a_note_that_holds_something_else() {
        let (dir, store) = store();
        let one = note_id("one.md");
        fs::write(dir.path().join(".trash/one.md"), "theirs").unwrap();
        assert_eq!(store.purge(&one, "shown").unwrap(), Removed::Changed);
        assert_eq!(store.read_trashed(&one).unwrap(), "theirs");
    }

    #[test]
    fn purge_and_empty_trash_only_touch_the_trash() {
        let (_dir, store) = store();
        let kept = store.create("kept").unwrap();
        for text in ["one", "two", "three"] {
            let id = store.create(text).unwrap();
            store.trash(&id).unwrap();
        }
        let first = store.list_trash().unwrap()[0].id.clone();
        let shown = store.read_trashed(&first).unwrap();
        assert_eq!(store.purge(&first, &shown).unwrap(), Removed::Gone);
        assert_eq!(store.list_trash().unwrap().len(), 2);
        store.empty_trash().unwrap();
        assert!(store.list_trash().unwrap().is_empty());
        assert_eq!(store.read(&kept).unwrap(), "kept");
    }

    #[test]
    fn purging_a_note_that_is_already_gone_is_not_a_failure() {
        let (dir, store) = store();
        let one = note_id("one.md");
        fs::write(dir.path().join(".trash/one.md"), "one").unwrap();
        fs::write(dir.path().join(".trash/two.md"), "two").unwrap();
        fs::remove_file(dir.path().join(".trash/one.md")).unwrap();
        assert_eq!(store.purge(&one, "one").unwrap(), Removed::Gone);
        assert_eq!(store.list_trash().unwrap().len(), 1);
    }

    #[test]
    fn note_id_rejects_path_traversal_and_hidden_names() {
        for bad in [
            "",
            ".",
            "..",
            ".hidden.md",
            "../outside.md",
            "/etc/passwd",
            "a/b.md",
            "a\\b.md",
        ] {
            assert!(NoteId::parse(bad).is_none(), "{bad:?} must be rejected");
        }
        assert!(NoteId::parse("2026-12-08 10-00-00.md").is_some());
    }

    #[test]
    fn partial_writing_file_from_crash_is_never_promoted_to_a_note() {
        let (dir, store) = store();
        let id = store.create("good note").unwrap();
        let partial = dir.path().join(format!("{TEMP_PREFIX}{id}.0-0.writing"));
        fs::write(&partial, "half written garbage").unwrap();

        assert_eq!(
            store.save(&id, "good note", "updated note").unwrap(),
            Saved::Written
        );
        assert_eq!(texts(dir.path()), ["updated note"]);
    }

    #[test]
    fn empty_trash_leaves_externally_modified_trashed_note() {
        let (dir, store) = store();
        let id = store.create("original").unwrap();
        let trashed = store.trash(&id).unwrap();
        let path = dir.path().join(".trash").join(&trashed);
        at_gap(1, they_write(path, "changed externally"));

        store.empty_trash().unwrap();
        assert!(every_gap_was_reached());
        assert_eq!(store.read_trashed(&trashed).unwrap(), "changed externally");
    }

    #[test]
    fn titles_come_from_the_first_line_with_content() {
        for (text, title) in [
            ("Plain title\nsecond", "Plain title"),
            ("\n\n  \nAfter blanks", "After blanks"),
            ("# Heading", "Heading"),
            ("### Deep heading ", "Deep heading"),
            ("> Quoted", "Quoted"),
            ("- item", "item"),
            ("* item", "item"),
            ("12. numbered", "numbered"),
            ("- [ ] task", "task"),
            ("- [x] done", "done"),
            ("**bold**", "bold"),
            ("---\nAfter a rule", "After a rule"),
            ("Title\n=====", "Title"),
            ("#\nAfter an empty heading", "After an empty heading"),
            ("--help flag", "--help flag"),
            ("é accentué", "é accentué"),
            ("", ""),
            ("  \n \n", ""),
            ("```sh\nmake install\n```", "make install"),
            ("~~~\ncode\n~~~", "code"),
            ("~~struck~~", "struck"),
            ("_**both**_", "both"),
            ("***", ""),
            (
                "Ask about the `opening hours`",
                "Ask about the `opening hours`",
            ),
            ("**Note:** read this", "**Note:** read this"),
            ("*one* and *two*", "*one* and *two*"),
            ("__init__.py", "__init__.py"),
            ("snake_case_name", "snake_case_name"),
        ] {
            assert_eq!(note(text).title, title, "for {text:?}");
        }
    }

    #[test]
    fn previews_come_from_the_next_line_with_content() {
        for (text, preview) in [
            ("", ""),
            ("Title", ""),
            ("Title\n\n  \n", ""),
            ("Title\nSecond", "Second"),
            ("\nTitle\n  \nSecond line\nThird", "Second line"),
            ("# Title\n\n- milk\n- eggs", "milk"),
            ("Title\n---\nnext", "next"),
            ("Title\n=====\nnext", "next"),
            ("Install\n```sh\nmake install\n```", "make install"),
            ("Title\n- [x] done", "done"),
            ("Title\nsee `this`", "see `this`"),
        ] {
            assert_eq!(note(text).preview, preview, "for {text:?}");
        }
    }

    fn note(text: &str) -> Note {
        Note::new(note_id("a.md"), text.into(), SystemTime::UNIX_EPOCH)
    }

    #[test]
    fn a_note_is_found_by_every_word_in_any_order_and_case() {
        let note = note("# Courses du Samedi\n\n- Pain\n- café moulu");
        for (query, found) in [
            ("", true),
            ("   ", true),
            ("pain", true),
            ("PAIN", true),
            ("samedi courses", true),
            ("café pain", true),
            ("CAFÉ", true),
            ("moul", true),
            ("pain thé", false),
            ("dimanche", false),
        ] {
            assert_eq!(note.matches(&terms(query)), found, "for {query:?}");
        }
    }

    #[test]
    fn the_line_a_note_was_found_by_is_one_under_its_title() {
        let note = note("# Plumber\n\nCall on Monday\n- about the **tap**\n- and the Tap again");
        assert_eq!(
            note.found_line(&terms("TAP")).as_deref(),
            Some("about the **tap**")
        );
        assert_eq!(
            note.found_line(&terms("plumber monday")).as_deref(),
            Some("Call on Monday"),
            "any of the words will do"
        );
        assert_eq!(note.found_line(&terms("plumber")), None, "only the title");
        assert_eq!(note.found_line(&terms("")), None, "nothing looked for");
    }

    #[test]
    fn a_long_found_line_is_cut_between_characters() {
        let note = note(&format!("Title\n{}", "é".repeat(PREVIEW_CHARS * 2)));
        assert_eq!(
            note.found_line(&terms("é")),
            Some("é".repeat(PREVIEW_CHARS))
        );
    }

    #[test]
    fn a_long_preview_is_cut_between_characters() {
        let note = note(&format!("Title\n{}", "é".repeat(PREVIEW_CHARS * 2)));
        assert_eq!(note.preview, "é".repeat(PREVIEW_CHARS));
    }

    #[test]
    fn the_list_carries_each_notes_preview() {
        let (dir, store) = store();
        fs::write(dir.path().join("a.md"), "# Groceries\n\n- milk").unwrap();
        let note = &store.list().unwrap()[0];
        assert_eq!(note.title, "Groceries");
        assert_eq!(note.preview, "milk");
    }

    #[test]
    fn sync_lists_detects_same_length_in_place_edits_and_skips_unchanged() {
        let (dir, store) = store();
        let path = dir.path().join("a.md");
        fs::write(&path, "aaaa").unwrap();
        let mut notes = Vec::new();
        let mut trash = Vec::new();

        assert!(store.sync_lists(&mut notes, &mut trash).unwrap());
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].title, "aaaa");

        assert!(!store.sync_lists(&mut notes, &mut trash).unwrap());

        // Same-length immediate in-place overwrite within the racy window must still be detected.
        fs::write(&path, "bbbb").unwrap();
        assert!(store.sync_lists(&mut notes, &mut trash).unwrap());
        assert_eq!(notes[0].title, "bbbb");

        // Deletion is detected.
        fs::remove_file(&path).unwrap();
        assert!(store.sync_lists(&mut notes, &mut trash).unwrap());
        assert!(notes.is_empty());
    }

    #[test]
    fn search_handles_unicode_to_ascii_lowercasing_edge_cases() {
        let kelvin = note("Temperature 300\u{212A}");
        assert!(kelvin.matches(&terms("k")));
        assert!(kelvin.matches(&terms("300k")));

        let dotted_i = note("\u{0130}stanbul\nBody with \u{0130}zmir");
        assert!(dotted_i.matches(&terms("i")));
        assert_eq!(
            dotted_i.found_line(&terms("i")).as_deref(),
            Some("Body with \u{0130}zmir")
        );

        let ascii_only = note("Plain ASCII note");
        assert!(!ascii_only.matches(&terms("café")));
        assert_eq!(ascii_only.found_line(&terms("café")), None);
    }
}
