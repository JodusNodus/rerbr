//! The edits being made: the file's content with undo and redo, and the operations on it, pure.

use rbr_stage_edits::{
    BuildingAdd, BuildingEdit, Class, Cover, CoverKind, Edits, Fence, Ground, Hedge, Kind, Patch, Prop, Remove,
    TreeAdd, TreeEdit, Trim, Wall,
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

    /// Plants a tree; its item.
    pub fn add_tree_add(&mut self, tree: TreeAdd) -> Item {
        self.checkpoint();
        self.edits.tree_adds.push(tree);
        Item::TreeAdd(self.edits.tree_adds.len() - 1)
    }

    /// Places a ground patch; its item.
    pub fn add_patch(&mut self, polygon: Vec<[f64; 2]>, ground: Ground) -> Item {
        self.checkpoint();
        self.edits.patches.push(Patch { polygon, ground });
        Item::Patch(self.edits.patches.len() - 1)
    }

    /// Places a ground cover area; its item.
    pub fn add_cover(
        &mut self,
        polygon: Vec<[f64; 2]>,
        kind: CoverKind,
        density: f64,
        height: Option<[f64; 2]>,
    ) -> Item {
        self.checkpoint();
        self.edits.covers.push(Cover { polygon, kind, density, height });
        Item::Cover(self.edits.covers.len() - 1)
    }

    /// Places a height trim area; its item.
    pub fn add_trim(
        &mut self,
        polygon: Vec<[f64; 2]>,
        max_height: f64,
        min_height: Option<f64>,
        trimmed: bool,
    ) -> Item {
        self.checkpoint();
        self.edits.trims.push(Trim { polygon, max_height, min_height, trimmed, kind: String::new() });
        Item::Trim(self.edits.trims.len() - 1)
    }

    /// Records `prior` (the edits before a change the panel just made in place, which egui reports only after) for
    /// [`Doc::undo`]. Panel fields snapshot the edits before drawing their widgets and pass the snapshot here on the
    /// first changed frame, so a slider drag is one undo step back to the pre-drag state.
    pub fn checkpoint_prior(&mut self, prior: Edits) {
        self.undo.push(prior);
        self.redo.clear();
        self.revision += 1;
    }

    /// Adds copies of `items` moved by `(de, dn)` map metres in a single undo step; the copies.
    pub fn duplicate_many(&mut self, items: &[Item], (de, dn): (f64, f64)) -> Vec<Item> {
        let items: Vec<Item> = items.iter().copied().filter(|&item| self.has(item)).collect();
        if items.is_empty() {
            return Vec::new();
        }
        self.checkpoint();
        self.duplicate_each(items, (de, dn))
    }

    /// Copies without the checkpoint (the grab's transform checkpoints instead: one undo step).
    pub fn duplicate_unchecked(&mut self, items: &[Item], (de, dn): (f64, f64)) -> Vec<Item> {
        let items: Vec<Item> = items.iter().copied().filter(|&item| self.has(item)).collect();
        self.duplicate_each(items, (de, dn))
    }

    /// The copies, checkpointed by the caller.
    fn duplicate_each(&mut self, items: Vec<Item>, (de, dn): (f64, f64)) -> Vec<Item> {
        let mut copies = Vec::new();
        for item in items {
            copies.extend(self.duplicate_one(item, (de, dn)));
        }
        copies
    }

    /// The copy without the checkpoint ([`Doc::duplicate_many`] checkpoints once for all of them).
    fn duplicate_one(&mut self, item: Item, (de, dn): (f64, f64)) -> Option<Item> {
        let by = (de, dn);
        macro_rules! copy {
            ($list:ident, $variant:path) => {{
                let entry = self
                    .edits
                    .$list
                    .get(match item {
                        $variant(i) => i,
                        _ => unreachable!(),
                    })?
                    .clone();
                self.edits.$list.push(entry);
                let item = $variant(self.edits.$list.len() - 1);
                self.shift(item, by);
                Some(item)
            }};
        }
        match item {
            Item::Building(_) => copy!(building_edits, Item::Building),
            Item::BuildingAdd(_) => copy!(building_adds, Item::BuildingAdd),
            Item::Tree(_) => copy!(tree_edits, Item::Tree),
            Item::TreeAdd(_) => copy!(tree_adds, Item::TreeAdd),
            Item::Hedge(_) => copy!(hedges, Item::Hedge),
            Item::Patch(_) => copy!(patches, Item::Patch),
            Item::Cover(_) => copy!(covers, Item::Cover),
            Item::Trim(_) => copy!(trims, Item::Trim),
            Item::Fence(_) => copy!(fences, Item::Fence),
            Item::Wall(_) => copy!(walls, Item::Wall),
            Item::Prop(i) => {
                let mut prop = self.edits.props.get(i)?.clone();
                (prop.e, prop.n) = (prop.e + de, prop.n + dn);
                self.edits.props.push(prop);
                Some(Item::Prop(self.edits.props.len() - 1))
            }
            Item::Remove(i) => {
                let mut disc = self.edits.remove.get(i)?.clone();
                (disc.e, disc.n) = (disc.e + de, disc.n + dn);
                self.edits.remove.push(disc);
                Some(Item::Remove(self.edits.remove.len() - 1))
            }
        }
    }

    /// The polygon points of a patch, a cover or a trim, if `item` is one.
    pub fn polygon(&self, item: Item) -> Option<&[[f64; 2]]> {
        match item {
            Item::Patch(i) => self.edits.patches.get(i).map(|p| p.polygon.as_slice()),
            Item::Cover(i) => self.edits.covers.get(i).map(|c| c.polygon.as_slice()),
            Item::Trim(i) => self.edits.trims.get(i).map(|t| t.polygon.as_slice()),
            _ => None,
        }
    }

    /// Moves one vertex of a patch, a cover or a trim to the map position (e, n), without a checkpoint (a drag's later moves).
    pub fn move_vertex(&mut self, item: Item, vertex: usize, e: f64, n: f64) {
        let points = match item {
            Item::Patch(i) => self.edits.patches.get_mut(i).map(|p| &mut p.polygon),
            Item::Cover(i) => self.edits.covers.get_mut(i).map(|c| &mut c.polygon),
            Item::Trim(i) => self.edits.trims.get_mut(i).map(|t| &mut t.polygon),
            _ => None,
        };
        if let Some(p) = points.and_then(|points| points.get_mut(vertex)) {
            *p = [e, n];
        }
        self.revision += 1;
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
        self.revision += 1;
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

    /// Turns a prop or a building by `degrees` (the rest have no heading; a building override without a `yaw` starts at 0).
    pub fn turn(&mut self, item: Item, degrees: f64) {
        let ok = match item {
            Item::Prop(i) => i < self.edits.props.len(),
            Item::BuildingAdd(i) => i < self.edits.building_adds.len(),
            Item::Building(i) => i < self.edits.building_edits.len(),
            _ => false,
        };
        if !ok {
            return;
        }
        self.checkpoint();
        let turned = |yaw: f64| (yaw + degrees).rem_euclid(360.0);
        match item {
            Item::Prop(i) => self.edits.props[i].yaw = turned(self.edits.props[i].yaw),
            Item::BuildingAdd(i) => self.edits.building_adds[i].yaw = turned(self.edits.building_adds[i].yaw),
            Item::Building(i) => {
                let b = &mut self.edits.building_edits[i];
                b.yaw = Some(turned(b.yaw.unwrap_or(0.)));
            }
            _ => {}
        }
    }

    /// Deletes every one of `items` in a single undo step (each list's indices descending, so none
    /// shift under the rest).
    pub fn delete_many(&mut self, items: &[Item]) {
        let mut items = items.to_vec();
        if items.is_empty() {
            return;
        }
        self.checkpoint();
        items.sort_by_key(|item| (item.address().0, std::cmp::Reverse(item.address().1)));
        for item in items {
            match item {
                Item::Prop(i) if i < self.edits.props.len() => _ = self.edits.props.remove(i),
                Item::Remove(i) if i < self.edits.remove.len() => _ = self.edits.remove.remove(i),
                Item::Building(i) if i < self.edits.building_edits.len() => {
                    _ = self.edits.building_edits.remove(i);
                }
                Item::BuildingAdd(i) if i < self.edits.building_adds.len() => {
                    _ = self.edits.building_adds.remove(i);
                }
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

    /// Every item, props first.
    pub fn items(&self) -> impl Iterator<Item = Item> {
        let e = &self.edits;
        (0..e.props.len())
            .map(Item::Prop)
            .chain((0..e.remove.len()).map(Item::Remove))
            .chain((0..e.building_edits.len()).map(Item::Building))
            .chain((0..e.building_adds.len()).map(Item::BuildingAdd))
            .chain((0..e.tree_edits.len()).map(Item::Tree))
            .chain((0..e.tree_adds.len()).map(Item::TreeAdd))
            .chain((0..e.hedges.len()).map(Item::Hedge))
            .chain((0..e.patches.len()).map(Item::Patch))
            .chain((0..e.covers.len()).map(Item::Cover))
            .chain((0..e.trims.len()).map(Item::Trim))
            .chain((0..e.fences.len()).map(Item::Fence))
            .chain((0..e.walls.len()).map(Item::Wall))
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
        Class::Fences => "fences",
        Class::Walls => "walls",
        Class::Guardrails => "guardrails",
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
    fn version_2_entries_select_move_copy_delete_and_undo_and_survive_a_save() {
        let edits = Edits::from_json(
            r#"{"version": 2,
            "building_edits": [{"e": 1, "n": 2, "to": [11, 12], "roof": "metal"}],
            "building_adds": [{"e": 5, "n": 5, "yaw": 350}],
            "tree_edits": [{"e": 3, "n": 3, "species": "oak"}],
            "tree_adds": [{"e": 4, "n": 4, "kind": "conifer"}],
            "hedges": [{"line": [[0, 0], [10, 0]], "type": "beech"}],
            "patches": [{"polygon": [[0, 0], [4, 0], [4, 4], [0, 4]], "ground": "lawn"}]}"#,
        )
        .unwrap();
        let mut doc = Doc::new(edits);
        assert_eq!(doc.items().count(), 6);
        doc.checkpoint();
        doc.move_to(Item::Building(0), 2., 3.);
        assert_eq!(doc.edits.building_edits[0].to, Some([12., 13.]));
        doc.move_to(Item::Hedge(0), 100., 50.);
        assert_eq!(doc.edits.hedges[0].line, [[100., 50.], [110., 50.]]);
        doc.move_to(Item::Patch(0), 12., 12.);
        assert_eq!(doc.position(Item::Patch(0)), Some((12., 12.)));
        doc.turn(Item::BuildingAdd(0), 15.);
        assert_eq!(doc.edits.building_adds[0].yaw, 5.);
        doc.turn(Item::Tree(0), 15.);
        let copy = doc.duplicate_many(&[Item::Hedge(0)], (0., 2.)).pop().unwrap();
        assert_eq!((copy, doc.edits.hedges.len(), doc.edits.hedges[1].kind.as_str()), (Item::Hedge(1), 2, "beech"));
        assert_eq!(doc.edits.hedges[1].line[0], [100., 52.]);
        doc.delete(Item::TreeAdd(0));
        doc.delete(Item::Tree(0));
        assert!(!doc.has(Item::Tree(0)) && doc.items().count() == 5);
        // Saved and loaded again, nothing is dropped.
        let back = Edits::from_json(&doc.edits.to_json()).unwrap();
        assert_eq!(back, doc.edits);
        while doc.undo() {}
        assert_eq!(doc.edits.building_edits[0].to, Some([11., 12.]));
        assert_eq!((doc.edits.tree_adds.len(), doc.edits.hedges.len()), (1, 1));
    }

    #[test]
    fn fences_and_walls_select_move_copy_delete_and_undo_and_survive_a_save() {
        let edits = Edits::from_json(
            r#"{"version": 2,
            "fences": [{"line": [[0, 0], [10, 0]], "type": "mesh", "height": 1.8}],
            "walls": [{"line": [[0, 5], [15, 5]], "type": "concrete", "height": 1.8, "thickness": 0.6}],
            "patches": [{"polygon": [[0, 0], [4, 0], [4, 4]], "ground": "dirt"}]}"#,
        )
        .unwrap();
        let mut doc = Doc::new(edits);
        assert_eq!(doc.items().collect::<Vec<_>>(), [Item::Patch(0), Item::Fence(0), Item::Wall(0)]);
        doc.checkpoint();
        doc.move_to(Item::Fence(0), 20., 30.);
        assert_eq!(doc.edits.fences[0].line, [[20., 30.], [30., 30.]]);
        doc.move_to(Item::Wall(0), 1., 1.);
        assert_eq!(doc.position(Item::Wall(0)), Some((1., 1.)));
        let copy = doc.duplicate_many(&[Item::Wall(0)], (0., 3.)).pop().unwrap();
        assert_eq!((copy, doc.edits.walls[1].line[0], doc.edits.walls[1].thickness), (Item::Wall(1), [1., 4.], 0.6));
        let back = Edits::from_json(&doc.edits.to_json()).unwrap();
        assert_eq!(back, doc.edits);
        doc.delete(Item::Fence(0));
        assert!(!doc.has(Item::Fence(0)));
        assert!(doc.undo());
        assert!(doc.has(Item::Fence(0)));
        while doc.undo() {}
        assert_eq!(
            (doc.edits.fences[0].line[0], doc.edits.walls.len(), doc.edits.walls[0].line[0]),
            ([0., 0.], 1, [0., 5.])
        );
    }

    #[test]
    fn covers_add_move_vertex_copy_delete_and_undo_and_survive_a_save() {
        let mut doc = Doc::new(Edits::new("TM_test"));
        let cover = doc.add_cover(vec![[0., 0.], [10., 0.], [10., 10.], [0., 10.]], CoverKind::Bracken, 1., None);
        assert_eq!((cover, doc.edits.covers.len()), (Item::Cover(0), 1));
        assert_eq!(doc.position(cover), Some((5., 5.)));
        assert_eq!(doc.polygon(cover).unwrap().len(), 4);
        // One vertex moves; the rest stay.
        doc.checkpoint();
        doc.move_vertex(cover, 2, 12., 8.);
        assert_eq!(doc.polygon(cover).unwrap()[2], [12., 8.]);
        assert_eq!(doc.polygon(cover).unwrap()[0], [0., 0.]);
        // Whole moves keep the shape.
        doc.move_to(cover, 15., 15.);
        assert_eq!(doc.position(cover), Some((15., 15.)));
        assert_eq!(doc.polygon(cover).unwrap()[2], [21.5, 18.5]);
        // A copy keeps the kind, density and height.
        doc.edits.covers[0].density = 0.5;
        doc.edits.covers[0].height = Some([1., 2.]);
        let copy = doc.duplicate_many(&[cover], (0., 4.)).pop().unwrap();
        assert_eq!(copy, Item::Cover(1));
        assert_eq!(
            (doc.edits.covers[1].kind, doc.edits.covers[1].density, doc.edits.covers[1].height),
            (CoverKind::Bracken, 0.5, Some([1., 2.]))
        );
        assert_eq!(doc.edits.covers[1].polygon[0], [9.5, 14.5]);
        // Saved and loaded again, the cover reads as the track maker writes it.
        let back = Edits::from_json(&doc.edits.to_json()).unwrap();
        assert_eq!(back, doc.edits);
        assert!(back.to_json().contains("\"kind\": \"bracken\""));
        doc.delete(cover);
        // The copy shifts down to index 0.
        assert_eq!(doc.items().collect::<Vec<_>>(), [Item::Cover(0)]);
        assert_eq!(doc.edits.covers[0].density, 0.5);
        while doc.undo() {}
        assert!(doc.edits.covers.is_empty());
    }

    #[test]
    fn trims_add_move_vertex_copy_delete_and_undo_and_survive_a_save() {
        let mut doc = Doc::new(Edits::new("TM_test"));
        let trim = doc.add_trim(vec![[0., 0.], [10., 0.], [10., 10.], [0., 10.]], 1.5, None, false);
        assert_eq!((trim, doc.edits.trims.len()), (Item::Trim(0), 1));
        assert_eq!(doc.position(trim), Some((5., 5.)));
        assert_eq!(doc.polygon(trim).unwrap().len(), 4);
        doc.checkpoint();
        doc.move_vertex(trim, 2, 12., 8.);
        assert_eq!(doc.polygon(trim).unwrap()[2], [12., 8.]);
        doc.move_to(trim, 15., 15.);
        assert_eq!(doc.position(trim), Some((15., 15.)));
        assert_eq!(doc.polygon(trim).unwrap()[2], [21.5, 18.5]);
        doc.edits.trims[0].min_height = Some(1.);
        doc.edits.trims[0].trimmed = true;
        let copy = doc.duplicate_many(&[trim], (0., 4.)).pop().unwrap();
        assert_eq!(copy, Item::Trim(1));
        assert_eq!(
            (doc.edits.trims[1].max_height, doc.edits.trims[1].min_height, doc.edits.trims[1].trimmed),
            (1.5, Some(1.), true)
        );
        let back = Edits::from_json(&doc.edits.to_json()).unwrap();
        assert_eq!(back, doc.edits);
        assert!(back.to_json().contains("\"max_height\": 1.5"));
        doc.delete(trim);
        assert_eq!(doc.items().collect::<Vec<_>>(), [Item::Trim(0)]);
        while doc.undo() {}
        assert!(doc.edits.trims.is_empty());
    }

    #[test]
    fn a_patch_and_a_cover_share_the_polygon_helpers() {
        let mut doc = Doc::new(Edits::new("TM_test"));
        let patch = doc.add_patch(vec![[0., 0.], [4., 0.], [4., 4.]], Ground::Dirt);
        let cover = doc.add_cover(vec![[0., 0.], [4., 0.], [4., 4.]], CoverKind::Scrub, 0.5, Some([1., 2.]));
        assert_eq!(doc.items().collect::<Vec<_>>(), [patch, cover]);
        assert_eq!(doc.polygon(patch).unwrap().len(), 3);
        assert!(doc.polygon(Item::Prop(0)).is_none());
        doc.move_vertex(patch, 9, 1., 1.);
        assert_eq!(doc.polygon(patch).unwrap().len(), 3);
        doc.delete(patch);
        assert_eq!(doc.items().collect::<Vec<_>>(), [Item::Cover(0)]);
    }

    #[test]
    fn panel_fields_undo_to_the_state_before_the_first_change() {
        let mut doc = Doc::new(Edits::new("TM_test"));
        let cover = doc.add_cover(vec![[0., 0.], [4., 0.], [4., 4.]], CoverKind::Bracken, 1., None);
        // The panel snapshots the edits before its widgets, then reports the first changed frame.
        let prior = doc.edits.clone();
        doc.edits.covers[0].density = 0.9;
        doc.checkpoint_prior(prior);
        // The rest of the drag changes in place, without another checkpoint.
        doc.edits.covers[0].density = 0.5;
        doc.revision += 1;
        assert!(doc.undo());
        assert_eq!(doc.position(cover), Some((8. / 3., 4. / 3.)));
        assert_eq!((doc.edits.covers[0].kind, doc.edits.covers[0].density), (CoverKind::Bracken, 1.));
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

#[cfg(test)]
mod batch_tests {
    use super::*;

    #[test]
    fn delete_many_removes_a_batch_in_one_undo_step() {
        let mut doc = Doc::new(Edits::new("TM_test"));
        let a = doc.add_prop(Prop { e: 1.0, n: 2.0, yaw: 0.0, kind: Kind::Marker });
        let b = doc.add_prop(Prop { e: 3.0, n: 4.0, yaw: 0.0, kind: Kind::Marker });
        assert_eq!((a, b), (Item::Prop(0), Item::Prop(1)));
        doc.delete_many(&[a, b]);
        assert!(doc.edits.props.is_empty());
        assert!(doc.undo());
        assert_eq!(doc.edits.props.len(), 2);
        assert!(doc.redo());
        assert!(doc.edits.props.is_empty());
        // Nothing to delete is a no-op (no empty undo step).
        doc.delete_many(&[]);
        assert!(doc.edits.props.is_empty());
    }

    #[test]
    fn duplicate_many_copies_a_batch_in_one_undo_step() {
        let mut doc = Doc::new(Edits::new("TM_test"));
        doc.add_prop(Prop { e: 1.0, n: 2.0, yaw: 0.0, kind: Kind::Marker });
        doc.add_prop(Prop { e: 3.0, n: 4.0, yaw: 0.0, kind: Kind::Marker });
        let copies = doc.duplicate_many(&[Item::Prop(0), Item::Prop(1)], (2.0, 0.0));
        assert_eq!((copies, doc.edits.props.len()), (vec![Item::Prop(2), Item::Prop(3)], 4));
        assert_eq!((doc.edits.props[2].e, doc.edits.props[3].e), (3.0, 5.0));
        assert!(doc.undo());
        assert_eq!(doc.edits.props.len(), 2);
    }
}
