use std::{
    ops::Deref,
    path::{Component, Path, PathBuf},
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct IdleDelay(Duration);

impl IdleDelay {
    pub const MIN: Self = Self(Duration::from_secs(1));
    pub const MAX: Self = Self(Duration::from_secs(365 * 24 * 60 * 60));

    pub fn from_minutes(minutes: f64) -> Option<Self> {
        (minutes.is_finite() && minutes > 0.).then(|| {
            Duration::try_from_secs_f64(minutes * 60.)
                .map_or(Self::MAX, Self)
                .clamp(Self::MIN, Self::MAX)
        })
    }

    pub fn get(self) -> Duration {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextPercent(u32);

impl TextPercent {
    pub const MIN: Self = Self(80);
    pub const MAX: Self = Self(200);
    const STEP: u32 = 10;

    pub fn nearest(percent: u32) -> Self {
        let steps = percent.saturating_add(Self::STEP / 2) / Self::STEP;
        Self((steps * Self::STEP).clamp(Self::MIN.0, Self::MAX.0))
    }

    pub fn larger(self) -> Self {
        Self::nearest(self.0 + Self::STEP)
    }

    pub fn smaller(self) -> Self {
        Self::nearest(self.0 - Self::STEP)
    }

    pub fn get(self) -> u32 {
        self.0
    }
}

impl Default for TextPercent {
    fn default() -> Self {
        Self(100)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextScale(f32);

impl TextScale {
    pub const MIN: f32 = 0.25;
    pub const MAX: f32 = 4.0;

    pub fn new(scale: f32) -> Option<Self> {
        (scale.is_finite() && (Self::MIN..=Self::MAX).contains(&scale)).then_some(Self(scale))
    }

    pub fn get(self) -> f32 {
        self.0
    }
}

impl Default for TextScale {
    fn default() -> Self {
        Self(1.)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct NotesDir(PathBuf);

impl NotesDir {
    pub fn try_new(dir: impl AsRef<Path>) -> Option<Self> {
        let path = dir.as_ref();
        if !path.is_absolute() {
            return None;
        }
        let mut has_normal = false;
        for component in path.components() {
            match component {
                Component::ParentDir => return None,
                Component::Normal(_) => has_normal = true,
                Component::RootDir | Component::CurDir | Component::Prefix(_) => {}
            }
        }
        has_normal.then(|| Self(path.to_path_buf()))
    }
}

impl Deref for NotesDir {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_dir_rejects_relative_root_and_parent_traversal() {
        for dir in ["", "~", "Notes", "../Notes", "/", "/srv/../etc"] {
            assert!(NotesDir::try_new(dir).is_none(), "{dir}");
        }
        assert_eq!(
            &*NotesDir::try_new("/srv/notes").unwrap(),
            Path::new("/srv/notes")
        );
    }

    #[test]
    fn idle_delay_rejects_non_finite_and_non_positive() {
        assert_eq!(IdleDelay::from_minutes(f64::INFINITY), None);
        assert_eq!(IdleDelay::from_minutes(f64::NEG_INFINITY), None);
        assert_eq!(IdleDelay::from_minutes(f64::NAN), None);
        assert_eq!(IdleDelay::from_minutes(0.0), None);
        assert_eq!(IdleDelay::from_minutes(-5.0), None);
    }

    #[test]
    fn text_scale_rejects_out_of_bounds_values() {
        assert_eq!(TextScale::new(0.0), None);
        assert_eq!(TextScale::new(1e-30), None);
        assert_eq!(TextScale::new(1e30), None);
        assert_eq!(TextScale::new(f32::INFINITY), None);
        assert_eq!(TextScale::new(f32::NAN), None);
        assert_eq!(TextScale::new(1.5).map(TextScale::get), Some(1.5));
    }
}
