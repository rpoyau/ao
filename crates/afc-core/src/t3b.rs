//! Zero-omitting `.t3b` ternary-radix trie (`O(depth <= 32)`, `#![no_std]`, zero `alloc`)
//! with O(1) intrusive-freelist pool-full compaction, `0`-alloc `R \ s` bitmask overlay,
//! and compile-time `AdapterFrame` vs `CommittedCell` separation.
//!
//! - `00` (`0_D` dwell) occupies strictly `0` bytes on storage (`stored_dwell_bytes == 0`).
//! - Stores non-dwell ordered trit sequences (`01 = +1`, `10 = -1`, `11 = 0_H`) with
//!   exact hinge framing and lossless `Expose↓` lookup.
//! - True ternary-radix branching over base-3 digits of `key_digest` (`depth <= 32`) using
//!   a fixed `#![no_std]` node pool (`T3B_MAX_RADIX_NODES = 1024`, configurable `node_cap`
//!   down to `256`), exposing an explicit `lookup_with_overlay_counted` hop counter.
//! - O(1) intrusive-freelist compaction (`insert_committed_cell_compacting`): when `#store == cap`
//!   or radix nodes approach `node_cap`, folds and prunes the coldest radix branch in O(1),
//!   compresses empty/single-leaf parents, and recycles both entry and radix node slots with
//!   `0` `TrieFull` crashes across `10,000+` unique keys inside a `256`-node cap.
//! - Counterfactual structural removal `R \ s` operates via a `u128` 0-alloc bitmask
//!   overlay without copying or mutating the underlying retained trie.
//! - `AdapterFrame` (raw unspooled host base-3 frames where `0 -> 0_D`) is compile-time
//!   distinct from `CommittedCell` and cannot enter `T3bTrie::insert_committed_cell`.

use crate::carrier::{CarrierAtom, OrderedCarrier};
use crate::types::{FibreZero, LocalContrast};

/// Maximum retained entries per `.t3b` trie (aligned with the 128-cell DPS ring).
pub const T3B_MAX_ENTRIES: usize = 128;

/// Maximum packed non-dwell ternary symbols per `.t3b` entry (2 bits each -> 16 bytes max).
pub const T3B_MAX_PACKED_BYTES: usize = 16;

/// Maximum radix trie depth (`3^32 > 1.85e15` distinct paths; lookup hops bounded `<= 32`).
pub const T3B_MAX_RADIX_DEPTH: usize = 32;

/// Fixed `#![no_std]` radix node pool backing capacity (`1024` internal/leaf nodes, zero `alloc`).
pub const T3B_MAX_RADIX_NODES: usize = 1024;

/// Default tight compaction radix node cap used by Task 08B Falsifier F13(c) (`256` nodes).
pub const T3B_COMPACTION_NODE_CAP: usize = 256;

/// Raw unspooled static adapter frame produced at the `BETWEEN` host-byte boundary.
///
/// Base-3 digit `0` maps to `0_D` inside an `AdapterFrame`, so it MUST NEVER be inserted
/// directly into a zero-omitting `.t3b` trie without first crossing a `BETWEEN` commit
/// boundary into a `CommittedCell`. Compile-time distinct from `CommittedCell` (`E0308`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdapterFrame {
    pub raw_carrier: OrderedCarrier,
}

/// Verified committed cell authorized to enter a zero-omitting `.t3b` ternary-radix trie.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommittedCell {
    pub key_digest: u64,
    pub carrier: OrderedCarrier,
    pub dwell_m: u32,
}

/// Compile-time helper proving `AdapterFrame` cannot coerce into `CommittedCell` (`E0308`).
#[inline]
pub const fn require_committed_cell(cell: CommittedCell) -> CommittedCell {
    cell
}

/// One retained `.t3b` ternary-radix entry with `00`/`0_D` completely omitted (0 bytes)
/// and O(1) intrusive freelist + coldest-queue linkage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct T3bEntry {
    pub occupied: bool,
    pub key_digest: u64,
    pub dwell_m: u32,
    pub symbol_count: u8,
    /// 2-bit packed non-dwell symbols (`01 = +1`, `10 = -1`, `11 = 0_H`; `00` never stored as active symbol).
    pub packed_bytes: [u8; T3B_MAX_PACKED_BYTES],
    pub byte_len: u8,
    /// Next older entry index (`0` = none, else `idx + 1`) sharing this leaf bucket.
    pub prev_same_key: u16,
    /// Next newer entry index (`0` = none, else `idx + 1`) sharing this leaf bucket.
    pub next_same_key: u16,
    /// Back-pointer to radix node index (`node_idx + 1`, `0` = detached).
    pub leaf_node: u16,
    /// Intrusive coldest-first queue previous (`idx + 1`, `0` = head).
    pub cold_prev: u16,
    /// Intrusive coldest-first queue next (`idx + 1`, `0` = tail).
    pub cold_next: u16,
    /// Intrusive freelist next slot (`idx + 1`, `0` = none) when `occupied == false`.
    pub next_free: u16,
}

impl T3bEntry {
    pub const EMPTY: Self = Self {
        occupied: false,
        key_digest: 0,
        dwell_m: 0,
        symbol_count: 0,
        packed_bytes: [0u8; T3B_MAX_PACKED_BYTES],
        byte_len: 0,
        prev_same_key: 0,
        next_same_key: 0,
        leaf_node: 0,
        cold_prev: 0,
        cold_next: 0,
        next_free: 0,
    };

    /// Decode back to an `OrderedCarrier` of all non-dwell symbols (`+1`, `-1`, `0_H`)
    /// in exact original order without consulting any count histogram.
    pub fn decode_non_dwell_carrier(&self) -> OrderedCarrier {
        let mut out = OrderedCarrier::empty();
        let mut i = 0usize;
        while i < self.symbol_count as usize {
            let byte = self.packed_bytes[i / 4];
            let shift = (i % 4) * 2;
            let code = (byte >> shift) & 0b11;
            let atom = match code {
                0b01 => CarrierAtom::Contrast(LocalContrast::Pos),
                0b10 => CarrierAtom::Contrast(LocalContrast::Neg),
                0b11 => CarrierAtom::Zero(FibreZero::Hinge),
                _ => break,
            };
            out.push(atom);
            i += 1;
        }
        out
    }
}

/// Internal or leaf node inside the fixed-pool ternary-radix trie (`3` branches per level)
/// with parent back-pointer and O(1) intrusive freelist linkage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct T3bRadixNode {
    /// Child node indices (`0` = absent, else `node_idx + 1`) for ternary digits `0, 1, 2`.
    children: [u16; 3],
    /// Parent node index (`0` = root/detached, else `parent_idx + 1`).
    parent: u16,
    /// Ternary digit (`0..=2`) from `parent` to this node.
    parent_digit: u8,
    /// Head entry index (`0` = internal/empty, else `entry_idx + 1`) stored at this leaf.
    leaf_entry: u16,
    /// Intrusive freelist next node (`idx + 1`, `0` = none) when recycled.
    next_free: u16,
}

impl T3bRadixNode {
    const EMPTY: Self = Self {
        children: [0; 3],
        parent: 0,
        parent_digit: 0,
        leaf_entry: 0,
        next_free: 0,
    };

    #[inline]
    const fn child_count(&self) -> usize {
        (self.children[0] != 0) as usize
            + (self.children[1] != 0) as usize
            + (self.children[2] != 0) as usize
    }
}

/// Extract ternary digit `depth` (`0..32`) from a `u64` digest in base 3.
#[inline]
const fn ternary_digit(mut key: u64, depth: usize) -> usize {
    let mut d = 0;
    while d < depth {
        key /= 3;
        d += 1;
    }
    (key % 3) as usize
}

/// Zero-allocation `R \ s` counterfactual removal bitmask overlay over `T3bTrie`.
///
/// Setting bit `idx` masks entry `idx` out of active queries without mutating or
/// reallocating the trie; clearing bit `idx` restores `R` identically.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct T3bMaskOverlay {
    masked_bits: u128,
}

impl T3bMaskOverlay {
    #[inline]
    pub const fn empty() -> Self {
        Self { masked_bits: 0 }
    }

    #[inline]
    pub fn mask_out(&mut self, idx: usize) {
        if idx < T3B_MAX_ENTRIES {
            self.masked_bits |= 1u128 << idx;
        }
    }

    #[inline]
    pub fn restore(&mut self, idx: usize) {
        if idx < T3B_MAX_ENTRIES {
            self.masked_bits &= !(1u128 << idx);
        }
    }

    #[inline]
    pub const fn is_masked(&self, idx: usize) -> bool {
        if idx >= T3B_MAX_ENTRIES {
            return true;
        }
        (self.masked_bits & (1u128 << idx)) != 0
    }

    #[inline]
    pub const fn masked_count(&self) -> u32 {
        self.masked_bits.count_ones()
    }
}

/// Zero-omitting `.t3b` ternary-radix store (`O(depth <= 32)`, `#![no_std]`, zero `alloc`)
/// with O(1) intrusive-freelist pool-full compaction.
#[derive(Debug, Clone, Copy)]
pub struct T3bTrie {
    entries: [T3bEntry; T3B_MAX_ENTRIES],
    entry_bump: usize,
    entry_free_head: u16,
    len: usize,
    cold_head: u16,
    cold_tail: u16,
    nodes: [T3bRadixNode; T3B_MAX_RADIX_NODES],
    node_cap: usize,
    node_bump: usize,
    node_free_head: u16,
    live_nodes: usize,
    total_non_dwell_bytes: usize,
    omitted_dwell_symbols: u64,
    compaction_folds: u64,
    recycled_entry_slots: u64,
    recycled_node_slots: u64,
    folded_cold_digest: u64,
}

impl T3bTrie {
    #[inline]
    pub const fn new() -> Self {
        Self::with_node_cap(T3B_MAX_RADIX_NODES)
    }

    /// Construct a `.t3b` trie bounded to `cap` radix nodes (`64..=1024`) for O(1)
    /// intrusive-freelist compaction testing (e.g. `cap = 256` per F13(c)).
    #[inline]
    pub const fn with_node_cap(cap: usize) -> Self {
        let clamped = if cap < 64 {
            64
        } else if cap > T3B_MAX_RADIX_NODES {
            T3B_MAX_RADIX_NODES
        } else {
            cap
        };
        Self {
            entries: [T3bEntry::EMPTY; T3B_MAX_ENTRIES],
            entry_bump: 0,
            entry_free_head: 0,
            len: 0,
            cold_head: 0,
            cold_tail: 0,
            nodes: [T3bRadixNode::EMPTY; T3B_MAX_RADIX_NODES],
            node_cap: clamped,
            node_bump: 1, // root node at index 0
            node_free_head: 0,
            live_nodes: 1,
            total_non_dwell_bytes: 0,
            omitted_dwell_symbols: 0,
            compaction_folds: 0,
            recycled_entry_slots: 0,
            recycled_node_slots: 0,
            folded_cold_digest: 0xcbf29ce484222325,
        }
    }

    /// Always `0`: `00` / `0_D` dwell symbols occupy strictly zero bytes in `.t3b`.
    #[inline]
    pub const fn stored_dwell_bytes(&self) -> usize {
        0
    }

    #[inline]
    pub const fn stored_non_dwell_bytes(&self) -> usize {
        self.total_non_dwell_bytes
    }

    #[inline]
    pub const fn omitted_dwell_symbols(&self) -> u64 {
        self.omitted_dwell_symbols
    }

    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub const fn radix_node_count(&self) -> usize {
        self.live_nodes
    }

    #[inline]
    pub const fn radix_node_cap(&self) -> usize {
        self.node_cap
    }

    #[inline]
    pub const fn compaction_folds(&self) -> u64 {
        self.compaction_folds
    }

    #[inline]
    pub const fn recycled_entry_slots(&self) -> u64 {
        self.recycled_entry_slots
    }

    #[inline]
    pub const fn recycled_node_slots(&self) -> u64 {
        self.recycled_node_slots
    }

    #[inline]
    pub const fn folded_cold_digest(&self) -> u64 {
        self.folded_cold_digest
    }

    #[inline]
    const fn free_node_capacity(&self) -> usize {
        self.node_cap.saturating_sub(self.live_nodes)
    }

    #[inline]
    fn alloc_entry_slot(&mut self) -> Option<usize> {
        if self.entry_free_head != 0 {
            let idx = (self.entry_free_head - 1) as usize;
            self.entry_free_head = self.entries[idx].next_free;
            self.entries[idx] = T3bEntry::EMPTY;
            return Some(idx);
        }
        if self.entry_bump >= T3B_MAX_ENTRIES {
            return None;
        }
        let idx = self.entry_bump;
        self.entry_bump += 1;
        self.entries[idx] = T3bEntry::EMPTY;
        Some(idx)
    }

    #[inline]
    fn free_entry_slot(&mut self, idx: usize) {
        self.entries[idx] = T3bEntry::EMPTY;
        self.entries[idx].next_free = self.entry_free_head;
        self.entry_free_head = (idx + 1) as u16;
        self.recycled_entry_slots += 1;
    }

    #[inline]
    fn alloc_node(&mut self) -> Option<usize> {
        if self.node_free_head != 0 {
            let idx = (self.node_free_head - 1) as usize;
            self.node_free_head = self.nodes[idx].next_free;
            self.nodes[idx] = T3bRadixNode::EMPTY;
            self.live_nodes += 1;
            return Some(idx);
        }
        if self.node_bump >= self.node_cap {
            return None;
        }
        let idx = self.node_bump;
        self.node_bump += 1;
        self.nodes[idx] = T3bRadixNode::EMPTY;
        self.live_nodes += 1;
        Some(idx)
    }

    #[inline]
    fn free_node(&mut self, idx: usize) {
        if idx == 0 {
            return;
        }
        self.nodes[idx] = T3bRadixNode::EMPTY;
        self.nodes[idx].next_free = self.node_free_head;
        self.node_free_head = (idx + 1) as u16;
        self.live_nodes = self.live_nodes.saturating_sub(1);
        self.recycled_node_slots += 1;
    }

    #[inline]
    fn push_cold_tail(&mut self, idx: usize) {
        let tag = (idx + 1) as u16;
        self.entries[idx].cold_prev = self.cold_tail;
        self.entries[idx].cold_next = 0;
        if self.cold_tail != 0 {
            let tail_i = (self.cold_tail - 1) as usize;
            self.entries[tail_i].cold_next = tag;
        } else {
            self.cold_head = tag;
        }
        self.cold_tail = tag;
    }

    #[inline]
    fn unlink_cold(&mut self, idx: usize) {
        let prev = self.entries[idx].cold_prev;
        let next = self.entries[idx].cold_next;
        if prev != 0 {
            self.entries[(prev - 1) as usize].cold_next = next;
        } else {
            self.cold_head = next;
        }
        if next != 0 {
            self.entries[(next - 1) as usize].cold_prev = prev;
        } else {
            self.cold_tail = prev;
        }
        self.entries[idx].cold_prev = 0;
        self.entries[idx].cold_next = 0;
    }

    /// Re-home every entry in the same-key chain rooted at `head_tag` onto `new_node_idx`.
    fn set_chain_leaf_node(&mut self, mut head_tag: u16, new_node_idx: usize) {
        let node_tag = (new_node_idx + 1) as u16;
        while head_tag != 0 {
            let e_idx = (head_tag - 1) as usize;
            self.entries[e_idx].leaf_node = node_tag;
            head_tag = self.entries[e_idx].prev_same_key;
        }
    }

    /// Fold and prune the single coldest entry + reclaim any emptied or single-leaf radix
    /// ancestor nodes into the O(1) intrusive freelists. Returns the folded `key_digest`.
    pub fn prune_coldest_branch_o1(&mut self) -> Option<u64> {
        if self.cold_head == 0 {
            return None;
        }
        let e_idx = (self.cold_head - 1) as usize;
        let key_digest = self.entries[e_idx].key_digest;
        let dwell_m = self.entries[e_idx].dwell_m;
        let byte_len = self.entries[e_idx].byte_len as usize;
        let leaf_tag = self.entries[e_idx].leaf_node;

        // 1. Fold cold summary into deterministic compaction digest
        self.folded_cold_digest ^= key_digest ^ (dwell_m as u64);
        self.folded_cold_digest = self.folded_cold_digest.wrapping_mul(0x100000001b3);
        self.compaction_folds += 1;

        // 2. Unlink from O(1) intrusive coldest queue
        self.unlink_cold(e_idx);

        // 3. Unlink from leaf bucket doubly-linked chain
        let prev_k = self.entries[e_idx].prev_same_key;
        let next_k = self.entries[e_idx].next_same_key;
        if next_k != 0 {
            self.entries[(next_k - 1) as usize].prev_same_key = prev_k;
        } else if leaf_tag != 0 {
            let n_idx = (leaf_tag - 1) as usize;
            if self.nodes[n_idx].leaf_entry == (e_idx + 1) as u16 {
                self.nodes[n_idx].leaf_entry = prev_k;
            }
        }
        if prev_k != 0 {
            self.entries[(prev_k - 1) as usize].next_same_key = next_k;
        }

        self.len = self.len.saturating_sub(1);
        self.total_non_dwell_bytes = self.total_non_dwell_bytes.saturating_sub(byte_len);
        self.free_entry_slot(e_idx);

        // 4. Walk up ancestors from leaf_node to root reclaiming empty nodes and
        //    collapsing single-leaf parents so radix occupancy stays strictly compressed.
        if leaf_tag != 0 {
            let mut cur = (leaf_tag - 1) as usize;
            while cur != 0 {
                let parent_tag = self.nodes[cur].parent;
                let p_digit = self.nodes[cur].parent_digit as usize;
                let children_cnt = self.nodes[cur].child_count();

                if self.nodes[cur].leaf_entry == 0 && children_cnt == 0 {
                    if parent_tag != 0 {
                        let p_idx = (parent_tag - 1) as usize;
                        self.nodes[p_idx].children[p_digit] = 0;
                    }
                    self.free_node(cur);
                    if parent_tag == 0 {
                        break;
                    }
                    cur = (parent_tag - 1) as usize;
                    continue;
                }

                if self.nodes[cur].leaf_entry == 0 && children_cnt == 1 {
                    let mut sole_d = 0usize;
                    while sole_d < 3 && self.nodes[cur].children[sole_d] == 0 {
                        sole_d += 1;
                    }
                    let child_idx = (self.nodes[cur].children[sole_d] - 1) as usize;
                    if self.nodes[child_idx].leaf_entry != 0
                        && self.nodes[child_idx].child_count() == 0
                    {
                        let moved_head = self.nodes[child_idx].leaf_entry;
                        self.nodes[cur].children[sole_d] = 0;
                        self.nodes[cur].leaf_entry = moved_head;
                        self.set_chain_leaf_node(moved_head, cur);
                        self.free_node(child_idx);
                        if parent_tag == 0 {
                            break;
                        }
                        cur = (parent_tag - 1) as usize;
                        continue;
                    }
                }
                break;
            }
            // Also collapse root if root has no leaf and exactly 1 pure-leaf child
            if self.nodes[0].leaf_entry == 0 && self.nodes[0].child_count() == 1 {
                let mut sole_d = 0usize;
                while sole_d < 3 && self.nodes[0].children[sole_d] == 0 {
                    sole_d += 1;
                }
                let child_idx = (self.nodes[0].children[sole_d] - 1) as usize;
                if self.nodes[child_idx].leaf_entry != 0
                    && self.nodes[child_idx].child_count() == 0
                {
                    let moved_head = self.nodes[child_idx].leaf_entry;
                    self.nodes[0].children[sole_d] = 0;
                    self.nodes[0].leaf_entry = moved_head;
                    self.set_chain_leaf_node(moved_head, 0);
                    self.free_node(child_idx);
                }
            }
        }

        Some(key_digest)
    }

    /// Insert a verified `CommittedCell` into `.t3b` with automatic O(1) intrusive-freelist
    /// pool-full compaction when `#store == cap` or the radix pool approaches `node_cap`.
    /// Never hits `TrieFull` across unbounded unique key streams (F13(c)).
    pub fn insert_committed_cell_compacting(&mut self, cell: CommittedCell) -> usize {
        // Reserve enough radix headroom for worst-case depth split (`<= 34` nodes) and >= 1 entry
        let reserve_nodes = (T3B_MAX_RADIX_DEPTH + 4).min(self.node_cap / 2);
        while (self.len >= T3B_MAX_ENTRIES || self.free_node_capacity() < reserve_nodes)
            && self.len > 0
        {
            if self.prune_coldest_branch_o1().is_none() {
                break;
            }
        }
        self.insert_carrier(cell.key_digest, &cell.carrier, cell.dwell_m)
            .expect("compacted .t3b trie must never fail with TrieFull")
    }

    /// Insert a verified `CommittedCell` into `.t3b` (type-level firewall rejecting `AdapterFrame`).
    pub fn insert_committed_cell(&mut self, cell: CommittedCell) -> Option<usize> {
        self.insert_carrier(cell.key_digest, &cell.carrier, cell.dwell_m)
    }

    /// Insert an `OrderedCarrier` into `.t3b` using true ternary-radix branching (`depth <= 32`),
    /// omitting every `0_D` dwell (`0` bytes stored) while packing `+1`, `-1`, and `0_H` in exact order.
    pub fn insert_carrier(
        &mut self,
        key_digest: u64,
        carrier: &OrderedCarrier,
        dwell_m: u32,
    ) -> Option<usize> {
        let mut packed = [0u8; T3B_MAX_PACKED_BYTES];
        let mut sym_count = 0usize;
        let slice = carrier.as_slice();
        let mut i = 0;
        while i < slice.len() {
            match slice[i] {
                CarrierAtom::Zero(FibreZero::Dwell) => {
                    self.omitted_dwell_symbols += 1;
                }
                CarrierAtom::Contrast(LocalContrast::Pos) => {
                    if sym_count >= T3B_MAX_PACKED_BYTES * 4 {
                        return None;
                    }
                    packed[sym_count / 4] |= 0b01u8 << ((sym_count % 4) * 2);
                    sym_count += 1;
                }
                CarrierAtom::Contrast(LocalContrast::Neg) => {
                    if sym_count >= T3B_MAX_PACKED_BYTES * 4 {
                        return None;
                    }
                    packed[sym_count / 4] |= 0b10u8 << ((sym_count % 4) * 2);
                    sym_count += 1;
                }
                CarrierAtom::Zero(FibreZero::Hinge) => {
                    if sym_count >= T3B_MAX_PACKED_BYTES * 4 {
                        return None;
                    }
                    packed[sym_count / 4] |= 0b11u8 << ((sym_count % 4) * 2);
                    sym_count += 1;
                }
            }
            i += 1;
        }
        if dwell_m > 1 {
            self.omitted_dwell_symbols += (dwell_m - 1) as u64;
        }

        let entry_idx = self.alloc_entry_slot()?;
        let byte_len = sym_count.div_ceil(4);
        self.entries[entry_idx] = T3bEntry {
            occupied: true,
            key_digest,
            dwell_m,
            symbol_count: sym_count as u8,
            packed_bytes: packed,
            byte_len: byte_len as u8,
            prev_same_key: 0,
            next_same_key: 0,
            leaf_node: 0,
            cold_prev: 0,
            cold_next: 0,
            next_free: 0,
        };

        // Insert into ternary-radix trie with lazy leaf splitting (depth <= 32)
        let entry_tag = (entry_idx + 1) as u16;
        let mut curr = 0usize;
        let mut depth = 0usize;
        loop {
            let existing = self.nodes[curr].leaf_entry;
            let has_children = self.nodes[curr].child_count() > 0;

            if existing == 0 && !has_children {
                self.nodes[curr].leaf_entry = entry_tag;
                self.entries[entry_idx].leaf_node = (curr + 1) as u16;
                break;
            }

            if existing != 0 {
                let existing_idx = (existing - 1) as usize;
                let existing_key = self.entries[existing_idx].key_digest;
                if existing_key == key_digest || depth >= T3B_MAX_RADIX_DEPTH {
                    self.entries[entry_idx].prev_same_key = existing;
                    self.entries[existing_idx].next_same_key = entry_tag;
                    self.nodes[curr].leaf_entry = entry_tag;
                    self.entries[entry_idx].leaf_node = (curr + 1) as u16;
                    break;
                }
                let old_digit = ternary_digit(existing_key, depth);
                let Some(old_child) = self.alloc_node() else {
                    self.free_entry_slot(entry_idx);
                    return None;
                };
                self.nodes[curr].leaf_entry = 0;
                self.nodes[curr].children[old_digit] = (old_child + 1) as u16;
                self.nodes[old_child].parent = (curr + 1) as u16;
                self.nodes[old_child].parent_digit = old_digit as u8;
                self.nodes[old_child].leaf_entry = existing;
                self.set_chain_leaf_node(existing, old_child);
            }

            if depth >= T3B_MAX_RADIX_DEPTH {
                let prev_head = self.nodes[curr].leaf_entry;
                self.entries[entry_idx].prev_same_key = prev_head;
                if prev_head != 0 {
                    self.entries[(prev_head - 1) as usize].next_same_key = entry_tag;
                }
                self.nodes[curr].leaf_entry = entry_tag;
                self.entries[entry_idx].leaf_node = (curr + 1) as u16;
                break;
            }

            let d = ternary_digit(key_digest, depth);
            let next = self.nodes[curr].children[d];
            if next == 0 {
                let Some(new_child) = self.alloc_node() else {
                    self.free_entry_slot(entry_idx);
                    return None;
                };
                self.nodes[curr].children[d] = (new_child + 1) as u16;
                self.nodes[new_child].parent = (curr + 1) as u16;
                self.nodes[new_child].parent_digit = d as u8;
                self.nodes[new_child].leaf_entry = entry_tag;
                self.entries[entry_idx].leaf_node = (new_child + 1) as u16;
                break;
            }
            curr = (next - 1) as usize;
            depth += 1;
        }

        self.push_cold_tail(entry_idx);
        self.len += 1;
        self.total_non_dwell_bytes += byte_len;
        Some(entry_idx)
    }

    /// True `O(depth <= 32)` ternary-radix lookup respecting a 0-alloc `R \ s` bitmask overlay,
    /// returning `(Option<&T3bEntry>, hops_taken)`.
    pub fn lookup_with_overlay_counted(
        &self,
        key_digest: u64,
        overlay: &T3bMaskOverlay,
    ) -> (Option<&T3bEntry>, usize) {
        let mut curr = 0usize;
        let mut depth = 0usize;
        let mut hops = 0usize;

        loop {
            hops += 1;
            let leaf = self.nodes[curr].leaf_entry;
            if leaf != 0 {
                let mut cur_entry = leaf;
                while cur_entry != 0 {
                    let idx = (cur_entry - 1) as usize;
                    let e = &self.entries[idx];
                    if e.occupied && e.key_digest == key_digest && !overlay.is_masked(idx) {
                        return (Some(e), hops);
                    }
                    cur_entry = e.prev_same_key;
                }
            }
            if depth >= T3B_MAX_RADIX_DEPTH {
                return (None, hops);
            }
            let d = ternary_digit(key_digest, depth);
            let next = self.nodes[curr].children[d];
            if next == 0 {
                return (None, hops);
            }
            curr = (next - 1) as usize;
            depth += 1;
        }
    }

    /// Resonance lookup (newest-beat-first) respecting a 0-alloc `R \ s` bitmask overlay.
    #[inline]
    pub fn lookup_with_overlay(
        &self,
        key_digest: u64,
        overlay: &T3bMaskOverlay,
    ) -> Option<&T3bEntry> {
        self.lookup_with_overlay_counted(key_digest, overlay).0
    }

    /// Count active (unmasked) retained entries under `overlay`.
    pub fn active_count(&self, overlay: &T3bMaskOverlay) -> usize {
        let mut count = 0;
        let mut i = 0;
        while i < self.entry_bump {
            if self.entries[i].occupied && !overlay.is_masked(i) {
                count += 1;
            }
            i += 1;
        }
        count
    }

    /// Structural digest over active (unmasked) `.t3b` entries.
    pub fn active_digest(&self, overlay: &T3bMaskOverlay) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        let mut i = 0;
        while i < self.entry_bump {
            if self.entries[i].occupied && !overlay.is_masked(i) {
                h ^= self.entries[i].key_digest;
                h = h.wrapping_mul(0x100000001b3);
                h ^= self.entries[i].dwell_m as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
            i += 1;
        }
        h
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t3b_zero_dwell_bytes_radix_hops_and_zero_alloc_overlay() {
        let mut trie = T3bTrie::new();
        let c1 = OrderedCarrier::from_slice(&[
            CarrierAtom::POS,
            CarrierAtom::HINGE,
            CarrierAtom::DWELL,
            CarrierAtom::NEG,
        ])
        .unwrap();
        let c2 = OrderedCarrier::from_slice(&[
            CarrierAtom::NEG,
            CarrierAtom::HINGE,
            CarrierAtom::POS,
        ])
        .unwrap();

        let idx0 = trie
            .insert_committed_cell(CommittedCell {
                key_digest: 0x1111,
                carrier: c1,
                dwell_m: 10_000,
            })
            .unwrap();
        let _idx1 = trie
            .insert_committed_cell(CommittedCell {
                key_digest: 0x2222,
                carrier: c2,
                dwell_m: 0,
            })
            .unwrap();
        assert_eq!(trie.stored_dwell_bytes(), 0);
        assert!(trie.omitted_dwell_symbols() >= 10_000);
        assert_eq!(trie.stored_non_dwell_bytes(), 2);

        let mut keys = [0u64; 96];
        keys[0] = 0x1111;
        keys[1] = 0x2222;
        let mut k = 2usize;
        while k < 96 {
            let dig = (k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xA020_0000;
            keys[k] = dig;
            trie.insert_committed_cell(CommittedCell {
                key_digest: dig,
                carrier: c2,
                dwell_m: 0,
            })
            .unwrap();
            k += 1;
        }

        let mut ov = T3bMaskOverlay::empty();
        let mut max_hops = 0usize;
        let mut total_hops = 0usize;
        let mut j = 0usize;
        while j < 96 {
            let (hit, hops) = trie.lookup_with_overlay_counted(keys[j], &ov);
            assert!(hit.is_some());
            if hops > max_hops {
                max_hops = hops;
            }
            total_hops += hops;
            j += 1;
        }
        assert!(max_hops <= T3B_MAX_RADIX_DEPTH);
        assert!(total_hops / 96 < 96 / 2);

        let expected_c1 =
            OrderedCarrier::from_slice(&[CarrierAtom::POS, CarrierAtom::HINGE, CarrierAtom::NEG])
                .unwrap();
        assert_eq!(
            trie.lookup_with_overlay(0x1111, &ov)
                .unwrap()
                .decode_non_dwell_carrier(),
            expected_c1
        );
        let full_digest = trie.active_digest(&ov);
        ov.mask_out(idx0);
        assert_eq!(trie.active_count(&ov), 95);
        assert!(trie.lookup_with_overlay(0x1111, &ov).is_none());
        assert_ne!(trie.active_digest(&ov), full_digest);
        ov.restore(idx0);
        assert_eq!(trie.active_count(&ov), 96);
        assert_eq!(trie.active_digest(&ov), full_digest);
    }

    #[test]
    fn t3b_intrusive_freelist_compaction_10000_unique_keys_in_256_node_cap() {
        let mut trie = T3bTrie::with_node_cap(T3B_COMPACTION_NODE_CAP);
        let carrier = OrderedCarrier::from_slice(&[
            CarrierAtom::POS,
            CarrierAtom::HINGE,
            CarrierAtom::NEG,
        ])
        .unwrap();

        let mut last_keys = [0u64; 32];
        let mut k = 0u64;
        while k < 10_240 {
            let dig = (k + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x517C_C1B7_2722_0A95;
            let _slot = trie.insert_committed_cell_compacting(CommittedCell {
                key_digest: dig,
                carrier,
                dwell_m: (k % 3) as u32,
            });
            if k >= 10_240 - 32 {
                last_keys[(k - (10_240 - 32)) as usize] = dig;
            }
            assert!(trie.radix_node_count() <= T3B_COMPACTION_NODE_CAP);
            k += 1;
        }

        assert!(trie.compaction_folds() >= 10_000);
        assert!(trie.recycled_entry_slots() >= 10_000);
        assert!(trie.recycled_node_slots() > 0);
        assert_eq!(trie.stored_dwell_bytes(), 0);

        let ov = T3bMaskOverlay::empty();
        let mut i = 0;
        while i < 32 {
            let (hit, hops) = trie.lookup_with_overlay_counted(last_keys[i], &ov);
            assert!(hit.is_some());
            assert!(hops <= T3B_MAX_RADIX_DEPTH);
            i += 1;
        }
    }
}
