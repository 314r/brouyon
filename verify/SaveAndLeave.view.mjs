export const title = "Brouyon Save, Sync, and Leave Protocol";

export const state = (v) => {
  if (v.closed) {
    if (v.closed_without_warning) return "Closed (lost unsaved edit)";
    return "Closed safely";
  }
  if (v.overwritten_edit) return "Unsaved edit overwritten";
  if (v.extra_notes.includes("partial")) return "Partial crash file promoted";
  const dirty = v.editor_text !== v.loaded_text;
  if (v.save_state === "LeaveWarned") return "Close deferred (warned)";
  if (v.editor_text !== v.seen_text) return "Unsaved IME edit";
  if (dirty) return "Unsaved edits";
  return "Saved";
};

export const step = (action, from, to) => {
  switch (action) {
    case "UserTypes":
      return "you type";
    case "SilentImeEdit":
      return "IME commits text";
    case "ExternalEdit":
      return "another device edits the file";
    case "PriorCrashLeavesPartial":
      return "prior crash leaves partial temp file";
    case "DiskAvailabilityChanges":
      return to.disk_writable ? "disk becomes writable" : "disk stops accepting writes";
    case "FocusSync":
      return "window regains focus";
    case "BackgroundFlush":
      return to.save_state === "Kept" ? "autosave succeeds" : "autosave fails";
    case "ExplicitCloseRequest":
      if (to.closed && !from.closed && from.save_state === "LeaveWarned") {
        return "you close again after warning";
      }
      if (to.closed) return "you close (saved)";
      return "you close (deferred and warned)";
    case "Done":
      return null;
    default:
      return action;
  }
};

export const group = (v) => {
  if (v.closed_without_warning || v.overwritten_edit || v.extra_notes.includes("partial")) {
    return "broken";
  }
  if (v.closed) return "done";
  if (v.save_state === "LeaveWarned") return "warned";
  return "active";
};

export const colors = {
  active: "blue",
  warned: "orange",
  done: "teal",
  broken: "pink",
};
