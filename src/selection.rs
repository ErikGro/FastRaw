use std::collections::BTreeSet;

/// Which items of a list are selected, by index.
#[derive(Debug, Default)]
pub struct Selection {
    selected: BTreeSet<usize>,
    /// Where a range starts.
    anchor: usize,
    /// The item that was chosen last. The arrow keys start from it.
    current: Option<usize>,
}

impl Selection {
    pub fn contains(&self, index: usize) -> bool {
        self.selected.contains(&index)
    }

    pub fn len(&self) -> usize {
        self.selected.len()
    }

    /// The item that was chosen last, if it is still selected.
    pub fn current(&self) -> Option<usize> {
        self.current.filter(|index| self.contains(*index))
    }

    pub fn select_only(&mut self, index: usize) {
        *self = Self {
            selected: BTreeSet::from([index]),
            anchor: index,
            current: Some(index),
        };
    }

    pub fn toggle(&mut self, index: usize) {
        if !self.selected.remove(&index) {
            self.selected.insert(index);
        }
        self.anchor = index;
        self.current = Some(index);
    }

    /// Selects everything from the anchor to `index`, and nothing else.
    pub fn extend_to(&mut self, index: usize) {
        self.selected = (self.anchor.min(index)..=self.anchor.max(index)).collect();
        self.current = Some(index);
    }

    /// Selects the item that is `offset` after the current one in a list of `count` items. Without
    /// a current item it is the first one, and past the ends nothing changes.
    pub fn move_by(&mut self, offset: isize, count: usize) {
        let target = match self.current {
            Some(current) => current.checked_add_signed(offset),
            None => Some(0),
        };
        if let Some(target) = target.filter(|target| *target < count) {
            self.select_only(target);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Selection;

    fn selected(selection: &Selection) -> Vec<usize> {
        selection.selected.iter().copied().collect()
    }

    #[test]
    fn toggling_adds_and_removes_one_item() {
        let mut selection = Selection::default();
        selection.select_only(1);
        selection.toggle(4);
        assert_eq!(selected(&selection), [1, 4]);
        assert_eq!(selection.current(), Some(4));

        selection.toggle(4);
        assert_eq!(selected(&selection), [1]);
        assert_eq!(selection.current(), None);
    }

    #[test]
    fn a_range_keeps_its_start_when_it_changes() {
        let mut selection = Selection::default();
        selection.select_only(3);
        selection.extend_to(5);
        assert_eq!(selected(&selection), [3, 4, 5]);
        selection.extend_to(1);
        assert_eq!(selected(&selection), [1, 2, 3]);
    }

    #[test]
    fn moving_starts_at_the_first_item_and_stops_at_the_ends() {
        let mut selection = Selection::default();
        selection.move_by(3, 0);
        assert_eq!(selection.len(), 0);

        selection.move_by(3, 5);
        assert_eq!(selected(&selection), [0]);
        selection.move_by(-1, 5);
        assert_eq!(selected(&selection), [0]);
        selection.move_by(3, 5);
        assert_eq!(selected(&selection), [3]);
        selection.move_by(3, 5);
        assert_eq!(selected(&selection), [3]);
    }
}
