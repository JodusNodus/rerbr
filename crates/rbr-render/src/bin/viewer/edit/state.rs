//! The edits being made: the file's content with undo and redo, and the operations on it, pure.

use rbr_stage_edits::{
    BuildingAdd, BuildingEdit, Cover, Edits, Fence, Hedge, Patch, Prop, Remove, TreeAdd, TreeEdit, Trim, Wall,
};

/// One edit: an index into the props or the removal discs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Prop(usize),
    Remove(usize),
    /// The version 2 entries (the file's `building_edits`, `building_adds`, `tree_edits`, `tree_adds`, `hedges`, `patches`, `covers`, `trims`, `fences`, `walls`).
    /// The editor shows, selects, moves, copies and deletes them; their fields are the file's to edit.
    Building(usize),
    BuildingAdd(usize),
    Tree(usize),
    TreeAdd(usize),
    Hedge(usize),
    Patch(usize),
    Cover(usize),
    Trim(usize),
    Fence(usize),
    Wall(usize),
}

fn shift(p: &mut [f64; 2], (de, dn): (f64, f64)) {
    (p[0], p[1]) = (p[0] + de, p[1] + dn);
}

impl Item {
    /// The item of `list` at `index` (`props`, `remove`, `building_edits`, `building_adds`, `tree_edits`,
    /// `tree_adds`, `hedges`, `patches`, `covers`, `trims`, `fences`, `walls`).
    pub fn parse(list: &str, index: usize) -> Option<Item> {
        match list {
            "props" => Some(Item::Prop(index)),
            "remove" => Some(Item::Remove(index)),
            "building_edits" => Some(Item::Building(index)),
            "building_adds" => Some(Item::BuildingAdd(index)),
            "tree_edits" => Some(Item::Tree(index)),
            "tree_adds" => Some(Item::TreeAdd(index)),
            "hedges" => Some(Item::Hedge(index)),
            "patches" => Some(Item::Patch(index)),
            "covers" => Some(Item::Cover(index)),
            "trims" => Some(Item::Trim(index)),
            "fences" => Some(Item::Fence(index)),
            "walls" => Some(Item::Wall(index)),
            _ => None,
        }
    }

    /// The item's list and index, as `parse` reads them.
    pub fn address(self) -> (&'static str, usize) {
        match self {
            Item::Prop(i) => ("props", i),
            Item::Remove(i) => ("remove", i),
            Item::Building(i) => ("building_edits", i),
            Item::BuildingAdd(i) => ("building_adds", i),
            Item::Tree(i) => ("tree_edits", i),
            Item::TreeAdd(i) => ("tree_adds", i),
            Item::Hedge(i) => ("hedges", i),
            Item::Patch(i) => ("patches", i),
            Item::Cover(i) => ("covers", i),
            Item::Trim(i) => ("trims", i),
            Item::Fence(i) => ("fences", i),
            Item::Wall(i) => ("walls", i),
        }
    }
}

fn centroid(points: &[[f64; 2]]) -> Option<(f64, f64)> {
    let n = points.len() as f64;
    (n > 0.).then(|| (points.iter().map(|p| p[0]).sum::<f64>() / n, points.iter().map(|p| p[1]).sum::<f64>() / n))
}

/// The map position of `item` in `edits`, without a doc (the modal transforms apply from a snapshot).
pub fn position_of(edits: &Edits, item: Item) -> Option<(f64, f64)> {
    match item {
        Item::Prop(i) => edits.props.get(i).map(|p| (p.e, p.n)),
        Item::Remove(i) => edits.remove.get(i).map(|r| (r.e, r.n)),
        Item::Building(i) => edits.building_edits.get(i).map(|b| (b.e, b.n)),
        Item::BuildingAdd(i) => edits.building_adds.get(i).map(|b| (b.e, b.n)),
        Item::Tree(i) => edits.tree_edits.get(i).map(|t| (t.e, t.n)),
        Item::TreeAdd(i) => edits.tree_adds.get(i).map(|t| (t.e, t.n)),
        Item::Hedge(i) => edits.hedges.get(i).and_then(|h| h.line.first()).map(|p| (p[0], p[1])),
        Item::Patch(i) => edits.patches.get(i).and_then(|p| centroid(&p.polygon)),
        Item::Cover(i) => edits.covers.get(i).and_then(|c| centroid(&c.polygon)),
        Item::Trim(i) => edits.trims.get(i).and_then(|t| centroid(&t.polygon)),
        Item::Fence(i) => edits.fences.get(i).and_then(|h| h.line.first()).map(|p| (p[0], p[1])),
        Item::Wall(i) => edits.walls.get(i).and_then(|h| h.line.first()).map(|p| (p[0], p[1])),
    }
}

/// The edits with the states before and after the last changes (a snapshot each: the file is small).
#[derive(Debug)]
pub struct Doc {
    pub edits: Edits,
    undo: Vec<Edits>,
    redo: Vec<Edits>,
}

impl Doc {
    pub fn new(edits: Edits) -> Doc {
        Doc { edits, undo: Vec::new(), redo: Vec::new() }
    }

    /// Keeps the present state for [`Doc::undo`] before a change (a drag calls it once, at its first move).
    pub fn checkpoint(&mut self) {
        self.undo.push(self.edits.clone());
        self.redo.clear();
    }

    pub fn undo(&mut self) -> bool {
        let Some(before) = self.undo.pop() else { return false };
        self.redo.push(std::mem::replace(&mut self.edits, before));
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(after) = self.redo.pop() else { return false };
        self.undo.push(std::mem::replace(&mut self.edits, after));
        true
    }

    /// Moves `item` to the map position (e, n), without a checkpoint (a drag's later moves). A hedge, a patch, a cover or a
    /// trim moves whole, its first point (a patch's, a cover's or a trim's centre) at the position; a building override's `to`
    /// moves with it.
    pub fn move_to(&mut self, item: Item, e: f64, n: f64) {
        match item {
            Item::Prop(i) => _ = self.edits.props.get_mut(i).map(|p| (p.e, p.n) = (e, n)),
            Item::Remove(i) => _ = self.edits.remove.get_mut(i).map(|r| (r.e, r.n) = (e, n)),
            _ => {
                if let Some((pe, pn)) = self.position(item) {
                    self.shift(item, (e - pe, n - pn));
                }
            }
        }
    }

    /// Moves every coordinate of a version 2 `item` by `(de, dn)`.
    fn shift(&mut self, item: Item, by: (f64, f64)) {
        let at = |e: &mut f64, n: &mut f64| (*e, *n) = (*e + by.0, *n + by.1);
        let edits = &mut self.edits;
        match item {
            Item::Building(i) => {
                if let Some(b) = edits.building_edits.get_mut(i) {
                    at(&mut b.e, &mut b.n);
                    b.to.iter_mut().for_each(|p| shift(p, by));
                }
            }
            Item::BuildingAdd(i) => _ = edits.building_adds.get_mut(i).map(|b| at(&mut b.e, &mut b.n)),
            Item::Tree(i) => {
                if let Some(t) = edits.tree_edits.get_mut(i) {
                    at(&mut t.e, &mut t.n);
                    t.to.iter_mut().for_each(|p| shift(p, by));
                }
            }
            Item::TreeAdd(i) => _ = edits.tree_adds.get_mut(i).map(|t| at(&mut t.e, &mut t.n)),
            Item::Hedge(i) => _ = edits.hedges.get_mut(i).map(|h| h.line.iter_mut().for_each(|p| shift(p, by))),
            Item::Patch(i) => _ = edits.patches.get_mut(i).map(|h| h.polygon.iter_mut().for_each(|p| shift(p, by))),
            Item::Cover(i) => _ = edits.covers.get_mut(i).map(|h| h.polygon.iter_mut().for_each(|p| shift(p, by))),
            Item::Trim(i) => _ = edits.trims.get_mut(i).map(|h| h.polygon.iter_mut().for_each(|p| shift(p, by))),
            Item::Fence(i) => _ = edits.fences.get_mut(i).map(|h| h.line.iter_mut().for_each(|p| shift(p, by))),
            Item::Wall(i) => _ = edits.walls.get_mut(i).map(|h| h.line.iter_mut().for_each(|p| shift(p, by))),
            Item::Prop(_) | Item::Remove(_) => {}
        }
    }

    pub fn delete(&mut self, item: Item) {
        self.checkpoint();
        match item {
            Item::Prop(i) if i < self.edits.props.len() => _ = self.edits.props.remove(i),
            Item::Remove(i) if i < self.edits.remove.len() => _ = self.edits.remove.remove(i),
            Item::Building(i) if i < self.edits.building_edits.len() => _ = self.edits.building_edits.remove(i),
            Item::BuildingAdd(i) if i < self.edits.building_adds.len() => _ = self.edits.building_adds.remove(i),
            Item::Tree(i) if i < self.edits.tree_edits.len() => _ = self.edits.tree_edits.remove(i),
            Item::TreeAdd(i) if i < self.edits.tree_adds.len() => _ = self.edits.tree_adds.remove(i),
            Item::Hedge(i) if i < self.edits.hedges.len() => _ = self.edits.hedges.remove(i),
            Item::Patch(i) if i < self.edits.patches.len() => _ = self.edits.patches.remove(i),
            Item::Cover(i) if i < self.edits.covers.len() => _ = self.edits.covers.remove(i),
            Item::Trim(i) if i < self.edits.trims.len() => _ = self.edits.trims.remove(i),
            Item::Fence(i) if i < self.edits.fences.len() => _ = self.edits.fences.remove(i),
            Item::Wall(i) if i < self.edits.walls.len() => _ = self.edits.walls.remove(i),
            _ => {}
        }
    }

    /// The map position of `item`.
    pub fn position(&self, item: Item) -> Option<(f64, f64)> {
        position_of(&self.edits, item)
    }

    /// Whether `item` is still there (after an undo or a delete).
    pub fn has(&self, item: Item) -> bool {
        self.position(item).is_some()
    }

    /// Places the JSON entry of `list` (`props`, `remove`, `building_edits`, `building_adds`, `tree_edits`,
    /// `tree_adds`, `hedges`, `patches`, `covers`, `trims`, `fences`, `walls`); the serve `edit` command's `add`.
    /// Polygons need three corners at least, lines two points at least.
    pub fn add_json(&mut self, list: &str, value: &serde_json::Value) -> Result<Item, String> {
        let mut entry = |v: &serde_json::Value| {
            let bad = |what: &str| format!("edit add {list}: {what}");
            match list {
                "props" => serde_json::from_value::<Prop>(v.clone()).map_err(|e| bad(&e.to_string())).map(|p| {
                    self.checkpoint();
                    self.edits.props.push(p);
                    Item::Prop(self.edits.props.len() - 1)
                }),
                "remove" => serde_json::from_value::<Remove>(v.clone()).map_err(|e| bad(&e.to_string())).map(|r| {
                    self.checkpoint();
                    self.edits.remove.push(r);
                    Item::Remove(self.edits.remove.len() - 1)
                }),
                "building_edits" => serde_json::from_value::<BuildingEdit>(v.clone())
                    .map_err(|e| bad(&e.to_string()))
                    .map(|b| {
                        self.checkpoint();
                        self.edits.building_edits.push(b);
                        Item::Building(self.edits.building_edits.len() - 1)
                    }),
                "building_adds" => serde_json::from_value::<BuildingAdd>(v.clone())
                    .map_err(|e| bad(&e.to_string()))
                    .map(|b| {
                        self.checkpoint();
                        self.edits.building_adds.push(b);
                        Item::BuildingAdd(self.edits.building_adds.len() - 1)
                    }),
                "tree_edits" => serde_json::from_value::<TreeEdit>(v.clone())
                    .map_err(|e| bad(&e.to_string()))
                    .map(|t| {
                        self.checkpoint();
                        self.edits.tree_edits.push(t);
                        Item::Tree(self.edits.tree_edits.len() - 1)
                    }),
                "tree_adds" => serde_json::from_value::<TreeAdd>(v.clone()).map_err(|e| bad(&e.to_string())).map(|t| {
                    self.checkpoint();
                    self.edits.tree_adds.push(t);
                    Item::TreeAdd(self.edits.tree_adds.len() - 1)
                }),
                "hedges" => serde_json::from_value::<Hedge>(v.clone()).map_err(|e| bad(&e.to_string())).and_then(|h| {
                    if h.line.len() < 2 {
                        return Err(bad("a hedge needs a line of two points or more"));
                    }
                    self.checkpoint();
                    self.edits.hedges.push(h);
                    Ok(Item::Hedge(self.edits.hedges.len() - 1))
                }),
                "patches" => serde_json::from_value::<Patch>(v.clone()).map_err(|e| bad(&e.to_string())).and_then(|p| {
                    if p.polygon.len() < 3 {
                        return Err(bad("a patch needs three corners or more"));
                    }
                    self.checkpoint();
                    self.edits.patches.push(p);
                    Ok(Item::Patch(self.edits.patches.len() - 1))
                }),
                "covers" => serde_json::from_value::<Cover>(v.clone()).map_err(|e| bad(&e.to_string())).and_then(|c| {
                    if c.polygon.len() < 3 {
                        return Err(bad("a cover needs three corners or more"));
                    }
                    self.checkpoint();
                    self.edits.covers.push(c);
                    Ok(Item::Cover(self.edits.covers.len() - 1))
                }),
                "trims" => serde_json::from_value::<Trim>(v.clone()).map_err(|e| bad(&e.to_string())).and_then(|t| {
                    if t.polygon.len() < 3 {
                        return Err(bad("a trim needs three corners or more"));
                    }
                    self.checkpoint();
                    self.edits.trims.push(t);
                    Ok(Item::Trim(self.edits.trims.len() - 1))
                }),
                "fences" => serde_json::from_value::<Fence>(v.clone()).map_err(|e| bad(&e.to_string())).and_then(|f| {
                    if f.line.len() < 2 {
                        return Err(bad("a fence needs a line of two points or more"));
                    }
                    self.checkpoint();
                    self.edits.fences.push(f);
                    Ok(Item::Fence(self.edits.fences.len() - 1))
                }),
                "walls" => serde_json::from_value::<Wall>(v.clone()).map_err(|e| bad(&e.to_string())).and_then(|w| {
                    if w.line.len() < 2 {
                        return Err(bad("a wall needs a line of two points or more"));
                    }
                    self.checkpoint();
                    self.edits.walls.push(w);
                    Ok(Item::Wall(self.edits.walls.len() - 1))
                }),
                _ => Err(format!("edit add: no list {list:?} (props, remove, building_edits, building_adds, tree_edits, tree_adds, hedges, patches, covers, trims, fences, walls)")),
            }
        };
        entry(value)
    }

    /// Replaces `item`'s entry with the JSON one (the serve `edit` command's `set`); the whole entry, as written.
    pub fn set_json(&mut self, item: Item, value: &serde_json::Value) -> Result<(), String> {
        let bad = |e: serde_json::Error| format!("edit set: {e}");
        macro_rules! set {
            ($list:ident, $type:ty, $variant:pat) => {
                if matches!(item, $variant) {
                    let entry: $type = serde_json::from_value(value.clone()).map_err(bad)?;
                    self.checkpoint();
                    let i = match item {
                        Item::Prop(i) => i,
                        Item::Remove(i) => i,
                        Item::Building(i) => i,
                        Item::BuildingAdd(i) => i,
                        Item::Tree(i) => i,
                        Item::TreeAdd(i) => i,
                        Item::Hedge(i) => i,
                        Item::Patch(i) => i,
                        Item::Cover(i) => i,
                        Item::Trim(i) => i,
                        Item::Fence(i) => i,
                        Item::Wall(i) => i,
                    };
                    self.edits.$list[i] = entry;
                    return Ok(());
                }
            };
        }
        set!(props, Prop, Item::Prop(_));
        set!(remove, Remove, Item::Remove(_));
        set!(building_edits, BuildingEdit, Item::Building(_));
        set!(building_adds, BuildingAdd, Item::BuildingAdd(_));
        set!(tree_edits, TreeEdit, Item::Tree(_));
        set!(tree_adds, TreeAdd, Item::TreeAdd(_));
        set!(hedges, Hedge, Item::Hedge(_));
        set!(patches, Patch, Item::Patch(_));
        set!(covers, Cover, Item::Cover(_));
        set!(trims, Trim, Item::Trim(_));
        set!(fences, Fence, Item::Fence(_));
        set!(walls, Wall, Item::Wall(_));
        Err("edit set: nothing there (an undo or a delete took it)".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn prop(doc: &mut Doc, e: f64) -> Item {
        doc.add_json("props", &json!({"kind": "marker", "e": e, "n": 2.0, "yaw": 0.0})).unwrap()
    }

    #[test]
    fn moves_and_deletes() {
        let mut doc = Doc::new(Edits::new("TM_test"));
        let a = prop(&mut doc, 1.0);
        let b = doc.add_json("remove", &json!({"e": 5., "n": 6., "r": 3., "what": ["trees"]})).unwrap();
        assert_eq!((a, b), (Item::Prop(0), Item::Remove(0)));
        doc.move_to(a, 10.0, 20.0);
        doc.move_to(b, 7.0, 8.0);
        assert_eq!((doc.position(a), doc.position(b)), (Some((10.0, 20.0)), Some((7.0, 8.0))));
        doc.delete(a);
        assert!(doc.edits.props.is_empty() && doc.edits.remove.len() == 1 && !doc.has(a));
    }

    #[test]
    fn undo_and_redo_walk_the_changes_and_a_new_change_ends_the_redo() {
        let mut doc = Doc::new(Edits::new("TM_test"));
        prop(&mut doc, 1.0);
        prop(&mut doc, 2.0);
        doc.delete(Item::Prop(0));
        assert_eq!(doc.edits.props.len(), 1);
        assert!(doc.undo() && doc.edits.props.len() == 2);
        assert!(doc.undo() && doc.edits.props.len() == 1);
        assert!(doc.redo() && doc.edits.props.len() == 2);
        prop(&mut doc, 3.0);
        assert!(!doc.redo() && doc.edits.props.len() == 3);
        while doc.undo() {}
        assert!(doc.edits.props.is_empty());
        while doc.redo() {}
        assert_eq!(doc.edits.props.iter().map(|p| p.e).collect::<Vec<_>>(), [1.0, 2.0, 3.0]);
    }

    #[test]
    fn version_2_entries_move_whole_and_delete_and_undo_and_survive_a_save() {
        let edits = Edits::from_json(
            r#"{"version": 2,
            "building_edits": [{"e": 1, "n": 2, "to": [11, 12], "roof": "metal"}],
            "tree_edits": [{"e": 3, "n": 3, "species": "oak"}],
            "hedges": [{"line": [[0, 0], [10, 0]], "type": "beech"}],
            "patches": [{"polygon": [[0, 0], [4, 0], [4, 4], [0, 4]], "ground": "lawn"}]}"#,
        )
        .unwrap();
        let mut doc = Doc::new(edits);
        doc.checkpoint();
        doc.move_to(Item::Building(0), 2., 3.);
        assert_eq!(doc.edits.building_edits[0].to, Some([12., 13.]));
        doc.move_to(Item::Hedge(0), 100., 50.);
        assert_eq!(doc.edits.hedges[0].line, [[100., 50.], [110., 50.]]);
        doc.move_to(Item::Patch(0), 12., 12.);
        assert_eq!(doc.position(Item::Patch(0)), Some((12., 12.)));
        doc.delete(Item::Tree(0));
        assert!(!doc.has(Item::Tree(0)));
        // Saved and loaded again, nothing is dropped.
        let back = Edits::from_json(&doc.edits.to_json()).unwrap();
        assert_eq!(back, doc.edits);
        while doc.undo() {}
        assert_eq!(doc.edits.building_edits[0].to, Some([11., 12.]));
        assert_eq!(doc.edits.tree_edits.len(), 1);
    }

    #[test]
    fn items_parse_from_list_and_index_and_back() {
        assert_eq!(Item::parse("tree_edits", 2), Some(Item::Tree(2)));
        assert_eq!(Item::parse("fences", 0), Some(Item::Fence(0)));
        assert_eq!(Item::parse("bogus", 0), None);
        assert_eq!(Item::Wall(3).address(), ("walls", 3));
    }

    #[test]
    fn json_add_validates_lists_and_shapes_and_set_replaces_whole() {
        let mut doc = Doc::new(Edits::new("TM_test"));
        let disc = serde_json::json!({"e": 10., "n": 20., "r": 5., "what": ["trees"]});
        let item = doc.add_json("remove", &disc).unwrap();
        assert_eq!(item, Item::Remove(0));
        assert!(doc.has(item));
        // Too few corners: no entry.
        assert!(doc.add_json("patches", &serde_json::json!({"polygon": [[0., 0.]], "ground": "dirt"})).is_err());
        assert!(doc.edits.patches.is_empty());
        let edit = serde_json::json!({"e": 1., "n": 2., "remove": true});
        let item = doc.add_json("tree_edits", &edit).unwrap();
        assert_eq!(doc.edits.tree_edits[0].remove, true);
        doc.set_json(item, &serde_json::json!({"e": 3., "n": 4.})).unwrap();
        assert_eq!((doc.edits.tree_edits[0].e, doc.edits.tree_edits[0].n), (3., 4.));
        assert!(!doc.edits.tree_edits[0].remove);
        assert!(doc.undo() && doc.edits.tree_edits[0].remove);
        // Unknown lists and bad entries fail without touching the doc.
        assert!(doc.add_json("bogus", &disc).is_err());
        assert!(doc.set_json(Item::Prop(9), &disc).is_err());
    }
}
