//! Generic undo/redo stack mirroring the history behavior of `ImageScaling.tsx`
//! (`MAX_HISTORY = 50`, truncating redo branch on new edits, dropping oldest entries).

use super::model::{HistoryState, ScalingLine};

/// Maximum number of history entries kept (same as `MAX_HISTORY` in the web page).
pub const MAX_HISTORY: usize = 50;

/// Generic undo/redo stack with a current index. Always holds at least one state.
#[derive(Debug, Clone, PartialEq)]
pub struct UndoHistory<T> {
    entries: Vec<T>,
    index: usize,
    max_entries: usize,
}

impl<T> UndoHistory<T> {
    /// Create a history containing only `initial` as the current state.
    pub fn new(initial: T) -> Self {
        Self::with_limit(initial, MAX_HISTORY)
    }

    /// Create a history with a custom maximum number of entries (clamped to at least 1).
    pub fn with_limit(initial: T, max_entries: usize) -> Self {
        Self {
            entries: vec![initial],
            index: 0,
            max_entries: max_entries.max(1),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        // Always false because the initial state is always present; kept for API completeness.
        self.entries.is_empty()
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn max_entries(&self) -> usize {
        self.max_entries
    }

    pub fn entries(&self) -> &[T] {
        &self.entries
    }

    pub fn current(&self) -> &T {
        &self.entries[self.index]
    }

    pub fn can_undo(&self) -> bool {
        self.index > 0
    }

    pub fn can_redo(&self) -> bool {
        self.index < self.entries.len() - 1
    }

    /// Save a new state after the current one, dropping any redo branch and trimming the oldest
    /// entry when the limit is exceeded (same as `saveToHistory`).
    pub fn push(&mut self, state: T) {
        self.entries.truncate(self.index + 1);
        self.entries.push(state);
        if self.entries.len() > self.max_entries {
            self.entries.remove(0);
        }
        self.index = self.entries.len() - 1;
    }

    /// Move back one state and return it, or `None` when already at the oldest entry.
    pub fn undo(&mut self) -> Option<&T> {
        if !self.can_undo() {
            return None;
        }
        self.index -= 1;
        Some(&self.entries[self.index])
    }

    /// Move forward one state and return it, or `None` when already at the newest entry.
    pub fn redo(&mut self) -> Option<&T> {
        if !self.can_redo() {
            return None;
        }
        self.index += 1;
        Some(&self.entries[self.index])
    }

    /// Replace the whole stack with a single initial state (used by Clear image).
    pub fn reset(&mut self, initial: T) {
        self.entries = vec![initial];
        self.index = 0;
    }
}

impl UndoHistory<HistoryState> {
    /// Push a snapshot of the lines and the next measurement line counter
    /// (`saveToHistory(newLines, counter)`).
    pub fn push_lines(&mut self, lines: &[ScalingLine], measure_line_counter: usize) {
        self.push(HistoryState {
            lines: lines.to_vec(),
            measure_line_counter,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image_scaling::geometry::Point;
    use crate::image_scaling::model::{LineType, ReferenceMode};

    fn line(id: &str) -> ScalingLine {
        ScalingLine {
            id: id.into(),
            name: id.into(),
            line_type: LineType::Measure,
            points: vec![Point::new(0.0, 0.0), Point::new(10.0, 0.0)],
            color: "#e74c3c".into(),
            pixel_length: 10.0,
            real_value: None,
            name_label_offset: None,
            pixel_label_offset: None,
            name_label_font_size: None,
            pixel_label_font_size: None,
        }
    }

    #[test]
    fn starts_with_only_the_initial_state() {
        let history = UndoHistory::new(HistoryState::default());
        assert_eq!(history.len(), 1);
        assert_eq!(history.index(), 0);
        assert!(!history.can_undo());
        assert!(!history.can_redo());
        assert_eq!(history.current().lines.len(), 0);
        assert_eq!(history.current().measure_line_counter, 1);
    }

    #[test]
    fn undo_and_redo_roll_back_lines_and_measure_line_counter() {
        let mut history = UndoHistory::new(HistoryState::default());
        history.push_lines(&[line("a")], 2);
        history.push_lines(&[line("a"), line("b")], 3);

        assert_eq!(history.len(), 3);
        assert_eq!(history.index(), 2);
        assert_eq!(history.current().lines.len(), 2);
        assert_eq!(history.current().measure_line_counter, 3);
        assert!(history.can_undo());
        assert!(!history.can_redo());

        let prev = history.undo().unwrap();
        assert_eq!(prev.lines.len(), 1);
        assert_eq!(prev.measure_line_counter, 2);
        assert_eq!(history.index(), 1);
        assert!(history.can_undo());
        assert!(history.can_redo());

        let first = history.undo().unwrap();
        assert_eq!(first.lines.len(), 0);
        assert_eq!(first.measure_line_counter, 1);
        assert_eq!(history.index(), 0);
        assert!(!history.can_undo());
        // Undo at start is a no-op returning None.
        assert_eq!(history.undo(), None);
        assert_eq!(history.index(), 0);

        let next = history.redo().unwrap();
        assert_eq!(next.lines.len(), 1);
        assert_eq!(next.measure_line_counter, 2);
        let latest = history.redo().unwrap();
        assert_eq!(latest.lines.len(), 2);
        assert_eq!(latest.measure_line_counter, 3);
        assert_eq!(history.redo(), None);
        assert_eq!(history.index(), 2);
    }

    #[test]
    fn pushing_after_undo_discards_the_redo_branch() {
        let mut history = UndoHistory::new(0);
        history.push(1);
        history.push(2);
        history.push(3);
        assert_eq!(history.undo(), Some(&2));
        history.push(99);
        assert_eq!(history.entries(), &[0, 1, 2, 99]);
        assert_eq!(history.index(), 3);
        assert!(!history.can_redo());
        assert_eq!(history.undo(), Some(&2));
        assert_eq!(history.redo(), Some(&99));
    }

    #[test]
    fn limits_history_to_50_entries_and_drops_the_oldest() {
        let mut history = UndoHistory::new(0u32);
        for value in 1..=60 {
            history.push(value);
        }
        assert_eq!(history.len(), MAX_HISTORY);
        assert_eq!(history.index(), MAX_HISTORY - 1);
        assert_eq!(*history.current(), 60);
        // Oldest kept entry is 11: 0 plus 1..=60 is 61 states, 11 oldest dropped -> [11..=60].
        assert_eq!(history.entries()[0], 11);
        assert_eq!(history.entries()[MAX_HISTORY - 1], 60);

        // Can undo 49 times, then stops; counter rolls back consistently.
        for _ in 0..49 {
            assert!(history.undo().is_some());
        }
        assert_eq!(*history.current(), 11);
        assert_eq!(history.undo(), None);
        assert_eq!(history.index(), 0);
        assert!(history.can_redo());
        let mut undone = 0;
        while history.redo().is_some() {
            undone += 1;
        }
        assert_eq!(undone, 49);
        assert_eq!(*history.current(), 60);
    }

    #[test]
    fn push_after_undo_near_capacity_trims_and_keeps_index_at_newest() {
        let mut history = UndoHistory::with_limit(0u32, 3);
        history.push(1);
        history.push(2); // [0,1,2]
        assert_eq!(history.undo(), Some(&1)); // index 1
        history.push(9); // truncates 2 -> [0,1,9]
        assert_eq!(history.entries(), &[0, 1, 9]);
        assert_eq!(history.index(), 2);
        history.push(10); // [0,1,9,10] > 3 -> drop 0 -> [1,9,10]
        assert_eq!(history.entries(), &[1, 9, 10]);
        assert_eq!(history.index(), 2);
        assert_eq!(*history.current(), 10);
    }

    #[test]
    fn reset_replaces_history_with_one_entry() {
        let mut history = UndoHistory::new(HistoryState::default());
        history.push_lines(&[line("a")], 2);
        history.reset(HistoryState::default());
        assert_eq!(history.len(), 1);
        assert_eq!(history.index(), 0);
        assert!(!history.can_undo());
        assert!(!history.can_redo());
        // Sanity: line factory still matches ReferenceMode::Scale expectations.
        let _ = ScalingLine::from_drawn("x", false, ReferenceMode::Scale, 1, vec![]);
    }
}
