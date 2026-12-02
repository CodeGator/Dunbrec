//! The open schematic, its file path, and undo/redo history.
//!
//! Undo works by snapshots: before each user action the whole schematic is
//! copied onto the undo stack. Schematics are small, so this is cheap, and it
//! cannot get out of step with the data the way per-operation undo can.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use dunbrec_core::{Schematic, SourceLanguage};

/// Most snapshots kept for undo.
const UNDO_LIMIT: usize = 200;

/// A generation number no document has used before. Generations are unique
/// across documents, so a cache keyed on one can never mistake a newly opened
/// document for the one it replaced.
fn next_generation() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

pub(crate) struct Document {
    schematic: Schematic,
    path: Option<PathBuf>,
    /// Snapshots and the state id each one had.
    undo: Vec<(Schematic, u64)>,
    redo: Vec<(Schematic, u64)>,
    /// Id of the current state; changes with every checkpoint, undo, redo.
    state_id: u64,
    next_state_id: u64,
    saved_state_id: u64,
    /// Renewed on every mutable access, so caches can tell when to rebuild.
    generation: u64,
}

impl Default for Document {
    fn default() -> Self {
        Self::new(Schematic::new(), None)
    }
}

impl Document {
    pub(crate) fn new(schematic: Schematic, path: Option<PathBuf>) -> Self {
        Self {
            schematic,
            path,
            undo: Vec::new(),
            redo: Vec::new(),
            state_id: 0,
            next_state_id: 1,
            saved_state_id: 0,
            generation: next_generation(),
        }
    }

    pub(crate) fn schematic(&self) -> &Schematic {
        &self.schematic
    }

    /// Mutable access without an undo checkpoint (for continuous edits such
    /// as dragging, after a [`checkpoint`](Self::checkpoint) at the start).
    pub(crate) fn schematic_mut(&mut self) -> &mut Schematic {
        self.generation = next_generation();
        &mut self.schematic
    }

    /// Mutable access to go on with a change that has its undo checkpoint
    /// already: more typing, the next step of a drag. If the document was
    /// saved since, this is a new change with a checkpoint of its own, or
    /// it would count as saved when it is not.
    pub(crate) fn continue_edit(&mut self) -> &mut Schematic {
        if !self.is_dirty() {
            self.checkpoint();
        }
        self.schematic_mut()
    }

    /// Another program changed the file of the source `name`: take its text,
    /// here and in every undo and redo state that held the same as now, so
    /// that undoing something else cannot bring the old text back to be saved
    /// over the new. Not an edit: what is unsaved stays as it was.
    pub(crate) fn take_from_disk(&mut self, name: &str, text: &str) {
        let Some(old) = self.schematic.sources.get(name).map(|f| f.text.clone()) else {
            return;
        };
        for (state, _) in self.undo.iter_mut().chain(&mut self.redo) {
            if let Some(file) = state.sources.get_mut(name)
                && file.text == old
            {
                file.text = text.to_string();
            }
        }
        if let Some(file) = self.schematic_mut().sources.get_mut(name) {
            file.text = text.to_string();
        }
    }

    /// The file of the source `old` was renamed: so is the source, here and in
    /// every undo and redo state, so that undoing cannot bring the old name
    /// back to be saved. Not an edit.
    pub(crate) fn rename_source(&mut self, old: &str, new: &str, language: SourceLanguage) {
        let rename = |s: &mut Schematic| {
            if let Some(mut file) = s.sources.remove(old) {
                file.language = language;
                s.sources.insert(new.to_string(), file);
            }
        };
        for (state, _) in self.undo.iter_mut().chain(&mut self.redo) {
            rename(state);
        }
        rename(self.schematic_mut());
    }

    /// Record the current state for undo before a change.
    pub(crate) fn checkpoint(&mut self) {
        self.undo.push((self.schematic.clone(), self.state_id));
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.state_id = self.next_state_id;
        self.next_state_id += 1;
    }

    /// Checkpoint, then apply `f`.
    pub(crate) fn edit<R>(&mut self, f: impl FnOnce(&mut Schematic) -> R) -> R {
        self.checkpoint();
        f(self.schematic_mut())
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub(crate) fn undo(&mut self) -> bool {
        let Some((previous, id)) = self.undo.pop() else {
            return false;
        };
        let current = std::mem::replace(&mut self.schematic, previous);
        self.redo.push((current, self.state_id));
        self.state_id = id;
        self.generation = next_generation();
        true
    }

    pub(crate) fn redo(&mut self) -> bool {
        let Some((next, id)) = self.redo.pop() else {
            return false;
        };
        let current = std::mem::replace(&mut self.schematic, next);
        self.undo.push((current, self.state_id));
        self.state_id = id;
        self.generation = next_generation();
        true
    }

    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }

    pub(crate) fn is_dirty(&self) -> bool {
        self.state_id != self.saved_state_id
    }

    pub(crate) fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Change where the document is saved without touching what counts as
    /// saved (its file was renamed or moved).
    pub(crate) fn set_path(&mut self, path: PathBuf) {
        self.path = Some(path);
    }

    pub(crate) fn mark_saved(&mut self, path: PathBuf) {
        self.path = Some(path);
        self.saved_state_id = self.state_id;
    }

    /// Count the document as having unsaved changes, with nothing to undo:
    /// it differs from its file from the start. Only saving clears this.
    pub(crate) fn mark_unsaved(&mut self) {
        // No state ever has this id.
        self.saved_state_id = u64::MAX;
    }

    /// File name for the window title, e.g. "amp.dbr" or "Untitled".
    pub(crate) fn display_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dunbrec_core::{ComponentKind, Point};

    #[test]
    fn text_taken_from_the_disk_replaces_only_what_it_changed() {
        use dunbrec_core::{SourceFile, SourceLanguage};
        let set = |doc: &mut Document, text: &str| {
            doc.edit(|s| {
                s.sources.insert(
                    "a.asm".into(),
                    SourceFile {
                        language: SourceLanguage::Asm,
                        text: text.into(),
                    },
                );
            });
        };
        let text = |doc: &Document| doc.schematic().sources["a.asm"].text.clone();
        let mut doc = Document::default();
        set(&mut doc, "typed earlier");
        set(&mut doc, "current");
        add_resistor(&mut doc);
        doc.mark_saved("a.dbr".into());
        doc.take_from_disk("a.asm", "theirs");
        assert_eq!(text(&doc), "theirs");
        assert!(!doc.is_dirty(), "not an edit");
        assert!(doc.undo());
        assert_eq!(text(&doc), "theirs", "that step did not touch the file");
        assert!(doc.undo());
        assert_eq!(text(&doc), "typed earlier", "that one did");
        doc.take_from_disk("gone.asm", "x");
        assert!(!doc.schematic().sources.contains_key("gone.asm"));
    }

    #[test]
    fn a_change_carried_on_past_a_save_is_unsaved() {
        let mut doc = Document::default();
        add_resistor(&mut doc);
        // Carrying on before any save adds no undo step.
        doc.continue_edit()
            .add_wire(Point::new(0, 0), Point::new(1, 0));
        assert!(doc.is_dirty());
        doc.mark_saved("a.dbr".into());
        let saved = doc.schematic().clone();
        doc.continue_edit()
            .add_wire(Point::new(2, 0), Point::new(3, 0));
        assert!(doc.is_dirty());
        doc.continue_edit()
            .add_wire(Point::new(4, 0), Point::new(5, 0));
        // One step takes back all since the save.
        assert!(doc.undo());
        assert_eq!(doc.schematic(), &saved);
        assert!(!doc.is_dirty());
    }

    fn add_resistor(doc: &mut Document) {
        doc.edit(|s| {
            s.add_component(
                ComponentKind::Resistor { resistance: 1e3 },
                Point::default(),
            )
        });
    }

    #[test]
    fn undo_redo_round_trip() {
        let mut doc = Document::default();
        assert!(!doc.is_dirty());
        add_resistor(&mut doc);
        add_resistor(&mut doc);
        assert_eq!(doc.schematic().components.len(), 2);
        assert!(doc.is_dirty());

        assert!(doc.undo());
        assert_eq!(doc.schematic().components.len(), 1);
        assert!(doc.undo());
        assert_eq!(doc.schematic().components.len(), 0);
        assert!(!doc.is_dirty(), "back at the saved state");
        assert!(!doc.undo());

        assert!(doc.redo());
        assert!(doc.redo());
        assert_eq!(doc.schematic().components.len(), 2);
        assert!(!doc.redo());
    }

    #[test]
    fn new_edit_clears_redo() {
        let mut doc = Document::default();
        add_resistor(&mut doc);
        doc.undo();
        assert!(doc.can_redo());
        add_resistor(&mut doc);
        assert!(!doc.can_redo());
    }

    #[test]
    fn dirty_tracking_follows_saved_state() {
        let mut doc = Document::default();
        add_resistor(&mut doc);
        doc.mark_saved(PathBuf::from("x.dbr"));
        assert!(!doc.is_dirty());
        add_resistor(&mut doc);
        assert!(doc.is_dirty());
        doc.undo();
        assert!(!doc.is_dirty());
        doc.undo();
        assert!(doc.is_dirty());
        assert_eq!(doc.display_name(), "x.dbr");
    }

    #[test]
    fn generation_changes_on_every_mutation() {
        let mut doc = Document::default();
        let g0 = doc.generation();
        doc.schematic_mut();
        let g1 = doc.generation();
        add_resistor(&mut doc);
        let g2 = doc.generation();
        doc.undo();
        assert!(g0 < g1 && g1 < g2 && g2 < doc.generation());
    }

    #[test]
    fn new_documents_never_reuse_a_generation() {
        // Caches keyed on the generation must rebuild when a document is
        // replaced, e.g. opening an example over an untouched empty schematic.
        let a = Document::default();
        let b = Document::default();
        assert_ne!(a.generation(), b.generation());
    }
}
