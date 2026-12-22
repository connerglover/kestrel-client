//! Source transactions shared by the KSS text and visual editors.

use crate::kss::{Diagnostic, MAX_BYTES, parse};
use std::collections::VecDeque;
use std::sync::Arc;

const MAX_UNDO: usize = 100;
const MAX_HISTORY_BYTES: usize = 16 * 1024 * 1024;
// The current draft and its fallback preview must always fit.
const _: () = assert!(2 * MAX_BYTES <= MAX_HISTORY_BYTES);

struct Revision {
    valid: Arc<str>,
    invalid: Option<Box<str>>,
}

impl Revision {
    fn valid(source: &str) -> Self {
        Self {
            valid: source.into(),
            invalid: None,
        }
    }

    fn draft(&self) -> &str {
        self.invalid.as_deref().unwrap_or(&self.valid)
    }
}

/// One document's source history. Each call commits at most one transaction.
/// A visual caller should submit the final value once per drag.
pub struct Editor {
    // Nonempty, with the current revision at cursor and redo entries after it.
    revisions: VecDeque<Revision>,
    cursor: usize,
    truncated: bool,
}

impl Editor {
    /// Require a valid initial preview, independent of any subsequent draft.
    pub fn new(source: &str) -> Result<Self, Diagnostic> {
        parse(source)?;
        Ok(Self {
            revisions: VecDeque::from([Revision::valid(source)]),
            cursor: 0,
            truncated: false,
        })
    }

    /// Exact editable text, including syntax errors.
    pub fn draft(&self) -> &str {
        self.revisions[self.cursor].draft()
    }

    /// Only this source is eligible for preview or persistence.
    pub fn valid(&self) -> &str {
        &self.revisions[self.cursor].valid
    }

    /// Whether the oldest undo steps have been dropped for this document.
    pub fn history_truncated(&self) -> bool {
        self.truncated
    }

    /// Keep invalid drafts for correction, except oversized input, which is
    /// rejected before copying. Unchanged drafts preserve the redo branch.
    pub fn set(&mut self, source: &str) -> Result<(), Diagnostic> {
        let result = parse(source).map(|_| ());
        if source.len() <= MAX_BYTES && source != self.draft() {
            let revision = if result.is_ok() {
                Revision::valid(source)
            } else {
                Revision {
                    valid: Arc::clone(&self.revisions[self.cursor].valid),
                    invalid: Some(source.into()),
                }
            };
            self.push(revision);
        }
        result
    }

    /// A visual change requires a valid draft and a valid result. Neither a
    /// failed edit nor a no-op consumes history or discards pending redo.
    pub fn edit(&mut self, id: &str, property: &str, value: &str) -> Result<(), Diagnostic> {
        // Sheet::edit reparses the candidate and checks the resolved value.
        let edited = parse(self.draft())?.edit(id, property, value)?;
        if edited != self.draft() {
            self.push(Revision::valid(&edited));
        }
        Ok(())
    }

    /// Remove the winning declaration as one undoable edit. An invalid draft
    /// or absent declaration leaves the preview and both history branches intact.
    pub fn unset(&mut self, id: &str, property: &str) -> Result<(), Diagnostic> {
        let edited = parse(self.draft())?.unset(id, property)?;
        self.push(Revision::valid(&edited));
        Ok(())
    }

    fn push(&mut self, revision: Revision) {
        self.revisions.truncate(self.cursor + 1);
        self.revisions.push_back(revision);
        // A run of invalid drafts shares the preceding valid source. If it
        // predates the retained history, count that source exactly once too.
        let mut bytes: usize = self.revisions.iter().map(|r| r.draft().len()).sum();
        while let Some(oldest) = self.revisions.front() {
            let extra = if oldest.invalid.is_some() {
                oldest.valid.len()
            } else {
                0
            };
            if self.revisions.len() <= MAX_UNDO + 1 && bytes + extra <= MAX_HISTORY_BYTES {
                break;
            }
            bytes -= oldest.draft().len();
            self.revisions.pop_front();
            self.truncated = true;
        }
        self.cursor = self.revisions.len() - 1;
    }

    pub fn undo(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        self.cursor -= 1;
        true
    }

    pub fn redo(&mut self) -> bool {
        if self.cursor + 1 == self.revisions.len() {
            return false;
        }
        self.cursor += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGINAL: &str = "/* étoile */\r\n#fps { font-size: 18px; color: #fff; }\r\n";
    const BROKEN: &str = "#fps { font-size:";

    #[test]
    fn restore_draft_and_preview_together() {
        assert!(Editor::new(BROKEN).is_err());
        let mut editor = Editor::new(ORIGINAL).unwrap();
        assert!(!editor.undo());
        assert!(editor.set(BROKEN).is_err());
        assert!(editor.edit("fps", "font-size", "22px").is_err());
        assert_eq!(editor.draft(), BROKEN);
        assert_eq!(editor.valid(), ORIGINAL);
        let fixed = "#fps { font-size: 24px; }";
        editor.set(fixed).unwrap();
        assert_eq!(editor.valid(), fixed);
        assert!(editor.undo());
        assert_eq!(editor.draft(), BROKEN);
        assert_eq!(editor.valid(), ORIGINAL);
        assert!(editor.undo());
        assert_eq!(editor.draft(), ORIGINAL);
        assert!(editor.redo());
        assert_eq!(editor.draft(), BROKEN);
        assert_eq!(editor.valid(), ORIGINAL);
        assert!(editor.redo());
        assert_eq!(editor.draft(), fixed);
        assert!(!editor.redo());
    }

    #[test]
    fn visual_edits_are_atomic_and_preserve_source() {
        let mut editor = Editor::new(ORIGINAL).unwrap();
        editor.edit("fps", "font-size", "20px").unwrap();
        let edited = ORIGINAL.replace("18px", "20px");
        assert_eq!(editor.valid(), edited);
        assert!(editor.undo());
        editor.set(ORIGINAL).unwrap();
        assert!(editor.edit("fps", "font-size", "nope").is_err());
        assert_eq!(editor.draft(), ORIGINAL);
        assert!(editor.redo());
        assert_eq!(editor.draft(), edited);
        assert!(editor.undo());
        assert!(editor.set(BROKEN).is_err());
        assert!(!editor.redo());
    }

    #[test]
    fn unset_reveals_one_predecessor_per_transaction() {
        let original = format!("{ORIGINAL}#fps {{ font-size: 25px; }}\r\n");
        let mut editor = Editor::new(&original).unwrap();
        let size = |e: &Editor| parse(e.valid()).unwrap().style("fps").font_size;
        editor.unset("fps", "font-size").unwrap();
        let first = editor.valid().to_owned();
        assert_eq!(size(&editor), 18.0);
        editor.unset("fps", "font-size").unwrap();
        assert_eq!(size(&editor), 16.0);
        assert!(editor.unset("fps", "font-size").is_err());
        assert!(editor.undo());
        assert_eq!(editor.draft(), first);
        assert!(editor.undo());
        assert_eq!(editor.draft(), original);
        assert!(!editor.undo());
        assert!(editor.redo());
        assert_eq!(editor.valid(), first);
        editor.unset("fps", "color").unwrap();
        assert!(!editor.redo());
        assert!(editor.undo());
        assert_eq!(editor.valid(), first);
    }

    #[test]
    fn failed_unset_preserves_invalid_draft_preview_and_redo() {
        let mut editor = Editor::new(ORIGINAL).unwrap();
        assert!(editor.set(BROKEN).is_err());
        editor.set("#fps { font-size: 30px; }").unwrap();
        assert!(editor.undo());
        assert!(editor.unset("fps", "color").is_err());
        assert_eq!(editor.draft(), BROKEN);
        assert_eq!(editor.valid(), ORIGINAL);
        assert!(editor.undo());
        assert!(editor.unset("fps", "opacity").is_err());
        assert!(editor.redo());
        assert_eq!(editor.draft(), BROKEN);
        assert!(editor.redo());
        assert_eq!(editor.valid(), "#fps { font-size: 30px; }");
    }

    #[test]
    fn oversized_input_does_not_replace_or_fork_a_draft() {
        let mut editor = Editor::new(ORIGINAL).unwrap();
        assert!(editor.set(BROKEN).is_err());
        assert!(editor.undo());
        assert!(editor.set(&" ".repeat(MAX_BYTES + 1)).is_err());
        assert_eq!(editor.draft(), ORIGINAL);
        assert!(editor.redo());
        assert_eq!(editor.draft(), BROKEN);
    }

    #[test]
    fn evict_oldest_undo_steps_without_losing_last_valid_source() {
        let mut editor = Editor::new(ORIGINAL).unwrap();
        for i in 0..=MAX_UNDO {
            assert!(editor.set(&format!("{BROKEN} {i}")).is_err());
        }
        assert!(editor.history_truncated());
        for _ in 0..MAX_UNDO {
            assert!(editor.undo());
        }
        assert!(!editor.undo());
        assert_eq!(editor.draft(), format!("{BROKEN} 0"));
        assert_eq!(editor.valid(), ORIGINAL);
    }

    #[test]
    fn byte_budget_counts_the_preview_even_after_its_revision_is_evicted() {
        let original = " ".repeat(MAX_BYTES);
        let mut editor = Editor::new(&original).unwrap();
        let limit = MAX_HISTORY_BYTES / MAX_BYTES;
        for i in 0..limit {
            let draft = format!("{i} {BROKEN}");
            let padded = format!("{draft}{}", &original[draft.len()..]);
            assert!(editor.set(&padded).is_err());
        }
        assert!(editor.history_truncated());
        assert_eq!(editor.revisions.len(), limit - 1);
        assert_eq!(editor.valid(), original);
    }
}
