use rune::{CloseResponse, Tx, WindowHandle};

#[derive(Default)]
pub struct SaveState(State);

#[derive(Clone, Copy, Default, PartialEq)]
enum State {
    #[default]
    Kept,
    Pending,
    LeaveWarned,
}

#[must_use]
pub struct Kept(());

#[must_use]
pub struct Warned(());

impl SaveState {
    pub fn changed(&mut self) {
        self.0 = State::Pending;
    }

    pub fn saved(&mut self) -> Kept {
        self.0 = State::Kept;
        Kept(())
    }

    pub fn background_refused(&mut self) {
        self.0 = State::Pending;
    }

    pub fn leave_refused(&mut self) {
        self.0 = State::LeaveWarned;
    }

    pub fn kept(&self) -> Option<Kept> {
        (self.0 == State::Kept).then_some(Kept(()))
    }

    pub fn warned(&self) -> Option<Warned> {
        (self.0 == State::LeaveWarned).then_some(Warned(()))
    }
}

#[must_use]
pub struct MayLeave(());

impl Kept {
    pub fn may_leave(self) -> MayLeave {
        MayLeave(())
    }
}

impl Warned {
    pub fn may_leave_anyway(self) -> MayLeave {
        MayLeave(())
    }
}

impl MayLeave {
    #[expect(clippy::disallowed_methods, reason = "the text may go")]
    pub fn quit(self, tx: &mut Tx) {
        tx.quit();
    }

    #[expect(clippy::disallowed_methods, reason = "the text may go")]
    pub fn close(self, tx: &mut Tx) {
        tx.close_window();
    }

    pub fn allow_close(self) -> CloseResponse {
        CloseResponse::Close
    }
}

#[expect(clippy::disallowed_methods, reason = "there is no text")]
pub fn close_textless(tx: &mut Tx) {
    tx.close_window();
}

#[expect(clippy::disallowed_methods, reason = "there is no text")]
pub fn close_textless_handle(handle: &WindowHandle) {
    handle.close();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_failure_never_arms_leave_warning() {
        let mut state = SaveState::default();
        state.changed();
        state.background_refused();
        assert!(state.kept().is_none());
        assert!(state.warned().is_none());
    }

    #[test]
    fn new_edit_after_leave_refusal_clears_leave_warning() {
        let mut state = SaveState::default();
        state.changed();
        state.leave_refused();
        assert!(state.warned().is_some());

        state.changed();
        assert!(state.warned().is_none());
        assert!(state.kept().is_none());
    }
}
