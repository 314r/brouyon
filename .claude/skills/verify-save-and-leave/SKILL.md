---
name: verify-save-and-leave
description: "Formally verify Brouyon's save, focus-sync, crash-recovery, and window-close protocol in TLA+. Use when changing SaveState, MayLeave, flush, may_leave, on_focus, sync_with_disk, on_close_request, Store::save, Staged, Taken, or keep_stale."
---

# Verify save and leave

This skill checks the concurrent save, external-sync, crash-recovery, and window-close protocol of Brouyon with TLC (`verify/SaveAndLeave.tla`).

## Covered code

- [src/kept.rs](../../../src/kept.rs): `SaveState`, `State`, `changed`, `saved`, `background_refused`, `leave_refused`, `kept`, `warned`, `MayLeave`.
- [src/app.rs](../../../src/app.rs): `check_editor_changed`, `flush`, `flush_inner`, `may_leave`, `on_focus`, `sync_with_disk`, `refresh_open_note`, `on_close_request`.
- [src/store.rs](../../../src/store.rs): `Store::save`, `Staged::write`, `Staged::put`, `Taken`, `keep_stale`.

Last confirmed in sync at commit: `c69d896`

Check whether your change touches covered code:

```sh
git diff c69d896 -- src/kept.rs src/app.rs src/store.rs
```

## Properties verified

- `NoFirstCloseDataLoss`. Closing or quitting never drops unsaved edits unless a prior explicit close attempt already failed and warned the user for the exact current text, with no new edit typed since. Breaking this loses unsaved typing on the first close attempt or after a late edit.
- `NoSilentEditOverwrite`. Regaining focus or syncing from disk never replaces un-evented or IME editor text with disk content. Breaking this silently discards text the user just committed.
- `NoExternalEditLost`. Saving a note never overwrites an unseen edit written by another device or app. Breaking this destroys external work from Dropbox or another editor.
- `NoPartialCrashPromotion`. Crash recovery discards incomplete `.writing` temp files and never promotes them into visible notes. Breaking this creates corrupted duplicate notes after a crash.

## Run the check

Run TLC directly:

```sh
./verify/check
```

Read every TLC result with the `/statechart` skill against `verify/SaveAndLeave.tla`, `verify/SaveAndLeave.cfg`, and `verify/SaveAndLeave.view.mjs`. When an invariant breaks, `/statechart` gives the shortest path to the failure in plain words. When every invariant holds, `/statechart` draws the state graph.

## When a change touches covered code

1. Inspect the diff against the sync commit above.
2. Update `verify/SaveAndLeave.tla` so every indivisible step in the model still matches an indivisible step in the Rust code. Do not weaken any invariant to make a check pass.
3. Run `./verify/check` and read the result with `/statechart`.
4. If an invariant breaks, replay the counterexample steps against the Rust code with a test in `src/app.rs`, `src/kept.rs`, or `src/store.rs`.
   - If the real code reproduces the failure, you found a real bug. Fix the Rust code and keep the invariant.
   - If the real code prevents the step sequence, the model missed a real guard. Tighten the action precondition in `verify/SaveAndLeave.tla` and recheck.
5. After confirming the model describes the code at the new commit and `./verify/check` passes, update the sync commit SHA in this file.

## Scope and bounds

- Bounded to one open note with up to two local revisions (`v1`, `v2`), one unseen external revision (`ext`), one partial crash temp file, and toggling disk writability.
- Assumes `RENAME_EXCHANGE` and `RENAME_NOREPLACE` are atomic syscalls as provided by `rustix::fs::renameat_with`.
- Does not cover the cross-window Settings bridge (`src/settings.rs`), directory watcher re-arming (`src/watch.rs`), or OS-level filesystem corruption below the syscall layer.
