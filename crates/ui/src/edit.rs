//! The show edit: each frame of the control window copies the published show and setup into one
//! `Edit`, every writer of the frame (widgets, keys, mappings, Jam, Autopilot, the phone, the Agent,
//! undo, File) changes that copy, and `App::commit` publishes it in the one order they all rely on:
//! mend, 3D mappings follow, Autopilot's rebase, the undo histories, the unsaved mark, the swap, then
//! a Save asked for during the frame. A writer that puts a whole other show in (undo, the Agent,
//! Open, New, Recover) goes through `App::replace_show`, which carries live state, positions and the
//! tempo over once and tells the commit what came in.

use crate::files::Ask;
use crate::patch::History;
use crate::{App, Workspace, clips};
use engine::Show;
use output::Setup;
use std::sync::Arc;

#[cfg(test)]
mod tests;

/// Why the show was replaced whole (`App::replace_show`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cause {
    /// Undo or redo of Perform's history: what plays is carried over from the show it replaces.
    Undo,
    /// The Agent's Keep or its Undo, with the tempo its state holds: a new one turns Auto off, as a typed one does.
    Agent { bpm: f64 },
    /// Another show came in: what pointed into the old one means nothing, the undo steps start over.
    Load(Load),
}

/// Which show came in, which says whether it is unsaved and which tempo it brings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Load {
    /// Open: the show as its file has it, so not unsaved; with the tempo it was saved with.
    Opened { bpm: Option<f32> },
    /// New show or the welcome show: unsaved until it is saved.
    Fresh,
    /// An autosave: unsaved, still compared with the show last saved; with the tempo it was saved with.
    Recovered { bpm: Option<f32> },
}

/// A Save asked for during the frame, done once the frame's edit is committed, so the file holds
/// the mended show and the frame's setup.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Save {
    Here,
    As,
}

/// One frame's copy of the published show and setup, which every writer of the frame changes.
pub struct Edit {
    pub show: Show,
    pub setup: Setup,
    /// The snapshots it was copied from.
    pub before: (Arc<Show>, Arc<Setup>),
    /// The show as Autopilot left it when it landed something this frame (`Edit::landed`).
    landed: Option<Arc<Show>>,
}

impl Edit {
    /// What Autopilot changed so far this frame is no undo step: the history starts again after it (section 9).
    pub fn landed(&mut self) {
        self.landed = Some(Arc::new(self.show.clone()));
    }

    /// Where the frame's hand edits start from: the show after Autopilot's landing, else the published one.
    pub fn base(&self) -> &Arc<Show> {
        self.landed.as_ref().unwrap_or(&self.before.0)
    }
}

/// What lasts from one edit to the next: the snapshots last published, the show as last saved,
/// Perform's undo steps and the unsaved mark.
pub struct Edits {
    /// The show and setup snapshots this app last put in (or found). The same pointer at the next
    /// frame means nothing else changed them, so the undo histories need not look (`History::unchanged`).
    pub published: (Arc<Show>, Arc<Setup>),
    /// The published show's saved part, once worked out (`saved_part_of`).
    published_saved: Option<Saved>,
    /// The show as last saved or opened; None for a New or welcome show never saved, which stays unsaved.
    saved: Option<Saved>,
    /// The show differs from the one last saved or loaded (the top bar's dot, the question before quitting).
    pub dirty: bool,
    /// The show changed since `dirty` was last worked out: while a drag or typing changes the show,
    /// comparing waits for it to end, so a drag's frames copy and compare no whole show for it.
    pending: bool,
    /// Undo and redo in Perform and the 3D tab, of the show without what plays.
    pub history: History<Saved>,
    /// A show that came in this frame (`App::replace_show`), for the commit.
    loaded: Option<Load>,
    /// A Save asked for this frame.
    save: Option<Save>,
    /// An unsaved-changes question answered with Save first: what it asked waits for the save.
    after_save: Option<Ask>,
    /// That question, answered once the show was saved: done at the start of the next frame's edit.
    pub answer_next: Option<Ask>,
}

impl Edits {
    pub fn new(show: Arc<Show>, setup: Arc<Setup>) -> Edits {
        let saved = Saved::of(&show);
        Edits {
            published: (show, setup),
            published_saved: Some(saved.clone()),
            saved: Some(saved),
            dirty: false,
            pending: false,
            history: Default::default(),
            loaded: None,
            save: None,
            after_save: None,
            answer_next: None,
        }
    }

    /// The saved part of `show`: worked out once for the published snapshot, else anew.
    fn saved_part_of(&mut self, show: &Arc<Show>) -> Saved {
        if Arc::ptr_eq(show, &self.published.0) {
            return self.published_saved.get_or_insert_with(|| Saved::of(show)).clone();
        }
        Saved::of(show)
    }

    /// `saved` is the show as saved now: the unsaved mark goes.
    fn saved(&mut self, saved: Saved) {
        self.saved = Some(saved);
        (self.dirty, self.pending) = (false, false);
    }

    /// Work out the unsaved mark for a frame that ends with `show`, `changed` or not, while `holding`
    /// or not. `after` is `show`'s saved part if the histories worked it out, and is filled in if
    /// this needs it. Compared with the show last saved only when a change has ended, as the JSON
    /// was: an edit and its undo read as saved again. A show never saved stays unsaved until it is.
    fn mark(&mut self, show: &Show, after: &mut Option<Saved>, changed: bool, holding: bool) {
        match self.loaded.take() {
            Some(Load::Opened { .. }) => return self.saved(after.get_or_insert_with(|| Saved::of(show)).clone()),
            Some(Load::Fresh) => {
                (self.saved, self.dirty, self.pending) = (None, true, false);
                return;
            }
            Some(Load::Recovered { .. }) => {
                (self.dirty, self.pending) = (true, false);
                return;
            }
            None => {}
        }
        self.pending |= changed;
        if self.pending && !holding {
            // `Saved` compares by value, so this leans on mend keeping NaN out of the show: one past
            // it would keep the mark on for good (NaN != NaN; the JSON compare wrote both as null)
            self.dirty = self.saved.as_ref().is_none_or(|saved| after.get_or_insert_with(|| Saved::of(show)) != saved);
            self.pending = false;
        } else if changed {
            self.dirty = true; // for now; checked when the drag or typing ends
        }
    }
}

/// A show's saved part (`Show::saved_part`: no live state, as the file has it but for `playing`),
/// shared: Perform's undo steps and the show as last saved. Two are equal without a look when they
/// are one snapshot, else by value, so a history's steps and the unsaved mark copy and compare a
/// whole show only where it changed.
#[derive(Clone, Debug)]
pub struct Saved(Arc<Show>);

impl Saved {
    pub fn of(show: &Show) -> Saved {
        Saved(Arc::new(show.saved_part()))
    }

    pub fn show(&self) -> &Show {
        &self.0
    }
}

impl PartialEq for Saved {
    fn eq(&self, other: &Saved) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0
    }
}

/// Whether the frame changed the show, after `Show::mend` has run on a changed copy: every writer
/// of the frame is mended here, so no NaN (unloadable once saved) or lost pointer is ever published,
/// and columns a Jam pick, a deck switch or the Agent added get their ids before the history keeps
/// the show. An unchanged copy is compared once and left alone, as the published show was mended
/// when it changed.
pub(crate) fn mend_if_changed(show: &mut Show, before: &Show) -> bool {
    if *show == *before {
        return false;
    }
    show.mend();
    *show != *before
}

impl App {
    /// The frame's edit: a copy of the published snapshots. The lock is held only to take a pointer,
    /// so a UI frame never makes the render thread wait; nothing else writes the show, so no edit is lost.
    pub(crate) fn begin_edit(&mut self) -> Edit {
        let before: (Arc<Show>, Arc<Setup>) = (engine::lock(&self.show).clone(), engine::lock(&self.setup).clone());
        let (show, setup) = {
            profiling::scope!("copy show and setup");
            ((*before.0).clone(), (*before.1).clone())
        };
        let mut edit = Edit { show, setup, before, landed: None };
        // a question answered with Save first, now that the show is saved
        if let Some(ask) = self.edits.answer_next.take() {
            self.answer(ask, &mut edit.show);
        }
        edit
    }

    /// Put `new` in place of the frame's show, whole. What points into the deck follows (`replaced`)
    /// or is dropped (`loaded`), the tempo follows, and the commit hears of a show that came in.
    pub(crate) fn replace_show(&mut self, show: &mut Show, new: Show, cause: Cause) {
        let new = if cause == Cause::Undo { new.with_live_from(show) } else { new };
        let old = std::mem::replace(show, new);
        match cause {
            Cause::Undo => self.replaced(&old, show),
            Cause::Agent { bpm } => {
                self.replaced(&old, show);
                let mut tempo = engine::lock(&self.tempo);
                if tempo.bpm != bpm {
                    (tempo.bpm, tempo.auto) = (bpm, false);
                }
            }
            Cause::Load(load) => {
                self.loaded();
                if let Load::Opened { bpm } | Load::Recovered { bpm } = load {
                    self.take_tempo(show, bpm);
                }
                self.edits.loaded = Some(load);
            }
        }
    }

    /// Save the show once the frame's edit is committed.
    pub(crate) fn ask_save(&mut self, save: Save) {
        self.edits.save = Some(save);
    }

    /// Save the show, then do what `ask` asked if the save went through (an unsaved-changes question's Save first).
    pub(crate) fn save_then(&mut self, ask: Ask) {
        self.ask_save(Save::Here);
        self.edits.after_save = Some(ask);
    }

    /// The three undo histories, each given the frame's whole change at its end, after every
    /// edit of the frame (keys, inputs, the Agent, menus, the windows), so any of them is one
    /// undoable step. Recorded inside an editor, an Agent change kept there fell outside it.
    /// `base` is the saved part of `before.0` where it is known (Autopilot's landing); returns
    /// `show`'s saved part where Perform's history needed it.
    fn record_histories(
        &mut self,
        before: &(Arc<Show>, Arc<Setup>),
        base: Option<Saved>,
        show: &Show,
        setup: &Setup,
        patch_was: clips::Slot,
        holding: bool,
    ) -> Option<Saved> {
        // the snapshots this app put in last frame: nothing else changed them, so a frame that
        // changed nothing leaves the histories as they are without comparing whole copies again
        let published = &self.edits.published;
        let in_step = (Arc::ptr_eq(&before.0, &published.0), Arc::ptr_eq(&before.1, &published.1));
        let steps = self.prefs.undo_steps;
        (self.out.history.steps, self.edits.history.steps, self.history.steps) = (steps, steps, steps);
        if setup != &*before.1 || !in_step.1 || !self.out.history.unchanged(holding) {
            self.out.history.record(&before.1, setup, holding);
        }
        // Patch keeps its own history of the patch, so Perform's records only Perform's edits. A
        // look at another workspace keeps Perform's steps; `record` starts over by itself when the
        // show it last saw is not the one it is given, so an edit made elsewhere still ends them.
        // the 3D tab's edits are Perform's steps too: a 3D source is part of the show as a clip is
        let shared = matches!(self.workspace, Workspace::Perform | Workspace::ThreeD);
        // another show came in: no step goes back to the one before it, in Perform or Patch
        if self.edits.loaded.is_some() {
            let after = shared.then(|| Saved::of(show));
            self.edits.history.restart(after.clone());
            self.history.forget();
            return after;
        }
        let mut after = None;
        let changed = show != &*before.0;
        if shared && (changed || !in_step.0 || !self.edits.history.unchanged(holding)) {
            let was = base.unwrap_or_else(|| self.edits.saved_part_of(&before.0));
            // a change of live state only (a clip fired, a fade) leaves the saved part as it was: the
            // same snapshot, so the history and the unsaved mark need not look again
            let now = match changed.then(|| Saved::of(show)) {
                Some(now) if now != was => now,
                _ => was.clone(),
            };
            self.edits.history.record(&was, &now, holding);
            after = Some(now);
        }
        // the patch being edited, as long as it is the same one all frame
        if self.workspace == Workspace::Patch {
            match (crate::patch::patch_in(&before.0, patch_was), crate::patch::patch_in(show, self.patch_at)) {
                (Some(before), Some(after)) if self.patch_at == patch_was => self.history.record(before, after, holding),
                _ => self.history.forget(),
            }
        }
        after
    }

    /// Publish the frame's edit: mend it, let 3D mappings follow, start the undo history after what
    /// Autopilot landed, record the histories, work out the unsaved mark, swap the snapshots in, then
    /// do a Save asked for. `patch_was` is the patch the Patch workspace edited as the frame began;
    /// `holding` while a drag, typing, a controller sweep or a phone's drag goes on (one undo step).
    pub(crate) fn commit(&mut self, edit: Edit, patch_was: clips::Slot, holding: bool) {
        let Edit { mut show, setup, before, landed } = edit;
        let show_changed = mend_if_changed(&mut show, &before.0);
        self.follow_objects(&before.0, &show);
        // another show loaded: its patches are not the ones the mappings followed
        if show_changed && self.edits.loaded.is_none() {
            self.follow_patch_values(&before.0, &show);
            self.follow_modulators(&before.0, &show);
        }
        let setup_changed = setup != *before.1;
        // what Autopilot landed is no undo step: the history goes on from it
        let base = landed.as_ref().map(|landed| {
            let (was, now) = (self.edits.saved_part_of(&before.0), Saved::of(landed));
            self.edits.history.rebase(&was, &now);
            now
        });
        let before = (landed.unwrap_or(before.0), before.1);
        let mut after = self.record_histories(&before, base, &show, &setup, patch_was, holding);
        self.edits.mark(&show, &mut after, show_changed, holding);
        if show_changed {
            *engine::lock(&self.show) = Arc::new(show);
        }
        if setup_changed {
            *engine::lock(&self.setup) = Arc::new(setup);
        }
        let published = (engine::lock(&self.show).clone(), engine::lock(&self.setup).clone());
        // `after` is the saved part of the show just published (or, unchanged, equal to it)
        if after.is_some() || !Arc::ptr_eq(&published.0, &self.edits.published.0) {
            self.edits.published_saved = after;
        }
        self.edits.published = published;
        let (show, setup) = self.edits.published.clone();
        match self.edits.save.take() {
            Some(Save::Here) => self.save_show(&show, &setup),
            Some(Save::As) => self.save_show_as(&show, &setup),
            None => {}
        }
        // Save first's question goes on only once saved (a failed or cancelled save keeps the changes)
        if let Some(ask) = self.edits.after_save.take()
            && !self.edits.dirty
        {
            self.edits.answer_next = Some(ask);
        }
        // the snapshot just published, mended: the writer's thread serializes it, not this frame
        self.autosave_now(show);
    }

    /// The show as just saved: no unsaved mark.
    pub(crate) fn mark_saved(&mut self, show: &Show) {
        let published = self.edits.published.0.clone();
        let saved = if std::ptr::eq(show, &*published) { self.edits.saved_part_of(&published) } else { Saved::of(show) };
        self.edits.saved(saved);
    }
}
