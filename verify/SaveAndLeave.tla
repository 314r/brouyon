---- MODULE SaveAndLeave ----
EXTENDS FiniteSets

(*
  Formal model of Brouyon's save, external-sync, crash-recovery, and leave protocol.

  Code covered:
    - src/kept.rs: SaveState (Kept, Pending, LeaveWarned), changed, saved,
      background_refused, leave_refused, kept, warned, MayLeave
    - src/app.rs: check_editor_changed, flush_inner, may_leave, on_focus,
      sync_with_disk, refresh_open_note, on_close_request
    - src/store.rs: Store::save, Staged::write (.writing -> .swap), keep_stale
*)

VARIABLES
    disk_text,              \* Current contents of the note file on disk
    ext_unseen,             \* Whether another app wrote "ext" that the editor has not loaded
    extra_notes,            \* Set of conflict/backup note contents on disk
    editor_text,            \* Text currently in Brouyon.editor
    seen_text,              \* Brouyon.seen (lags editor_text after un-evented IME edit)
    loaded_text,            \* Brouyon.loaded.text
    save_state,             \* kept::SaveState: "Kept" | "Pending" | "LeaveWarned"
    writing_temp,           \* Interrupted crash temp file: "none" | "partial"
    disk_writable,          \* Whether the notes folder accepts writes
    closed,                 \* Whether CloseResponse::Close was granted
    leave_deferred_for,     \* Exact editor_text warned on a failed explicit leave
    closed_without_warning, \* Violation latch: closed dirty without valid warning
    overwritten_edit        \* Violation latch: focus/sync overwrote unsaved edit

vars == <<
    disk_text, ext_unseen, extra_notes, editor_text, seen_text, loaded_text,
    save_state, writing_temp, disk_writable, closed, leave_deferred_for,
    closed_without_warning, overwritten_edit
>>

Texts == {"v0", "v1", "v2", "ext"}
SaveStates == {"Kept", "Pending", "LeaveWarned"}

Init ==
    /\ disk_text = "v0"
    /\ ext_unseen = FALSE
    /\ extra_notes = {}
    /\ editor_text = "v0"
    /\ seen_text = "v0"
    /\ loaded_text = "v0"
    /\ save_state = "Kept"
    /\ writing_temp = "none"
    /\ disk_writable = TRUE
    /\ closed = FALSE
    /\ leave_deferred_for = "none"
    /\ closed_without_warning = FALSE
    /\ overwritten_edit = FALSE

TypeOK ==
    /\ disk_text \in Texts
    /\ ext_unseen \in BOOLEAN
    /\ extra_notes \subseteq Texts \cup {"partial"}
    /\ editor_text \in Texts
    /\ seen_text \in Texts
    /\ loaded_text \in Texts
    /\ save_state \in SaveStates
    /\ writing_temp \in {"none", "partial"}
    /\ disk_writable \in BOOLEAN
    /\ closed \in BOOLEAN
    /\ leave_deferred_for \in Texts \cup {"none"}
    /\ closed_without_warning \in BOOLEAN
    /\ overwritten_edit \in BOOLEAN

NextText(t) ==
    IF t \in {"v0", "ext"} THEN "v1"
    ELSE "v2"

\* User types normally: updates editor_text, seen_text, and calls SaveState::changed().
UserTypes ==
    /\ ~closed
    /\ editor_text # "v2"
    /\ LET next == NextText(editor_text) IN
       /\ editor_text' = next
       /\ seen_text' = next
       /\ save_state' = "Pending"
       /\ UNCHANGED <<
            disk_text, ext_unseen, extra_notes, loaded_text, writing_temp,
            disk_writable, closed, leave_deferred_for, closed_without_warning,
            overwritten_edit
          >>

\* IME or silent edit mutates editor_text before on_input_change runs.
SilentImeEdit ==
    /\ ~closed
    /\ editor_text # "v2"
    /\ seen_text = editor_text
    /\ editor_text' = NextText(editor_text)
    /\ UNCHANGED <<
        disk_text, ext_unseen, extra_notes, seen_text, loaded_text, save_state,
        writing_temp, disk_writable, closed, leave_deferred_for,
        closed_without_warning, overwritten_edit
       >>

\* Another device or Dropbox modifies the note file on disk.
ExternalEdit ==
    /\ ~closed
    /\ disk_text # "ext"
    /\ disk_text' = "ext"
    /\ ext_unseen' = TRUE
    /\ UNCHANGED <<
        extra_notes, editor_text, seen_text, loaded_text, save_state,
        writing_temp, disk_writable, closed, leave_deferred_for,
        closed_without_warning, overwritten_edit
       >>

\* A prior crashed process left behind a half-written .writing temp file before a save runs.
PriorCrashLeavesPartial ==
    /\ ~closed
    /\ writing_temp = "none"
    /\ save_state = "Pending"
    /\ disk_writable
    /\ writing_temp' = "partial"
    /\ UNCHANGED <<
        disk_text, ext_unseen, extra_notes, editor_text, seen_text, loaded_text,
        save_state, disk_writable, closed, leave_deferred_for,
        closed_without_warning, overwritten_edit
       >>

\* Disk permissions or mount availability flip.
DiskAvailabilityChanges ==
    /\ ~closed
    /\ disk_writable' = ~disk_writable
    /\ UNCHANGED <<
        disk_text, ext_unseen, extra_notes, editor_text, seen_text, loaded_text,
        save_state, writing_temp, closed, leave_deferred_for,
        closed_without_warning, overwritten_edit
       >>

\* Window regains focus (on_focus(true) -> sync_with_disk):
\* Runs check_editor_changed first, then refresh_open_note only if SaveState::kept() is Some.
FocusSync ==
    /\ ~closed
    /\ LET dirty_editor == editor_text # seen_text
           state_after_check == IF dirty_editor THEN "Pending" ELSE save_state
       IN
       /\ save_state' = state_after_check
       /\ IF state_after_check = "Kept" /\ disk_text # loaded_text
          THEN /\ IF editor_text # loaded_text
                  THEN overwritten_edit' = TRUE
                  ELSE UNCHANGED overwritten_edit
               /\ loaded_text' = disk_text
               /\ editor_text' = disk_text
               /\ seen_text' = disk_text
               /\ ext_unseen' = IF disk_text = "ext" THEN FALSE ELSE ext_unseen
          ELSE /\ seen_text' = editor_text
               /\ UNCHANGED <<editor_text, loaded_text, ext_unseen, overwritten_edit>>
       /\ UNCHANGED <<
            disk_text, extra_notes, writing_temp, disk_writable,
            closed, leave_deferred_for, closed_without_warning
          >>

\* Background autosave, focus loss, or idle calls flush_inner(tx, on_leave = FALSE).
BackgroundFlush ==
    /\ ~closed
    /\ LET state0 == IF editor_text # seen_text THEN "Pending" ELSE save_state
       IN
       /\ seen_text' = editor_text
       /\ IF state0 = "Kept" \/ editor_text = loaded_text
          THEN /\ save_state' = "Kept"
               /\ UNCHANGED <<
                    disk_text, ext_unseen, extra_notes, editor_text, loaded_text,
                    writing_temp, disk_writable, closed, leave_deferred_for,
                    closed_without_warning, overwritten_edit
                  >>
          ELSE IF disk_writable
               THEN \* keep_stale discards .writing; Store::save swaps or keeps both on conflict.
                    /\ writing_temp' = "none"
                    /\ IF disk_text = loaded_text \/ disk_text = editor_text
                       THEN /\ disk_text' = editor_text
                            /\ UNCHANGED extra_notes
                       ELSE /\ extra_notes' = extra_notes \cup {editor_text}
                            /\ UNCHANGED disk_text
                    /\ loaded_text' = editor_text
                    /\ save_state' = "Kept"
                    /\ leave_deferred_for' = "none"
                    /\ UNCHANGED <<
                         ext_unseen, editor_text, disk_writable, closed,
                         closed_without_warning, overwritten_edit
                       >>
               ELSE \* Background failure calls background_refused() -> stays Pending, never LeaveWarned.
                    /\ save_state' = "Pending"
                    /\ UNCHANGED <<
                         disk_text, ext_unseen, extra_notes, editor_text,
                         loaded_text, writing_temp, disk_writable, closed,
                         leave_deferred_for, closed_without_warning,
                         overwritten_edit
                       >>

\* User requests close or quit: may_leave runs check_editor_changed, then reads warned(),
\* then calls flush_inner(tx, on_leave = TRUE).
ExplicitCloseRequest ==
    /\ ~closed
    /\ LET state0 == IF editor_text # seen_text THEN "Pending" ELSE save_state
           was_warned == (state0 = "LeaveWarned")
           needs_write == (state0 # "Kept") /\ (editor_text # loaded_text)
       IN
       /\ seen_text' = editor_text
       /\ IF ~needs_write
          THEN /\ save_state' = "Kept"
               /\ closed' = TRUE
               /\ UNCHANGED <<
                    disk_text, ext_unseen, extra_notes, editor_text, loaded_text,
                    writing_temp, disk_writable, leave_deferred_for,
                    closed_without_warning, overwritten_edit
                  >>
          ELSE IF disk_writable
               THEN /\ writing_temp' = "none"
                    /\ IF disk_text = loaded_text \/ disk_text = editor_text
                       THEN /\ disk_text' = editor_text
                            /\ UNCHANGED extra_notes
                       ELSE /\ extra_notes' = extra_notes \cup {editor_text}
                            /\ UNCHANGED disk_text
                    /\ loaded_text' = editor_text
                    /\ save_state' = "Kept"
                    /\ leave_deferred_for' = "none"
                    /\ closed' = TRUE
                    /\ UNCHANGED <<
                         ext_unseen, editor_text, disk_writable,
                         closed_without_warning, overwritten_edit
                       >>
               ELSE \* Save failed during explicit leave.
                    IF was_warned
                    THEN \* Leave anyway because warned() was Some before flush_inner.
                         /\ closed' = TRUE
                         /\ save_state' = "LeaveWarned"
                         /\ closed_without_warning' = (leave_deferred_for # editor_text)
                         /\ UNCHANGED <<
                              disk_text, ext_unseen, extra_notes, editor_text,
                              loaded_text, writing_temp, disk_writable,
                              leave_deferred_for, overwritten_edit
                            >>
                    ELSE \* Defer close, show problem, and arm LeaveWarned via leave_refused().
                         /\ save_state' = "LeaveWarned"
                         /\ leave_deferred_for' = editor_text
                         /\ UNCHANGED <<
                              disk_text, ext_unseen, extra_notes, editor_text,
                              loaded_text, writing_temp, disk_writable, closed,
                              closed_without_warning, overwritten_edit
                            >>

Done ==
    /\ closed
    /\ UNCHANGED vars

Next ==
    \/ UserTypes
    \/ SilentImeEdit
    \/ ExternalEdit
    \/ PriorCrashLeavesPartial
    \/ DiskAvailabilityChanges
    \/ FocusSync
    \/ BackgroundFlush
    \/ ExplicitCloseRequest
    \/ Done

Spec == Init /\ [][Next]_vars

\* Invariants:

NoFirstCloseDataLoss ==
    ~closed_without_warning

NoSilentEditOverwrite ==
    ~overwritten_edit

NoExternalEditLost ==
    ext_unseen => (disk_text = "ext" \/ "ext" \in extra_notes)

NoPartialCrashPromotion ==
    "partial" \notin extra_notes

====
