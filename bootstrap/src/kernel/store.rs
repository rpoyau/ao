//! Bounded, path-compressed ternary trie. Each fork caches the victim
//! of its subtree, ordered by coupling then insertion epoch. The low
//! references 1..N address leaves, high-bit references address forks.
//! Zero is absence, consumes no record and needs no tombstone.
const FORK: u16 = 1 << 15;
const KEY_SPACE: u64 = 3u64.pow(32);

#[derive(Clone, Copy)]
struct Leaf {
    key: u64,
    value: i64,
    coupling: u32,
    epoch: u64,
}
#[derive(Clone, Copy)]
struct Fork {
    children: [u16; 3],
    axis: u8,
    victim: u16,
}

pub(super) struct Trie<const N: usize> {
    leaves: [Leaf; N],
    forks: [Fork; N],
    free_leaf: [u16; N],
    free_fork: [u16; N],
    size: usize,
    used_forks: usize,
    root: u16,
    clock: u64,
    pub(super) sheds: usize,
    capacity: usize,
}

fn trit(key: u64, n: u8) -> usize {
    (key / 3u64.pow(n as u32) % 3) as usize
}

impl<const N: usize> Trie<N> {
    pub(super) fn new() -> Self {
        let mut t = Self {
            leaves: [Leaf {
                key: 0,
                value: 0,
                coupling: 0,
                epoch: 0,
            }; N],
            forks: [Fork {
                children: [0; 3],
                axis: 0,
                victim: 0,
            }; N],
            free_leaf: [0; N],
            free_fork: [0; N],
            size: 0,
            used_forks: 0,
            root: 0,
            clock: 0,
            sheds: 0,
            capacity: N,
        };
        for i in 0..N {
            t.free_leaf[i] = (i + 1) as u16;
            t.free_fork[i] = FORK | i as u16;
        }
        t
    }
    fn fork(&self, id: u16) -> Fork {
        self.forks[(id ^ FORK) as usize]
    }
    fn leaf(&self, id: u16) -> Leaf {
        self.leaves[(id - 1) as usize]
    }
    fn best(&self, id: u16) -> u16 {
        if id < FORK {
            id
        } else {
            self.fork(id).victim
        }
    }
    fn refresh(&mut self, id: u16) {
        let mut best = 0;
        for next in self.fork(id).children {
            if next == 0 {
                continue;
            }
            let cand = self.best(next);
            let score = |i| {
                let l = self.leaf(i);
                (l.coupling, l.epoch)
            };
            if best == 0 || score(cand) < score(best) {
                best = cand;
            }
        }
        self.forks[(id ^ FORK) as usize].victim = best;
    }
    fn link(&mut self, parent: u16, key: u64, new: u16) {
        if parent == 0 {
            self.root = new;
        } else {
            let f = &mut self.forks[(parent ^ FORK) as usize];
            f.children[trit(key, f.axis)] = new;
        }
    }
    fn descend(&self, key: u64) -> u16 {
        let mut id = self.root;
        while id >= FORK {
            let f = self.fork(id);
            id = f.children[trit(key, f.axis)];
        }
        id
    }
    fn find(&self, key: u64) -> u16 {
        let id = self.descend(key);
        if id != 0 && self.leaf(id).key == key {
            id
        } else {
            0
        }
    }
    fn repair(&mut self, key: u64) {
        let mut id = self.root;
        let mut path = [0u16; 32];
        let mut n = 0;
        while id >= FORK {
            path[n] = id;
            n += 1;
            let f = self.fork(id);
            id = f.children[trit(key, f.axis)];
        }
        for &p in path[..n].iter().rev() {
            self.refresh(p)
        }
    }
    fn remove(&mut self, id: u16) {
        let key = self.leaf(id).key;
        let (mut parent, mut grand) = (0, 0);
        let mut cursor = self.root;
        while cursor >= FORK {
            grand = parent;
            parent = cursor;
            let f = self.fork(cursor);
            cursor = f.children[trit(key, f.axis)];
        }
        self.link(parent, key, 0);
        if parent != 0 {
            let f = self.fork(parent);
            let mut live = f.children.into_iter().filter(|&c| c != 0);
            if let Some(only) = live.next() {
                if live.next().is_none() {
                    self.link(grand, key, only);
                    self.used_forks -= 1;
                    self.free_fork[self.used_forks] = parent;
                }
            }
        }
        self.size -= 1;
        self.free_leaf[self.size] = id;
        self.repair(key);
    }
    pub(super) fn put(&mut self, key: u64, value: i64, coupling: u32) -> bool {
        if self.capacity == 0 || self.capacity > N || N >= FORK as usize || key >= KEY_SPACE {
            return false;
        }
        let existing = self.find(key);
        if value == 0 {
            if existing != 0 {
                self.remove(existing);
            }
            return true;
        }
        if existing != 0 {
            let leaf = &mut self.leaves[(existing - 1) as usize];
            leaf.coupling = coupling;
            leaf.value = value;
            self.repair(key);
            return true;
        }
        if self.size == self.capacity {
            self.remove(self.best(self.root));
            self.sheds += 1;
        }

        let id = self.free_leaf[self.size];
        self.clock += 1;
        self.leaves[(id - 1) as usize] = Leaf {
            key,
            value,
            coupling,
            epoch: self.clock,
        };
        self.size += 1;
        if self.root == 0 {
            self.root = id;
            return true;
        }

        // Find the first digit at which the incoming path differs from
        // an existing representative. Even a missing arc may split a
        // compressed prefix above the current fork.
        let mut cursor = self.root;
        while cursor >= FORK {
            let f = self.fork(cursor);
            let child = f.children[trit(key, f.axis)];
            if child == 0 {
                cursor = f.victim;
                break;
            }
            cursor = child;
        }
        let other = self.leaf(cursor).key;
        let mut axis = 0;
        while axis < 32 && trit(other, axis) == trit(key, axis) {
            axis += 1;
        }
        if axis == 32 {
            return false;
        }
        cursor = self.root;
        let mut parent = 0;
        while cursor >= FORK {
            let f = self.fork(cursor);
            if f.axis >= axis {
                break;
            }
            parent = cursor;
            cursor = f.children[trit(key, f.axis)];
        }
        if cursor >= FORK && self.fork(cursor).axis == axis {
            self.link(cursor, key, id);
        } else {
            let fork = self.free_fork[self.used_forks];
            self.used_forks += 1;
            let mut children = [0; 3];
            children[trit(other, axis)] = cursor;
            children[trit(key, axis)] = id;
            self.forks[(fork ^ FORK) as usize] = Fork {
                children,
                axis,
                victim: id,
            };
            self.link(parent, key, fork);
        }
        self.repair(key);
        true
    }
    pub(super) fn len(&self) -> usize {
        self.size
    }
    pub(super) fn get(&self, key: u64) -> i64 {
        let id = self.find(key);
        if id == 0 {
            0
        } else {
            self.leaf(id).value
        }
    }
    pub(super) fn without(&self, key: u64) -> Overlay<'_, N> {
        let i = self.find(key) as usize;
        Overlay {
            source: self,
            word: i >> 6,
            mask: if i == 0 { 0 } else { 1 << (i & 63) },
        }
    }
}

// A counterfactual holds one sparse mask word and a shared borrow. Its
// lifetime prevents a slot from being recycled before the view expires.
pub(super) struct Overlay<'a, const N: usize> {
    source: &'a Trie<N>,
    word: usize,
    mask: u64,
}
impl<const N: usize> Overlay<'_, N> {
    pub(super) fn get(&self, key: u64) -> i64 {
        let i = self.source.find(key) as usize;
        if i == 0 || (self.word == i >> 6 && self.mask & (1 << (i & 63)) != 0) {
            0
        } else {
            self.source.leaf(i as u16).value
        }
    }
    pub(super) fn len(&self) -> usize {
        self.source.size - self.mask.count_ones() as usize
    }
}

#[cfg(test)]
mod tests {
    use super::Trie;
    #[test]
    fn cached_victim_matches_scan() {
        let mut trie = Trie::<21>::new();
        let mut model = [(0i64, 0u32, 0u64); 53];
        let mut seed = 1u64;
        for t in 1..=5000 {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let slot = (seed % 53) as usize;
            let value = ((seed >> 8) % 7) as i64;
            let coupling = ((seed >> 14) % 5) as u32;
            let key = |i: usize| (i as u64) * 3u64.pow(25);
            assert!(trie.put(key(slot), value, coupling));
            if value != 0 && model[slot].0 == 0 && model.iter().filter(|a| a.0 != 0).count() == 21 {
                let v = model
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.0 != 0)
                    .min_by_key(|(_, a)| (a.1, a.2))
                    .unwrap()
                    .0;
                model[v].0 = 0;
            }
            let age = if model[slot].0 == 0 { t } else { model[slot].2 };
            model[slot] = (value, coupling, age);
            let overlay = trie.without(key(slot));
            for i in 0..53 {
                assert_eq!(trie.get(key(i)), model[i].0);
                assert_eq!(overlay.get(key(i)), if i == slot { 0 } else { model[i].0 });
            }
        }
    }
}

// Empty declarations share the immutable zero root. A bound input
// materializes a table on first use; a Value holds only a handle and
// the sparse overlay words. The empty root has no leaf or fork records.
#[repr(C)]
pub struct Relations {
    banks: [Trie<1024>; 4],
    used: usize,
}
impl Relations {
    pub fn begin(&mut self) {
        self.used = 0;
    }

    pub fn bind(&mut self, cap: i64, anchor: &[i64]) -> Option<(usize, i64)> {
        if cap < 1 {
            return None;
        }
        if anchor.is_empty() {
            return Some((0, 0));
        }
        let table = self.banks.get_mut(self.used)?;
        *table = Trie::new();
        table.capacity = (cap as usize).min(1024);
        for &point in anchor {
            if !table.put(point.unsigned_abs(), point, 0) {
                return None;
            }
        }
        self.used += 1;
        Some((self.used, table.len() as i64))
    }

    pub fn without(&self, bank: usize, key: i64, mask: &mut [i64]) -> Option<i64> {
        if bank == 0 {
            return Some(0);
        }
        let table = self.banks.get(bank - 1)?;
        let view = table.without(key.unsigned_abs());
        let bit = mask.get_mut(view.word)?;
        *bit |= view.mask as i64;
        let masked = mask.iter().map(|x| x.count_ones() as i64).sum::<i64>();
        Some(table.len() as i64 - masked)
    }
}
