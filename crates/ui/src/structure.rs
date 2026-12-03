//! Show structure: adding, moving and deleting layers and columns, layer groups and decks.
//! Every change that renumbers layers or columns returns `Moved`, so the app can carry along
//! what points into the deck by position (mappings, the picked clip, the cue).
//!
//! A group's layers always sit next to each other (the renderer draws a group while consecutive
//! layers name it); every change here keeps it so.
use engine::{Clip, ColumnAuto, Deck, Group, Held, Layer, Show};

/// Where each old layer or column index went; None where it was deleted.
#[derive(Debug, PartialEq)]
pub enum Moved {
    Nothing,
    Layers(Vec<Option<usize>>),
    Columns(Vec<Option<usize>>),
    Decks(Vec<Option<usize>>),
}

impl Moved {
    pub fn layer(&self, old: usize) -> Option<usize> {
        match self {
            Moved::Layers(map) => map.get(old).copied().flatten(),
            _ => Some(old),
        }
    }
    pub fn column(&self, old: usize) -> Option<usize> {
        match self {
            Moved::Columns(map) => map.get(old).copied().flatten(),
            _ => Some(old),
        }
    }
    pub fn deck(&self, old: usize) -> Option<usize> {
        match self {
            Moved::Decks(map) => map.get(old).copied().flatten(),
            _ => Some(old),
        }
    }
}

/// The ids of a show's layers and groups in their order, taken before a change so what pointed
/// at them by position can find them after it.
#[derive(Clone, Debug, PartialEq)]
pub struct Ids {
    pub layers: Vec<u32>,
    pub groups: Vec<u32>,
    /// 0 for a column not numbered yet (`Show::number_columns` runs at the end of each frame).
    pub columns: Vec<u32>,
}

impl Ids {
    pub fn of(show: &Show) -> Ids {
        let mut columns = show.column_ids.clone();
        columns.resize(self::columns(show), 0);
        Ids {
            layers: show.layers.iter().map(|layer| layer.id).collect(),
            groups: show.groups.iter().map(|group| group.id).collect(),
            columns,
        }
    }
}

pub fn columns(show: &Show) -> usize {
    show.layers.iter().map(|layer| layer.clips.len()).max().unwrap_or(0)
}

/// The clip grids of the decks not shown: per layer, its slots.
fn stored(show: &mut Show) -> impl Iterator<Item = &mut Vec<Vec<Option<Clip>>>> {
    let shown = show.deck;
    show.decks.iter_mut().enumerate().filter(move |(index, _)| *index != shown).map(|(_, deck)| &mut deck.clips)
}

/// Put the layers in `order` (old indices, bottom first; one left out is deleted), the other
/// decks' rows with them.
fn reorder(show: &mut Show, order: &[usize]) -> Moved {
    let mut old: Vec<Option<Layer>> = std::mem::take(&mut show.layers).into_iter().map(Some).collect();
    show.layers = order.iter().filter_map(|index| old.get_mut(*index)?.take()).collect();
    for rows in stored(show) {
        let mut old: Vec<Option<Vec<Option<Clip>>>> = std::mem::take(rows).into_iter().map(Some).collect();
        *rows = order.iter().map(|index| old.get_mut(*index).and_then(Option::take).unwrap_or_default()).collect();
    }
    let mut map = vec![None; old.len()];
    for (new, index) in order.iter().enumerate() {
        if let Some(slot) = map.get_mut(*index) {
            *slot = Some(new);
        }
    }
    tidy_groups(show);
    Moved::Layers(map)
}

/// Drop groups no layer is in, and renumber the rest.
fn tidy_groups(show: &mut Show) {
    let used: Vec<bool> = (0..show.groups.len()).map(|group| show.layers.iter().any(|layer| layer.group == Some(group))).collect();
    let renumber: Vec<Option<usize>> = used
        .iter()
        .scan(0, |next, used| {
            Some(used.then(|| {
                *next += 1;
                *next - 1
            }))
        })
        .collect();
    for layer in &mut show.layers {
        layer.group = layer.group.and_then(|group| *renumber.get(group)?);
    }
    let mut index = 0;
    show.groups.retain(|_| {
        index += 1;
        used[index - 1]
    });
}

/// A name of the form "`stem` N" that no item has yet.
fn free_name<'a>(stem: &str, taken: impl Iterator<Item = &'a str> + Clone) -> String {
    (1..).map(|n| format!("{stem} {n}")).find(|name| !taken.clone().any(|taken| taken == name)).expect("some number is free")
}

/// An empty layer inserted at `at`, in `group`. Returns the moves and the new layer's index.
pub fn insert_layer(show: &mut Show, at: usize, group: Option<usize>) -> (Moved, usize) {
    let at = at.min(show.layers.len());
    let name = free_name("Layer", show.layers.iter().map(|layer| layer.name.as_str()));
    let layer = Layer { group, ..show.new_layer(&name, columns(show).max(1)) };
    let mut order: Vec<usize> = (0..show.layers.len()).collect();
    show.layers.push(layer);
    // the other decks get an empty row for it: `reorder` fills rows it does not find
    order.insert(at, order.len());
    (reorder(show, &order), at)
}

/// A new empty layer on top of everything.
pub fn add_layer(show: &mut Show) -> (Moved, usize) {
    insert_layer(show, show.layers.len(), None)
}

/// A copy of layer `index` above it, with its clips in every deck; it does not play.
pub fn duplicate_layer(show: &mut Show, index: usize) -> Option<(Moved, usize)> {
    let mut copy = show.layers.get(index)?.clone();
    (copy.playing, copy.solo, copy.held, copy.name) = (None, false, None, format!("{} copy", copy.name));
    copy.id = Show::fresh_id();
    let copied = show.layers.len();
    show.layers.push(copy);
    for rows in stored(show) {
        let row = rows.get(index).cloned().unwrap_or_default();
        rows.resize(copied, Vec::new());
        rows.push(row);
    }
    let mut order: Vec<usize> = (0..copied).collect();
    order.insert(index + 1, copied);
    Some((reorder(show, &order), index + 1))
}

pub fn delete_layers(show: &mut Show, indices: &[usize]) -> Moved {
    let order: Vec<usize> = (0..show.layers.len()).filter(|i| !indices.contains(i)).collect();
    reorder(show, &order)
}

/// Layer `index` one step up (towards the top of the deck) or down. At its group's edge it first
/// steps out of the group; next to a group it first steps into it.
pub fn move_layer(show: &mut Show, index: usize, up: bool) -> Moved {
    let Some(group) = show.layers.get(index).map(|layer| layer.group) else { return Moved::Nothing };
    let neighbour = if up { index + 1 } else { index.wrapping_sub(1) };
    match show.layers.get(neighbour).map(|layer| layer.group) {
        Some(theirs) if theirs == group => {
            let mut order: Vec<usize> = (0..show.layers.len()).collect();
            order.swap(index, neighbour);
            reorder(show, &order)
        }
        _ if group.is_some() => {
            show.layers[index].group = None;
            tidy_groups(show);
            Moved::Nothing
        }
        Some(theirs) => {
            show.layers[index].group = theirs;
            Moved::Nothing
        }
        None => Moved::Nothing,
    }
}

/// Layer `from` moved to where layer `to` is, joining `to`'s group (a drag of its grip).
pub fn move_layer_to(show: &mut Show, from: usize, to: usize) -> Moved {
    if from == to || from >= show.layers.len() || to >= show.layers.len() {
        return Moved::Nothing;
    }
    show.layers[from].group = show.layers[to].group;
    let mut order: Vec<usize> = (0..show.layers.len()).filter(|i| *i != from).collect();
    let at = order.iter().position(|i| *i == to).expect("to is kept") + usize::from(from < to);
    order.insert(at, from);
    reorder(show, &order)
}

/// Layer `index` and the one below it in one group: a new one, or the group one of them is in.
/// Returns the group.
pub fn group_with_below(show: &mut Show, index: usize) -> Option<usize> {
    if index == 0 || index >= show.layers.len() {
        return None;
    }
    let group = match (show.layers[index].group, show.layers[index - 1].group) {
        (Some(a), Some(b)) => return (a == b).then_some(a),
        (Some(group), None) | (None, Some(group)) => group,
        (None, None) => {
            show.groups.push(Group::new(&free_name("Group", show.groups.iter().map(|group| group.name.as_str()))));
            show.groups.len() - 1
        }
    };
    show.layers[index].group = Some(group);
    show.layers[index - 1].group = Some(group);
    Some(group)
}

/// The `picked` layers in one group (a new one, or the one group some of them are in), gathered
/// next to each other at the topmost picked layer's place, in their order. None when they are in
/// two different groups.
pub fn group_layers(show: &mut Show, picked: &[usize]) -> Option<(Moved, usize)> {
    let picked: Vec<usize> = picked.iter().copied().filter(|index| *index < show.layers.len()).collect();
    let mut groups: Vec<usize> = picked.iter().filter_map(|index| show.layers[*index].group).collect();
    groups.sort_unstable();
    groups.dedup();
    if groups.len() > 1 {
        return None;
    }
    let group = match groups.first() {
        Some(group) => *group,
        None => {
            show.groups.push(Group::new(&free_name("Group", show.groups.iter().map(|group| group.name.as_str()))));
            show.groups.len() - 1
        }
    };
    let gathered: Vec<usize> =
        (0..show.layers.len()).filter(|index| picked.contains(index) || show.layers[*index].group == Some(group)).collect();
    let top = *gathered.last()?;
    for index in &gathered {
        show.layers[*index].group = Some(group);
    }
    // the others keep their order, so other groups stay together: none of them holds a gathered layer
    let mut order: Vec<usize> = (0..show.layers.len()).filter(|index| !gathered.contains(index)).collect();
    let at = order.iter().filter(|index| **index < top).count();
    order.splice(at..at, gathered);
    Some((reorder(show, &order), group))
}

/// Keeps the layers, removes the group and its effects.
pub fn ungroup(show: &mut Show, group: usize) {
    for layer in &mut show.layers {
        if layer.group == Some(group) {
            layer.group = None;
        }
    }
    tidy_groups(show);
}

/// The layers of `group`, bottom first.
pub fn members(show: &Show, group: usize) -> Vec<usize> {
    show.layers.iter().enumerate().filter(|(_, layer)| layer.group == Some(group)).map(|(index, _)| index).collect()
}

/// Layer `index` into `group`, on top of the group's layers.
pub fn move_to_group(show: &mut Show, index: usize, group: usize) -> Moved {
    let Some(&top) = members(show, group).last() else { return Moved::Nothing };
    if index >= show.layers.len() {
        return Moved::Nothing;
    }
    show.layers[index].group = Some(group);
    let mut order: Vec<usize> = (0..show.layers.len()).filter(|i| *i != index).collect();
    let at = order.iter().position(|i| *i == top).map_or(order.len(), |at| at + 1);
    order.insert(at, index);
    reorder(show, &order)
}

/// An empty layer on top of `group`'s layers.
pub fn add_layer_to_group(show: &mut Show, group: usize) -> Option<(Moved, usize)> {
    let top = *members(show, group).last()?;
    Some(insert_layer(show, top + 1, Some(group)))
}

/// Removes the group and every layer in it.
pub fn delete_group(show: &mut Show, group: usize) -> Moved {
    let order: Vec<usize> = (0..show.layers.len()).filter(|i| show.layers[*i].group != Some(group)).collect();
    reorder(show, &order)
}

/// `width` columns, each old one where `map` (old index → new) puts it, in the layers and the
/// other decks; `copy` (old column, new column) fills a new column with a copy of an old one.
fn recolumn(show: &mut Show, width: usize, map: Vec<Option<usize>>, copy: Option<(usize, usize)>) -> Moved {
    // ids go with their columns; a new or copied column gets a new one
    show.number_columns();
    let mut ids = vec![0; width];
    for (old, id) in std::mem::take(&mut show.column_ids).into_iter().enumerate() {
        if let Some(Some(to)) = map.get(old) {
            ids[*to] = id;
        }
    }
    ids.iter_mut().filter(|id| **id == 0).for_each(|id| *id = Show::fresh_id());
    show.column_ids = ids;
    let shuffle = |row: &mut Vec<Option<Clip>>| {
        let mut new = vec![None; width];
        for (old, clip) in std::mem::take(row).into_iter().enumerate() {
            if let Some(Some(to)) = map.get(old) {
                new[*to] = clip;
            }
        }
        if let Some((from, to)) = copy {
            new[to] = map.get(from).copied().flatten().and_then(|from| new[from].clone());
        }
        *row = new;
    };
    for layer in &mut show.layers {
        shuffle(&mut layer.clips);
        layer.playing = layer.playing.and_then(|column| *map.get(column)?);
    }
    for rows in stored(show) {
        rows.iter_mut().filter(|row| !row.is_empty()).for_each(shuffle);
    }
    // Autopilot's Skip and Energy go with their column, in every deck, exactly like the clips
    let shuffle_auto = |autos: &mut Vec<ColumnAuto>| {
        if autos.is_empty() {
            return;
        }
        let mut new = vec![ColumnAuto::default(); width];
        for (old, auto) in std::mem::take(autos).into_iter().enumerate() {
            if let Some(Some(to)) = map.get(old) {
                new[*to] = auto;
            }
        }
        if let Some((from, to)) = copy {
            new[to] = map.get(from).copied().flatten().map(|from| new[from]).unwrap_or_default();
        }
        *autos = new;
    };
    shuffle_auto(&mut show.autopilot);
    let shown = show.deck;
    show.decks.iter_mut().enumerate().filter(|(index, _)| *index != shown).for_each(|(_, deck)| shuffle_auto(&mut deck.autopilot));
    Moved::Columns(map)
}

/// Where something new goes on layer `layer`: its first empty slot, else a column appended at the deck's end
/// (user, 2026-11-24: never one pushed in beside the picked column). Appending moves no column's index, so
/// nothing in `App` that points into the deck has to follow. None without that layer.
pub fn free_slot(show: &mut Show, layer: usize) -> Option<usize> {
    if let Some(empty) = show.layers.get(layer)?.clips.iter().position(Option::is_none) {
        return Some(empty);
    }
    let at = columns(show);
    insert_column(show, at);
    Some(at)
}

/// An empty column at `at`.
pub fn insert_column(show: &mut Show, at: usize) -> Moved {
    let count = columns(show);
    recolumn(show, count + 1, (0..count).map(|c| Some(if c < at { c } else { c + 1 })).collect(), None)
}

/// A copy of column `index` after it.
pub fn duplicate_column(show: &mut Show, index: usize) -> Moved {
    let count = columns(show);
    recolumn(show, count + 1, (0..count).map(|c| Some(if c <= index { c } else { c + 1 })).collect(), Some((index, index + 1)))
}

/// Column `index` gone; there is always one column left.
pub fn delete_column(show: &mut Show, index: usize) -> Moved {
    let count = columns(show);
    if count <= 1 {
        return Moved::Nothing;
    }
    recolumn(
        show,
        count - 1,
        (0..count)
            .map(|c| match c.cmp(&index) {
                std::cmp::Ordering::Less => Some(c),
                std::cmp::Ordering::Equal => None,
                _ => Some(c - 1),
            })
            .collect(),
        None,
    )
}

/// The decks' names; a show without decks has one.
pub fn deck_names(show: &Show) -> Vec<String> {
    if show.decks.is_empty() { vec!["Deck 1".into()] } else { show.decks.iter().map(|deck| deck.name.clone()).collect() }
}

fn ensure_decks(show: &mut Show) {
    if show.decks.is_empty() {
        (show.decks, show.deck) = (vec![Deck { name: "Deck 1".into(), clips: Vec::new(), autopilot: Vec::new() }], 0);
    }
}

/// Show deck `to`: the clips now in the layers go into the deck shown so far, the other deck's
/// into the layers. A clip playing keeps playing (held) until the layer plays or stops another.
pub fn switch_deck(show: &mut Show, to: usize) {
    ensure_decks(show);
    if to == show.deck || to >= show.decks.len() {
        return;
    }
    let rows: Vec<Vec<Option<Clip>>> = show
        .layers
        .iter_mut()
        .map(|layer| {
            // a clip playing comes from the deck shown; one already held keeps its own deck
            if let Some(column) = layer.playing.take() {
                layer.held =
                    layer.clips.get(column).cloned().flatten().map(|clip| Held { deck: show.deck, column, clip }).or(layer.held.take());
            }
            std::mem::take(&mut layer.clips)
        })
        .collect();
    let width = rows.iter().map(Vec::len).chain(show.decks[to].clips.iter().map(Vec::len)).max().unwrap_or(0);
    show.decks[show.deck].clips = rows;
    show.decks[show.deck].autopilot = std::mem::take(&mut show.autopilot);
    show.autopilot = std::mem::take(&mut show.decks[to].autopilot);
    let mut incoming = std::mem::take(&mut show.decks[to].clips).into_iter();
    for layer in &mut show.layers {
        layer.clips = incoming.next().unwrap_or_default();
        layer.clips.resize(width, None);
        // back on the deck a held clip came from: it plays from its slot again, so the slot lights
        let back =
            layer.held.as_ref().is_some_and(|held| held.deck == to && layer.clips.get(held.column) == Some(&Some(held.clip.clone())));
        if back && layer.playing.is_none() {
            layer.playing = layer.held.take().map(|held| held.column);
        }
    }
    show.deck = to;
}

/// A new empty deck, shown.
pub fn add_deck(show: &mut Show) -> usize {
    ensure_decks(show);
    let name = free_name("Deck", show.decks.iter().map(|deck| deck.name.as_str()));
    show.decks.push(Deck { name, clips: vec![vec![None; columns(show)]; show.layers.len()], autopilot: Vec::new() });
    let index = show.decks.len() - 1;
    switch_deck(show, index);
    index
}

/// The layers whose drawn clip is from deck `index`, playing or held: deleting it stops them.
pub fn deck_playing(show: &Show, index: usize) -> Vec<usize> {
    let shown = index == show.deck;
    (0..show.layers.len())
        .filter(|&at| {
            let layer = &show.layers[at];
            // a playing clip is drawn over a held one, so a held clip counts only when nothing plays
            let playing = layer.playing.and_then(|column| layer.clips.get(column)?.as_ref()).is_some();
            if playing { shown } else { layer.held.as_ref().is_some_and(|held| held.deck == index) }
        })
        .collect()
}

/// Deck `index` and its clips gone; there is always one deck left (then `Moved::Nothing`).
pub fn delete_deck(show: &mut Show, index: usize) -> Moved {
    if show.decks.len() <= 1 || index >= show.decks.len() {
        return Moved::Nothing;
    }
    let map = (0..show.decks.len()).map(|deck| (deck != index).then(|| deck - usize::from(deck > index))).collect();
    if index == show.deck {
        switch_deck(show, if index == 0 { 1 } else { index - 1 });
    }
    show.decks.remove(index);
    if show.deck > index {
        show.deck -= 1;
    }
    // a clip held from the deck going away stops with it; the decks after it move down one
    for layer in &mut show.layers {
        match layer.held.as_mut().map(|held| &mut held.deck) {
            Some(deck) if *deck == index => layer.held = None,
            Some(deck) if *deck > index => *deck -= 1,
            _ => {}
        }
    }
    Moved::Decks(map)
}

pub fn rename_deck(show: &mut Show, index: usize, name: String) {
    ensure_decks(show);
    if let Some(deck) = show.decks.get_mut(index).filter(|_| !name.is_empty()) {
        deck.name = name;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(names: &[&str]) -> Show {
        Show {
            layers: names.iter().map(|name| Layer { clips: vec![Some(Clip::new("Solid")), None], ..Layer::new(name, 2) }).collect(),
            ..Show::new()
        }
    }
    fn names(show: &Show) -> Vec<&str> {
        show.layers.iter().map(|layer| layer.name.as_str()).collect()
    }

    #[test]
    fn layers_insert_duplicate_move_and_delete_with_their_indices() {
        let mut s = show(&["A", "B", "C"]);
        let (moved, at) = insert_layer(&mut s, 1, None);
        assert_eq!((names(&s), at), (vec!["A", "Layer 1", "B", "C"], 1));
        assert_eq!((moved.layer(0), moved.layer(1), moved.layer(2)), (Some(0), Some(2), Some(3)));
        assert_eq!(s.layers[1].clips.len(), 2, "as many slots as the others");
        let (moved, at) = duplicate_layer(&mut s, 2).unwrap();
        assert_eq!((names(&s)[3], at, moved.layer(3)), ("B copy", 3, Some(4)));
        let moved = move_layer(&mut s, 0, true);
        assert_eq!((names(&s)[..2].to_vec(), moved.layer(0)), (vec!["Layer 1", "A"], Some(1)));
        let moved = delete_layers(&mut s, &[1]);
        assert_eq!((names(&s), moved.layer(1), moved.layer(2)), (vec!["Layer 1", "B", "B copy", "C"], None, Some(1)));
        let moved = move_layer_to(&mut s, 3, 0);
        assert_eq!((names(&s), moved.layer(3)), (vec!["C", "Layer 1", "B", "B copy"], Some(0)));
        let moved = delete_layers(&mut s, &[0, 2]);
        assert_eq!((names(&s), moved.layer(1), moved.layer(3)), (vec!["Layer 1", "B copy"], Some(0), Some(1)));
    }

    #[test]
    fn groups_stay_together_and_layers_step_in_and_out() {
        let mut s = show(&["A", "B", "C", "D"]);
        assert_eq!(group_with_below(&mut s, 2), Some(0));
        assert_eq!(s.layers.iter().map(|l| l.group).collect::<Vec<_>>(), vec![None, Some(0), Some(0), None]);
        // D steps into the group, then out again
        move_layer(&mut s, 3, false);
        assert_eq!(s.layers[3].group, Some(0));
        move_layer(&mut s, 3, true);
        assert_eq!(s.layers[3].group, None);
        // A moves into the group: on top of its layers
        move_to_group(&mut s, 0, 0);
        assert_eq!((names(&s), members(&s, 0)), (vec!["B", "C", "A", "D"], vec![0, 1, 2]));
        let (_, added) = add_layer_to_group(&mut s, 0).unwrap();
        assert_eq!((added, members(&s, 0).len()), (3, 4));
        ungroup(&mut s, 0);
        assert!(s.groups.is_empty() && s.layers.iter().all(|l| l.group.is_none()));
        group_with_below(&mut s, 1);
        group_with_below(&mut s, 4);
        assert_eq!(s.groups.len(), 2);
        let moved = delete_group(&mut s, 0);
        assert_eq!((names(&s), moved.layer(0), moved.layer(2)), (vec!["A", "Layer 1", "D"], None, Some(0)));
        assert_eq!((s.groups.len(), s.layers[1].group, s.groups[0].name.as_str()), (1, Some(0), "Group 2"), "the other group renumbered");
    }

    #[test]
    fn picked_layers_gather_into_one_group() {
        let mut s = show(&["A", "B", "C", "D", "E"]);
        // A and D are picked: they meet at D's place, C and B slide down under them
        let (moved, group) = group_layers(&mut s, &[3, 0]).unwrap();
        assert_eq!((names(&s), members(&s, group), moved.layer(0)), (vec!["B", "C", "A", "D", "E"], vec![2, 3], Some(2)));
        // B picked with D joins D's group, gathered under it with A
        group_layers(&mut s, &[0, 3]).unwrap();
        assert_eq!((names(&s), members(&s, 0), s.groups.len()), (vec!["C", "B", "A", "D", "E"], vec![1, 2, 3], 1));
        // layers of two different groups cannot be put together
        let mut s = show(&["A", "B", "C", "D"]);
        group_with_below(&mut s, 1);
        group_with_below(&mut s, 3);
        assert!(group_layers(&mut s, &[0, 3]).is_none());
    }

    /// Something new takes a layer's first empty slot, else a new last column; never one pushed in mid-deck.
    #[test]
    fn a_free_slot_is_the_first_empty_else_a_new_last_column() {
        let mut s = show(&["A", "B"]);
        let width = columns(&s);
        s.layers[0].clips[0] = Some(Clip::new("Bars"));
        assert_eq!(free_slot(&mut s, 0), Some(1));
        s.layers[0].clips.iter_mut().for_each(|slot| *slot = Some(Clip::new("Bars")));
        assert_eq!(free_slot(&mut s, 0), Some(width));
        assert!(s.layers.iter().all(|layer| layer.clips.len() == width + 1));
        assert!(s.layers[0].clips[..width].iter().all(Option::is_some), "nothing moved over");
        assert_eq!(free_slot(&mut s, 5), None);
    }

    #[test]
    fn columns_insert_duplicate_and_delete_keeping_what_plays() {
        let mut s = show(&["A", "B"]);
        s.layers[0].playing = Some(0);
        s.layers[1].clips[1] = Some(Clip::new("Bars"));
        let moved = insert_column(&mut s, 0);
        assert_eq!((s.layers[0].clips.len(), s.layers[0].playing, moved.column(1)), (3, Some(1), Some(2)));
        insert_column(&mut s, 3);
        assert_eq!(s.layers[1].clips.len(), 4, "a column added at the end");
        delete_column(&mut s, 3);
        assert!(s.layers[0].clips[0].is_none());
        duplicate_column(&mut s, 2);
        assert_eq!(s.layers[1].clips[3].as_ref().map(|c| c.generator.as_str()), Some("Bars"));
        let moved = delete_column(&mut s, 1);
        assert_eq!((s.layers[0].playing, moved.column(1), s.layers[1].clips.len()), (None, None, 3));
        while columns(&s) > 1 {
            delete_column(&mut s, 0);
        }
        assert_eq!(delete_column(&mut s, 0), Moved::Nothing, "one column stays");
    }

    /// Autopilot's Skip and Energy are the column's: they move with it on an insert, a duplicate or
    /// a delete, in the stored decks too, and go with their deck when another is shown.
    #[test]
    fn autopilot_skip_and_energy_move_with_their_column() {
        let mut s = show(&["A"]);
        *s.column_auto_mut(1) = ColumnAuto { skip: true, energy: Some(3) };
        add_deck(&mut s);
        assert_eq!(s.autopilot, Vec::new(), "a new deck has its own");
        s.column_auto_mut(0).energy = Some(1);
        switch_deck(&mut s, 0);
        assert_eq!(s.column_auto(1), ColumnAuto { skip: true, energy: Some(3) }, "back with its deck");
        insert_column(&mut s, 0);
        assert_eq!((s.column_auto(1), s.column_auto(2).energy), (ColumnAuto::default(), Some(3)));
        assert_eq!(s.decks[1].autopilot[1].energy, Some(1), "the stored deck's moved too");
        duplicate_column(&mut s, 2);
        assert!(s.column_auto(3).skip, "a copy keeps its column's");
        delete_column(&mut s, 2);
        assert_eq!(s.column_auto(2), ColumnAuto { skip: true, energy: Some(3) });
        let json = serde_json::to_string(&Show { autopilot: Vec::new(), decks: Vec::new(), ..s.clone() }).unwrap();
        assert!(!json.contains("autopilot"), "a show without settings writes none, and an older file loads as all Measured");
        let mut loaded: Show = serde_json::from_str(&json).unwrap();
        loaded.mend();
        assert_eq!(loaded.column_auto(2), ColumnAuto::default());
    }

    #[test]
    fn decks_swap_clips_and_hold_what_plays() {
        let mut s = show(&["A", "B"]);
        s.layers[0].playing = Some(0);
        assert_eq!(add_deck(&mut s), 1);
        assert_eq!(deck_names(&s), vec!["Deck 1", "Deck 2"]);
        assert!(s.layers.iter().all(|l| l.clips.iter().all(Option::is_none)), "the new deck is empty");
        assert_eq!(s.layers[0].live().map(|c| c.generator.as_str()), Some("Solid"), "still plays, held");
        s.layers[1].clips[1] = Some(Clip::new("Grid"));
        // a layer added while deck 2 shows gets an empty row in deck 1
        add_layer(&mut s);
        switch_deck(&mut s, 0);
        assert_eq!(s.layers[0].clips[0].as_ref().map(|c| c.generator.as_str()), Some("Solid"));
        assert_eq!((s.layers[0].playing, s.layers[0].held.is_none()), (Some(0), true), "back on its deck it plays from its slot");
        assert_eq!(s.layers[2].clips.len(), 2);
        switch_deck(&mut s, 1);
        assert_eq!(s.layers[1].clips[1].as_ref().map(|c| c.generator.as_str()), Some("Grid"));
        assert_ne!(delete_deck(&mut s, 1), Moved::Nothing);
        assert_eq!((s.deck, s.decks.len()), (0, 1));
        assert_eq!(delete_deck(&mut s, 0), Moved::Nothing, "one deck stays");
        // deleting the deck a held clip came from, while another deck shows, stops it
        s.layers[0].playing = Some(0);
        add_deck(&mut s);
        assert!(s.layers[0].live().is_some(), "held");
        assert_ne!(delete_deck(&mut s, 0), Moved::Nothing);
        assert!(s.layers[0].live().is_none(), "the deleted deck's clip stopped");
        // the same clip held from another deck plays on: decks are told apart by index, not by clip
        s.layers[0].clips[0] = Some(Clip::new("Solid"));
        s.layers[0].playing = Some(0);
        add_deck(&mut s); // deck 1 (index 0) holds Solid
        s.layers[0].clips[0] = Some(Clip::new("Solid")); // deck 2 has an equal clip
        add_deck(&mut s); // deck 3 shows
        assert_eq!(s.layers[0].held.as_ref().map(|h| h.deck), Some(0));
        assert_ne!(delete_deck(&mut s, 1), Moved::Nothing);
        assert_eq!(s.layers[0].held.as_ref().map(|h| h.deck), Some(0), "still held from deck 1");
        assert_ne!(delete_deck(&mut s, 1), Moved::Nothing);
        assert_eq!(s.layers[0].playing, Some(0), "deleting the shown deck shows deck 1, whose clip plays from its slot");
        add_deck(&mut s);
        assert_ne!(delete_deck(&mut s, 0), Moved::Nothing);
        assert!(s.layers[0].held.is_none(), "deck 1 gone, its clip stops");
        // what deleting a deck would stop: its playing clips while shown, its held ones after
        s.layers[0].clips[0] = Some(Clip::new("Solid"));
        s.layers[0].playing = Some(0);
        assert_eq!(deck_playing(&s, 0), vec![0]);
        add_deck(&mut s);
        assert_eq!((deck_playing(&s, 0), deck_playing(&s, 1)), (vec![0], vec![]));
    }
}
