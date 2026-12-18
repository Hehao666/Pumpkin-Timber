use std::collections::{HashMap, HashSet, VecDeque};

const MAX_LOGS: usize = 64;
const RADIUS: i32 = 5;
const HEIGHT: i32 = 24;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Pos(pub i32, pub i32, pub i32);

impl Pos {
    fn offset(self, x: i32, y: i32, z: i32) -> Self {
        Self(self.0 + x, self.1 + y, self.2 + z)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Block {
    Soil,
    Trunk(u16),
    Upright(u16),
    Leaves,
    Other,
}

impl Block {
    fn log_state(self) -> Option<u16> {
        match self {
            Self::Trunk(id) | Self::Upright(id) => Some(id),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum WideTree {
    Oak,
    Spruce,
    Jungle,
}

impl WideTree {
    fn limits(self) -> (i32, i32, usize, i32) {
        // Intact base layers, tallest trunk, most logs, and extension beyond the square.
        match self {
            Self::Oak => (3, 9, 84, 2),
            Self::Spruce => (12, 29, 113, 0),
            Self::Jungle => (9, 31, 160, 4),
        }
    }
}

pub struct Plan {
    pub logs: Vec<(Pos, u16)>,
    pub wide: bool,
}

const SIDES: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

pub fn scan(
    base: Pos,
    wide_tree: Option<WideTree>,
    mut block_at: impl FnMut(Pos) -> Option<Block>,
) -> Option<Plan> {
    let mut seen = HashMap::new();
    let mut read = |pos| *seen.entry(pos).or_insert_with(|| block_at(pos));
    if read(base.offset(0, -1, 0))? != Block::Soil
        || ![1, 2].into_iter().all(|y| {
            read(base.offset(0, y, 0))
                .and_then(Block::log_state)
                .is_some()
        })
    {
        return None;
    }

    let mut anchor = base;
    let mut footprint = vec![base];
    let mut wide = false;
    let mut height = HEIGHT + 1;
    let mut log_limit = MAX_LOGS;
    let mut radius = RADIUS;
    if let Some(kind) = wide_tree {
        let (layers, wide_height, wide_limit, wide_radius) = kind.limits();
        let mut candidate = None;
        let mut wide_above_base = false;
        for x in -1..=0 {
            for z in -1..=0 {
                let corner = base.offset(x, 0, z);
                let square = ring(corner);
                if !full_layer(&square, 1, &mut read) {
                    continue;
                }
                wide_above_base = true;
                if !square.iter().all(|&pos| {
                    read(pos.offset(0, -1, 0)) == Some(Block::Soil)
                        && (pos == base || matches!(read(pos), Some(Block::Upright(_))))
                }) || !(2..layers).all(|y| full_layer(&square, y, &mut read))
                {
                    continue;
                }
                if candidate.replace((corner, square)).is_some() {
                    return None;
                }
            }
        }

        if let Some((corner, square)) = candidate {
            anchor = corner;
            footprint = square.to_vec();
            wide = true;
            height = wide_height;
            log_limit = wide_limit;
            radius = wide_radius;
        } else if wide_above_base || matches!(kind, WideTree::Oak) {
            // Do not treat an incomplete wide trunk as an ordinary single tree.
            return None;
        }
    }
    let east_south_bound = radius + i32::from(wide);
    // The player's break already removed the origin; the other base logs still need to be cut.
    let mut queue = VecDeque::from(footprint.clone());
    let mut known: HashSet<_> = footprint.iter().copied().collect();
    let mut logs = Vec::new();
    for pos in footprint.into_iter().filter(|&pos| pos != base) {
        logs.push((pos, read(pos)?.log_state()?));
    }

    while let Some(pos) = queue.pop_front() {
        for dy in -1..=1 {
            for dx in -1..=1 {
                for dz in -1..=1 {
                    let next = pos.offset(dx, dy, dz);
                    if !known.insert(next) {
                        continue;
                    }
                    let Some(state) = read(next)?.log_state() else {
                        continue;
                    };
                    if next.1 <= base.1
                        || next.1 - base.1 >= height
                        || !(-radius..=east_south_bound).contains(&(next.0 - anchor.0))
                        || !(-radius..=east_south_bound).contains(&(next.2 - anchor.2))
                        || logs.len() >= log_limit - 1
                    {
                        return None;
                    }
                    // A branch that touches a second grounded trunk is ambiguous.
                    if (wide || next.1 > base.1 + 1) && read(next.offset(0, -1, 0))? == Block::Soil
                    {
                        return None;
                    }
                    logs.push((next, state));
                    queue.push_back(next);
                }
            }
        }
    }

    let top = logs.iter().map(|(pos, _)| pos.1).max()?;
    if wide && matches!(wide_tree, Some(WideTree::Spruce | WideTree::Jungle)) {
        // Giant and mega-jungle placers fill the square right up to a single NW tip.
        let square = ring(anchor);
        let top = top - base.1;
        if !(1..top).all(|y| full_layer(&square, y, &mut read))
            || !matches!(read(anchor.offset(0, top, 0)), Some(Block::Upright(_)))
            || logs.iter().filter(|(pos, _)| pos.1 == base.1 + top).count() != 1
        {
            return None;
        }
    }

    let mut leaves = HashSet::new();
    for &(pos, _) in logs.iter().filter(|(pos, _)| pos.1 >= top - 2) {
        for (dx, dy, dz) in SIDES {
            let next = pos.offset(dx, dy, dz);
            if read(next)? == Block::Leaves {
                leaves.insert(next);
            }
        }
    }
    if leaves.len() < 3 {
        return None;
    }
    logs.sort_unstable_by_key(|(pos, _)| (std::cmp::Reverse(pos.1), pos.0, pos.2));
    Some(Plan { logs, wide })
}

fn ring(corner: Pos) -> [Pos; 4] {
    [
        corner,
        corner.offset(1, 0, 0),
        corner.offset(0, 0, 1),
        corner.offset(1, 0, 1),
    ]
}

fn full_layer(square: &[Pos; 4], y: i32, mut read: impl FnMut(Pos) -> Option<Block>) -> bool {
    square
        .iter()
        .all(|&pos| matches!(read(pos.offset(0, y, 0)), Some(Block::Upright(_))))
}

const LEAF_REACH: u8 = 6;
const MAX_LEAVES: usize = 512;

pub fn canopy(
    logs: impl Iterator<Item = Pos>,
    mut leaf_at: impl FnMut(Pos) -> Option<u16>,
) -> VecDeque<(Pos, u16)> {
    let mut queue: VecDeque<_> = logs.map(|pos| (pos, 0)).collect();
    let mut seen: HashSet<_> = queue.iter().map(|&(pos, _)| pos).collect();
    let mut foliage = VecDeque::new();
    while let Some((pos, depth)) = queue.pop_front() {
        for (x, y, z) in SIDES {
            let next = pos.offset(x, y, z);
            if !seen.insert(next) {
                continue;
            }
            let Some(id) = leaf_at(next) else { continue };
            if foliage.len() == MAX_LEAVES {
                return VecDeque::new();
            }
            foliage.push_back((next, id));
            if depth + 1 < LEAF_REACH {
                queue.push_back((next, depth + 1));
            }
        }
    }
    foliage
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Leaf,
    Support,
    Other,
}

pub fn may_have_support(pos: Pos, mut link_at: impl FnMut(Pos) -> Option<Link>) -> bool {
    let mut queue = VecDeque::from([(pos, 0)]);
    let mut seen = HashSet::from([pos]);
    while let Some((pos, depth)) = queue.pop_front() {
        for (x, y, z) in SIDES {
            let next = pos.offset(x, y, z);
            if !seen.insert(next) {
                continue;
            }
            match link_at(next) {
                None | Some(Link::Support) => return true,
                Some(Link::Leaf) if depth + 1 < LEAF_REACH => {
                    queue.push_back((next, depth + 1));
                }
                _ => {}
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: Pos = Pos(0, 0, 0);

    fn oak() -> HashMap<Pos, Block> {
        HashMap::from([
            (Pos(0, -1, 0), Block::Soil),
            (Pos(0, 1, 0), Block::Trunk(15)),
            (Pos(0, 2, 0), Block::Trunk(16)),
            (Pos(0, 3, 0), Block::Trunk(15)),
            (Pos(0, 4, 0), Block::Leaves),
            (Pos(0, 3, 1), Block::Leaves),
            (Pos(0, 3, -1), Block::Leaves),
        ])
    }

    fn run(world: &HashMap<Pos, Block>) -> Option<Vec<(Pos, u16)>> {
        scan(BASE, None, |pos| {
            Some(*world.get(&pos).unwrap_or(&Block::Other))
        })
        .map(|plan| plan.logs)
    }

    #[test]
    fn top_first_with_exact_states() {
        assert_eq!(
            run(&oak()).unwrap(),
            [(Pos(0, 3, 0), 15), (Pos(0, 2, 0), 16), (Pos(0, 1, 0), 15)]
        );
    }

    #[test]
    fn follows_diagonal_branch() {
        let mut world = oak();
        world.insert(Pos(1, 4, 0), Block::Trunk(17));
        assert!(run(&world).unwrap().contains(&(Pos(1, 4, 0), 17)));
    }

    #[test]
    fn bare_pillars_are_not_trees() {
        let mut world = oak();
        world.retain(|_, block| *block != Block::Leaves);
        assert!(run(&world).is_none());
    }

    #[test]
    fn requires_bottom_log_and_soil() {
        let mut world = oak();
        world.insert(Pos(0, -1, 0), Block::Trunk(15));
        assert!(run(&world).is_none());
    }

    #[test]
    fn another_trunk_at_base_is_ambiguous() {
        let mut world = oak();
        world.insert(Pos(1, 0, 0), Block::Trunk(15));
        assert!(run(&world).is_none());
    }

    #[test]
    fn an_upper_branch_cannot_bridge_to_another_trunk() {
        let mut world = oak();
        world.insert(Pos(1, 3, 0), Block::Trunk(15));
        for y in 0..=3 {
            world.insert(Pos(2, y, 0), Block::Trunk(15));
        }
        assert!(run(&world).is_none());
    }

    #[test]
    fn unloaded_chunk_is_not_air() {
        let world = oak();
        assert!(
            scan(BASE, None, |pos| (pos.0 >= 0)
                .then(|| *world.get(&pos).unwrap_or(&Block::Other)))
            .is_none()
        );
    }

    #[test]
    fn oversized_trees_are_not_partially_planned() {
        let mut world = oak();
        for y in 3..=25 {
            world.insert(Pos(0, y, 0), Block::Trunk(16));
        }
        assert!(run(&world).is_none());
    }
    fn giant(kind: WideTree, height: i32) -> HashMap<Pos, Block> {
        let mut world = HashMap::new();
        for corner in ring(BASE) {
            world.insert(corner.offset(0, -1, 0), Block::Soil);
            for y in 0..height - 1 {
                world.insert(corner.offset(0, y, 0), Block::Upright(42));
            }
        }
        for corner in if matches!(kind, WideTree::Oak) {
            ring(BASE).to_vec()
        } else {
            vec![BASE]
        } {
            world.insert(corner.offset(0, height - 1, 0), Block::Upright(42));
        }
        for (x, y, z) in [(0, height, 0), (-1, height - 1, 0), (0, height - 1, -1)] {
            world.insert(Pos(x, y, z), Block::Leaves);
        }
        world
    }

    fn wide_scan(base: Pos, kind: WideTree, world: &HashMap<Pos, Block>) -> Option<Plan> {
        scan(base, Some(kind), |pos| {
            Some(*world.get(&pos).unwrap_or(&Block::Other))
        })
    }

    #[test]
    fn wide_stocks_are_detected_from_every_base_corner() {
        for (kind, min, max) in [
            (WideTree::Oak, 6, 9),
            (WideTree::Spruce, 13, 29),
            (WideTree::Jungle, 10, 31),
        ] {
            for height in [min, max] {
                let mut world = giant(kind, height);
                let count = world
                    .values()
                    .filter(|block| matches!(block, Block::Upright(_)))
                    .count();
                for corner in ring(BASE) {
                    world.remove(&corner);
                    let plan = wide_scan(corner, kind, &world).unwrap();
                    assert!(plan.wide);
                    assert_eq!(plan.logs.len(), count - 1);
                    assert!(plan.logs.iter().all(|(pos, _)| *pos != corner));
                    world.insert(corner, Block::Upright(42));
                }
            }
        }
    }

    #[test]
    fn empty_or_horizontal_base_corner_is_rejected() {
        let kind = WideTree::Jungle;
        let mut world = giant(kind, 12);
        world.remove(&BASE);
        let corner = Pos(1, 0, 1);
        world.remove(&corner);
        assert!(wide_scan(BASE, kind, &world).is_none());
        world.insert(corner, Block::Trunk(43));
        assert!(wide_scan(BASE, kind, &world).is_none());
    }

    #[test]
    fn second_rooted_trunk_is_not_mined_with_a_wide_tree() {
        let kind = WideTree::Jungle;
        let mut world = giant(kind, 16);
        world.remove(&BASE);
        for y in 0..=7 {
            world.insert(Pos(2, y, 0), Block::Upright(42));
        }
        assert!(wide_scan(BASE, kind, &world).is_none());
    }

    #[test]
    fn short_four_pillars_or_flat_crown_do_not_match_giant_spruce() {
        let kind = WideTree::Spruce;
        let mut world = giant(kind, 8);
        world.remove(&BASE);
        assert!(wide_scan(BASE, kind, &world).is_none());
        let mut world = giant(kind, 15);
        world.remove(&BASE);
        world.insert(Pos(1, 14, 0), Block::Upright(42));
        assert!(wide_scan(BASE, kind, &world).is_none());
    }

    #[test]
    fn one_column_spruce_keeps_single_tree_limits_and_plan() {
        let plan = wide_scan(BASE, WideTree::Spruce, &oak()).unwrap();
        assert!(!plan.wide);
        assert_eq!(plan.logs.len(), 3);
    }

    #[test]
    fn unknown_corner_and_unsupported_canopy_fail_closed() {
        let kind = WideTree::Oak;
        let mut world = giant(kind, 8);
        world.remove(&BASE);
        assert!(
            scan(BASE, Some(kind), |pos| {
                (pos.0 <= 0).then(|| *world.get(&pos).unwrap_or(&Block::Other))
            })
            .is_none()
        );
        world.retain(|_, block| *block != Block::Leaves);
        assert!(wide_scan(BASE, kind, &world).is_none());
    }

    #[test]
    fn canopy_stays_within_six_leaf_steps() {
        let leaves = canopy([BASE].into_iter(), |Pos(x, y, z)| {
            (y == 0 && z == 0 && (1..=7).contains(&x)).then_some(11)
        });
        assert_eq!(leaves.len(), 6);
        assert_eq!(leaves.back(), Some(&(Pos(6, 0, 0), 11)));
    }

    #[test]
    fn distant_logs_need_an_unbroken_path_to_support_leaves() {
        let supported = |gap: bool, log: i32| {
            may_have_support(BASE, |Pos(x, y, z)| {
                Some(if y != 0 || z != 0 || x <= 0 || gap && x == 3 {
                    Link::Other
                } else if x == log {
                    Link::Support
                } else {
                    Link::Leaf
                })
            })
        };
        assert!(supported(false, 6));
        assert!(!supported(false, 7));
        assert!(!supported(true, 6));
    }

    #[test]
    fn unloaded_support_path_is_not_safe_to_remove() {
        assert!(may_have_support(BASE, |Pos(x, y, z)| {
            if x >= 2 {
                None
            } else {
                Some(if x == 1 && y == 0 && z == 0 {
                    Link::Leaf
                } else {
                    Link::Other
                })
            }
        }));
    }
}
