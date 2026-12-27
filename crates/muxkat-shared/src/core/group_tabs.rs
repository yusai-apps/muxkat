/// The groups one frame shows as tabs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupTabs<G> {
    groups: Vec<G>,
    current: usize,
}

impl<G> Default for GroupTabs<G> {
    fn default() -> Self {
        Self {
            groups: Vec::new(),
            current: 0,
        }
    }
}

impl<G> GroupTabs<G> {
    pub fn new(groups: Vec<G>, current: usize) -> Self {
        let current = current.min(groups.len().saturating_sub(1));
        Self { groups, current }
    }

    pub fn groups(&self) -> &[G] {
        &self.groups
    }

    pub fn groups_mut(&mut self) -> &mut [G] {
        &mut self.groups
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    pub fn len(&self) -> usize {
        self.groups.len()
    }

    pub fn current_index(&self) -> usize {
        self.current
    }

    pub fn current(&self) -> Option<&G> {
        self.groups.get(self.current)
    }

    pub fn current_mut(&mut self) -> Option<&mut G> {
        self.groups.get_mut(self.current)
    }

    pub fn select(&mut self, index: usize) -> bool {
        let exists = index < self.groups.len();
        if exists {
            self.current = index;
        }
        exists
    }

    /// Adds a group in front of the one at `at` and selects it.
    pub fn insert(&mut self, at: usize, group: G) {
        let at = at.min(self.groups.len());
        self.groups.insert(at, group);
        self.current = at;
    }

    /// Removing the current group selects the one that takes its place, or the last one.
    pub fn remove(&mut self, index: usize) -> Option<G> {
        if index >= self.groups.len() {
            return None;
        }
        let removed = self.groups.remove(index);
        if index < self.current {
            self.current -= 1;
        }
        self.current = self.current.min(self.groups.len().saturating_sub(1));
        Some(removed)
    }

    /// Moves a group to the gap in front of the one at `gap`, counted before the move.
    pub fn move_to_gap(&mut self, from: usize, gap: usize) -> bool {
        let to = if gap > from { gap - 1 } else { gap };
        if from >= self.groups.len() || to >= self.groups.len() || from == to {
            return false;
        }
        let group = self.groups.remove(from);
        self.groups.insert(to, group);
        self.current = match self.current {
            current if current == from => to,
            current if from < current && current <= to => current - 1,
            current if to <= current && current < from => current + 1,
            current => current,
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strip(current: usize) -> GroupTabs<char> {
        GroupTabs::new(vec!['a', 'b', 'c', 'd'], current)
    }

    #[test]
    fn removing_a_group_keeps_the_current_one_or_selects_its_neighbor() {
        for (current, removed, expected) in [
            (1, 0, Some('b')),
            (1, 3, Some('b')),
            (1, 1, Some('c')),
            (3, 3, Some('c')),
        ] {
            let mut strip = strip(current);
            strip.remove(removed);
            assert_eq!(strip.current().copied(), expected);
        }
        let mut last = GroupTabs::new(vec!['a'], 0);
        assert_eq!(last.remove(0), Some('a'));
        assert_eq!(last.current(), None);
        assert_eq!(last.remove(0), None);
    }

    #[test]
    fn dropping_on_a_gap_reorders_and_keeps_the_current_group() {
        for current in 0..4 {
            for from in 0..4 {
                for gap in 0..=4 {
                    let mut strip = strip(current);
                    let selected = strip.current().copied();
                    let moved = strip.groups()[from];
                    let next = strip.groups().get(gap).copied();
                    let changed = strip.move_to_gap(from, gap);
                    assert_eq!(changed, gap != from && gap != from + 1);
                    assert_eq!(strip.current().copied(), selected);
                    if changed {
                        let at = strip.groups().iter().position(|&g| g == moved).unwrap();
                        assert_eq!(strip.groups().get(at + 1).copied(), next);
                    }
                }
            }
        }
    }

    #[test]
    fn an_inserted_group_is_selected() {
        let mut strip = strip(0);
        strip.insert(9, 'z');
        assert_eq!(strip.current(), Some(&'z'));
        assert_eq!(strip.current_index(), 4);
        assert!(!strip.select(5));
        assert_eq!(strip.current(), Some(&'z'));
    }
}
