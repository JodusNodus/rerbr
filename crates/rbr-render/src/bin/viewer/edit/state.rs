//! The edits being made: the file's content with undo and redo, and the operations on it, pure.

use rbr_stage_edits::{Class, Edits, Kind, Prop, Remove};

/// One edit: an index into the props or the removal discs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Prop(usize),
    Remove(usize),
}

/// The degrees Q and E turn by.
pub const TURN: f64 = 15.0;

/// The edits with the states before and after the last changes (a snapshot each: the file is small).
#[derive(Debug)]
pub struct Doc {
    pub edits: Edits,
    undo: Vec<Edits>,
    redo: Vec<Edits>,
    /// Counts every change, undo and redo included, for the autosave.
    pub revision: u64,
}

impl Doc {
    pub fn new(edits: Edits) -> Doc {
        Doc { edits, undo: Vec::new(), redo: Vec::new(), revision: 0 }
    }

    /// Keeps the present state for [`Doc::undo`] before a change (a drag calls it once, at its first move).
    pub fn checkpoint(&mut self) {
        self.undo.push(self.edits.clone());
        self.redo.clear();
        self.revision += 1;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(before) = self.undo.pop() else { return false };
        self.redo.push(std::mem::replace(&mut self.edits, before));
        self.revision += 1;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(after) = self.redo.pop() else { return false };
        self.undo.push(std::mem::replace(&mut self.edits, after));
        self.revision += 1;
        true
    }

    /// Places a prop; its item.
    pub fn add_prop(&mut self, prop: Prop) -> Item {
        self.checkpoint();
        self.edits.props.push(prop);
        Item::Prop(self.edits.props.len() - 1)
    }

    /// Places a removal disc; its item.
    pub fn add_remove(&mut self, remove: Remove) -> Item {
        self.checkpoint();
        self.edits.remove.push(remove);
        Item::Remove(self.edits.remove.len() - 1)
    }

    /// Adds a copy of `item` moved by `(de, dn)` map metres; its item.
    pub fn duplicate(&mut self, item: Item, (de, dn): (f64, f64)) -> Option<Item> {
        match item {
            Item::Prop(i) => {
                let mut prop = self.edits.props.get(i)?.clone();
                (prop.e, prop.n) = (prop.e + de, prop.n + dn);
                Some(self.add_prop(prop))
            }
            Item::Remove(i) => {
                let mut disc = self.edits.remove.get(i)?.clone();
                (disc.e, disc.n) = (disc.e + de, disc.n + dn);
                Some(self.add_remove(disc))
            }
        }
    }

    /// Moves `item` to the map position (e, n), without a checkpoint (a drag's later moves).
    pub fn move_to(&mut self, item: Item, e: f64, n: f64) {
        match item {
            Item::Prop(i) => self.edits.props.get_mut(i).map(|p| (p.e, p.n) = (e, n)),
            Item::Remove(i) => self.edits.remove.get_mut(i).map(|r| (r.e, r.n) = (e, n)),
        };
        self.revision += 1;
    }

    /// Turns a prop by `degrees` (a disc has no heading).
    pub fn turn(&mut self, item: Item, degrees: f64) {
        if let Item::Prop(i) = item {
            if i < self.edits.props.len() {
                self.checkpoint();
                let prop = &mut self.edits.props[i];
                prop.yaw = (prop.yaw + degrees).rem_euclid(360.0);
            }
        }
    }

    pub fn delete(&mut self, item: Item) {
        self.checkpoint();
        match item {
            Item::Prop(i) if i < self.edits.props.len() => _ = self.edits.props.remove(i),
            Item::Remove(i) if i < self.edits.remove.len() => _ = self.edits.remove.remove(i),
            _ => {}
        }
    }

    /// The map position of `item`.
    pub fn position(&self, item: Item) -> Option<(f64, f64)> {
        match item {
            Item::Prop(i) => self.edits.props.get(i).map(|p| (p.e, p.n)),
            Item::Remove(i) => self.edits.remove.get(i).map(|r| (r.e, r.n)),
        }
    }

    /// Whether `item` is still there (after an undo or a delete).
    pub fn has(&self, item: Item) -> bool {
        self.position(item).is_some()
    }

    /// Every item, props first.
    pub fn items(&self) -> impl Iterator<Item = Item> {
        (0..self.edits.props.len()).map(Item::Prop).chain((0..self.edits.remove.len()).map(Item::Remove))
    }
}

/// The words of a prop kind, as the file spells them.
pub fn name(kind: &Kind) -> &'static str {
    match kind {
        Kind::Sign { .. } => "sign",
        Kind::Chevron { .. } => "chevron",
        Kind::Marker => "marker",
        Kind::Lamp => "lamp",
        Kind::Logs { .. } => "logs",
        Kind::Bales { .. } => "bales",
        Kind::Bench => "bench",
        Kind::Bollard => "bollard",
        Kind::PostBox => "post box",
        Kind::WasteBasket => "waste basket",
        Kind::Model { .. } => "model",
    }
}

/// The classes of a removal disc as one short word each.
pub fn classes(what: &[Class]) -> String {
    let word = |c: &Class| match c {
        Class::Trees => "trees",
        Class::Shrubs => "shrubs",
        Class::Grass => "grass",
        Class::Props => "props",
    };
    if what.len() == Class::all().len() {
        return "all".to_owned();
    }
    what.iter().map(word).collect::<Vec<_>>().join("+")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prop(e: f64) -> Prop {
        Prop { e, n: 2.0, yaw: 0.0, kind: Kind::Marker }
    }

    #[test]
    fn adds_moves_turns_and_deletes() {
        let mut doc = Doc::new(Edits::new("TM_test"));
        let a = doc.add_prop(prop(1.0));
        let b = doc.add_remove(Remove { e: 5.0, n: 6.0, r: 3.0, what: Class::all() });
        assert_eq!((a, b), (Item::Prop(0), Item::Remove(0)));
        doc.move_to(a, 10.0, 20.0);
        doc.move_to(b, 7.0, 8.0);
        assert_eq!((doc.position(a), doc.position(b)), (Some((10.0, 20.0)), Some((7.0, 8.0))));
        doc.turn(a, -TURN);
        assert_eq!(doc.edits.props[0].yaw, 345.0);
        doc.turn(b, TURN);
        doc.delete(a);
        assert!(doc.edits.props.is_empty() && doc.edits.remove.len() == 1 && !doc.has(a));
    }

    #[test]
    fn undo_and_redo_walk_the_changes_and_a_new_change_ends_the_redo() {
        let mut doc = Doc::new(Edits::new("TM_test"));
        doc.add_prop(prop(1.0));
        doc.add_prop(prop(2.0));
        doc.delete(Item::Prop(0));
        assert_eq!(doc.edits.props.len(), 1);
        assert!(doc.undo() && doc.edits.props.len() == 2);
        assert!(doc.undo() && doc.edits.props.len() == 1);
        assert!(doc.redo() && doc.edits.props.len() == 2);
        doc.add_prop(prop(3.0));
        assert!(!doc.can_redo() && doc.edits.props.len() == 3);
        while doc.undo() {}
        assert!(doc.edits.props.is_empty() && !doc.can_undo());
        while doc.redo() {}
        assert_eq!(doc.edits.props.iter().map(|p| p.e).collect::<Vec<_>>(), [1.0, 2.0, 3.0]);
    }

    #[test]
    fn a_drag_is_one_undo_step() {
        let mut doc = Doc::new(Edits::new("TM_test"));
        let item = doc.add_prop(prop(1.0));
        doc.checkpoint();
        for e in [2.0, 3.0, 4.0] {
            doc.move_to(item, e, 2.0);
        }
        assert!(doc.undo());
        assert_eq!(doc.position(item), Some((1.0, 2.0)));
    }

    #[test]
    fn every_change_moves_the_revision() {
        let mut doc = Doc::new(Edits::new("TM_test"));
        let before = doc.revision;
        let item = doc.add_prop(prop(1.0));
        assert!(doc.revision > before);
        let before = doc.revision;
        doc.move_to(item, 3.0, 3.0);
        assert!(doc.revision > before);
        let before = doc.revision;
        doc.undo();
        assert!(doc.revision > before);
    }
}
