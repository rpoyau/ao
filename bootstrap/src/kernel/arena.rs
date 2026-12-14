//! Per-owner destination-passing cells. Capacities count real 64-byte
//! slots. The separate two-word dwell register file never enters the slab.
use super::{emit, store::Trie};
use core::arch::{asm, x86_64::__cpuid_count};
use core::mem::{align_of, offset_of, size_of};
use core::sync::atomic::{AtomicUsize, Ordering};

const RETAINED: u8 = 2;
const OPEN: u8 = 4;
const M_LO_31: u64 = 0x1555555555555555;
const LIMIT: usize = 128;
const END: usize = 2 * LIMIT;

#[repr(C, align(64))]
struct Cell {
    trit_lanes: u16,
    phase_flags: [u8; 2],
    rank: u16,
    reserved_0: u16,
    leaf_count: u32,
    lineage_count: u32,
    cut_epoch: u32,
    rel_addr: u32,
    sha256_lo: u64,
    slot0_or_left: u64,
    slot1_or_right: u64,
    slot2_or_hinge: u64,
    sha256_hi_or_w3: u64,
}

const FIELDS: [usize; 13] = [
    offset_of!(Cell, trit_lanes),
    offset_of!(Cell, phase_flags),
    offset_of!(Cell, rank),
    offset_of!(Cell, reserved_0),
    offset_of!(Cell, leaf_count),
    offset_of!(Cell, lineage_count),
    offset_of!(Cell, cut_epoch),
    offset_of!(Cell, rel_addr),
    offset_of!(Cell, sha256_lo),
    offset_of!(Cell, slot0_or_left),
    offset_of!(Cell, slot1_or_right),
    offset_of!(Cell, slot2_or_hinge),
    offset_of!(Cell, sha256_hi_or_w3),
];
const _: () = {
    assert!(size_of::<Cell>() == 64);
    assert!(align_of::<Cell>() == 64);
    let expected = [0, 2, 4, 6, 8, 12, 16, 20, 24, 32, 40, 48, 56];
    let mut i = 0;
    while i < FIELDS.len() {
        assert!(FIELDS[i] == expected[i]);
        i += 1;
    }
};

impl Cell {
    const ZERO: Self = Self {
        trit_lanes: 0,
        phase_flags: [0; 2],
        rank: 0,
        reserved_0: 0,
        leaf_count: 0,
        lineage_count: 0,
        cut_epoch: 0,
        rel_addr: 0,
        sha256_lo: 0,
        slot0_or_left: 0,
        slot1_or_right: 0,
        slot2_or_hinge: 0,
        sha256_hi_or_w3: 0,
    };
    fn atom(sign: u8, addr: u32, epoch: u32, flags: u8) -> Self {
        Self {
            trit_lanes: sign as u16,
            phase_flags: [sign, flags],
            leaf_count: 1,
            cut_epoch: epoch,
            rel_addr: addr,
            slot0_or_left: (1 << 62) | sign as u64,
            ..Self::ZERO
        }
    }
    fn counts(&self) -> (u32, u32) {
        if self.rank == 0 {
            (
                u32::from(self.phase_flags[0] == 1),
                u32::from(self.phase_flags[0] == 2),
            )
        } else {
            (
                self.slot2_or_hinge as u32,
                (self.slot2_or_hinge >> 32) as u32,
            )
        }
    }
}

pub(super) fn supported() -> bool {
    // x86-64 Linux, POPCNT and BMI1. No dependency on std feature detection.
    (__cpuid_count(1, 0).ecx & (1 << 23)) != 0 && (__cpuid_count(7, 0).ebx & 8) != 0
}

#[inline(never)]
fn native_counts(word: u64) -> [i64; 3] {
    let lo = word & M_LO_31;
    let hi = (word >> 1) & M_LO_31;
    let (plus, minus, hinge): (i64, i64, i64);
    // Caller established CPU features. All three outputs are distinct,
    // early-clobber registers. The top two tag bits are never counted.
    unsafe {
        asm!(
            "andn {plus}, {hi}, {lo}",
            "andn {minus}, {lo}, {hi}",
            "and {lo}, {hi}",
            "popcnt {plus}, {plus}",
            "popcnt {minus}, {minus}",
            "popcnt {lo}, {lo}",
            lo=inout(reg)lo=>hinge, hi=in(reg)hi,
            plus=out(reg)plus, minus=out(reg)minus,
            options(nostack,nomem,pure),
        );
    }
    [plus, minus, hinge]
}
pub(super) fn lanes(word: u64, mode: u64) -> [i64; 4] {
    let [plus, minus, hinge] = match mode {
        0 => {
            let mut hist = [0; 4];
            for i in 0..31 {
                hist[((word >> (2 * i)) & 3) as usize] += 1;
            }
            [hist[1], hist[2], hist[3]]
        }
        1 => {
            let l = word & M_LO_31;
            let h = (word >> 1) & M_LO_31;
            let common = (l & h).count_ones() as i64;
            [
                l.count_ones() as i64 - common,
                h.count_ones() as i64 - common,
                common,
            ]
        }
        _ => native_counts(word),
    };
    [plus + minus + hinge, plus, minus, hinge]
}

pub(super) fn audit(out: &mut [i64]) -> usize {
    if !supported() {
        return 0;
    }
    let mut vectors = 0;
    let mut agrees = |w| {
        vectors += 1;
        lanes(w, 0) == lanes(w, 2) && lanes(w, 1) == lanes(w, 2)
    };
    for w in 0..256 {
        if !agrees(w) || !agrees(w << 54) {
            return 0;
        }
    }
    for trit in 1..=3 {
        for i in 0..31 {
            if !agrees(trit << (2 * i)) {
                return 0;
            }
        }
        if !agrees(trit * M_LO_31) {
            return 0;
        }
    }
    let mut refused = 0;
    for i in 1..=3 {
        refused += i64::from(lanes(0, 2)[i] != 1);
    }
    let mut sink = [0; 4];
    refused += i64::from(super::project(6, 2, &[i64::MIN], &mut sink) == 0);
    emit(
        out,
        &[
            size_of::<Cell>() as i64,
            align_of::<Cell>() as i64,
            FIELDS.len() as i64,
            vectors,
            refused,
        ],
    )
}

// The packed cursor has an epoch in the high half and a scratch index
// in the low half. The cut commits a precomputed pair in one aligned store.
#[repr(C, align(64))]
struct Owner {
    cells: [Cell; END],
    position: u64,
    home: u32,
    cap: usize,
    high: usize,
    writes: usize,
    sheds: usize,
    burns: usize,
}

impl Owner {
    fn new(home: u32, cap: usize) -> Self {
        Self {
            cells: [const { Cell::ZERO }; END],
            position: END as u64,
            home,
            cap,
            high: 0,
            writes: 0,
            sheds: 0,
            burns: 0,
        }
    }
    fn prefault(&mut self) {
        // Traverse every cache line at the final address before the first
        // cut. This also covers partially occupied pages at either end.
        for cell in &mut self.cells {
            unsafe {
                core::ptr::write_volatile(&mut cell.reserved_0, 0);
            }
        }
    }
    fn epoch(&self) -> u32 {
        (self.position >> 32) as u32
    }
    fn scratch(&self) -> usize {
        self.position as u32 as usize
    }
    fn bump(&mut self, word: u64) -> Option<usize> {
        let dst = self.scratch().checked_sub(1)?;
        if dst < LIMIT {
            return None;
        }
        self.position -= 1;
        self.cells[dst] = Cell {
            phase_flags: [OPEN, 0],
            trit_lanes: 3,
            leaf_count: 1,
            cut_epoch: self.epoch(),
            rel_addr: self.home,
            slot0_or_left: word,
            ..Cell::ZERO
        };
        Some(dst)
    }
    #[inline(always)]
    fn burn(&mut self, ready: u64) {
        unsafe {
            core::ptr::write_volatile(&mut self.position, ready);
        }
        self.burns += 1;
    }
    fn child(&self, offset: u64, frame: u32) -> Option<&Cell> {
        if offset % 64 != 0 || offset >= 64 * self.cap as u64 {
            return None;
        }
        let c = &self.cells[offset as usize / 64];
        if c.phase_flags[1] & RETAINED == 0
            || c.phase_flags[0] == OPEN
            || c.rel_addr != self.home
            || c.cut_epoch != frame
        {
            return None;
        }
        Some(c)
    }
    fn branch(&mut self, dst: usize, i: usize, j: usize) -> Option<()> {
        if dst >= self.cap || i >= dst || j >= dst {
            return None;
        }
        let (li, ri) = ((64 * i) as u64, (64 * j) as u64);
        let a = self.child(li, self.epoch())?;
        let b = self.child(ri, self.epoch())?;
        let (ap, am) = a.counts();
        let (bp, bm) = b.counts();
        let rank = 1 + a.rank.max(b.rank);
        if rank > 32 {
            return None;
        }
        self.cells[dst] = Cell {
            trit_lanes: 3,
            phase_flags: [3, RETAINED],
            rank,
            leaf_count: a.leaf_count.checked_add(b.leaf_count)?,
            lineage_count: a.lineage_count.checked_add(b.lineage_count)?,
            cut_epoch: self.epoch(),
            rel_addr: self.home,
            slot0_or_left: li,
            slot1_or_right: ri,
            slot2_or_hinge: ap.checked_add(bp)? as u64 | ((am.checked_add(bm)? as u64) << 32),
            ..Cell::ZERO
        };
        self.writes += 1;
        Some(())
    }
    // A completed pair certifies a frame. Its octave summary stores all
    // active lanes inline and discards both relative links.
    fn enclose(&mut self, dst: usize, root: usize, radix: u32, mode: u64) -> Option<()> {
        let r = self.child((root * 64) as u64, self.epoch())?;
        let (p, m) = r.counts();
        if r.lineage_count == 0
            || r.leaf_count > 62
            || (radix != 4 && radix != 8)
            || r.rel_addr >> 29 >= 7
        {
            return None;
        }
        let mut words = [0u64; 2];
        for i in 0..p + m {
            let bit = if i < p { 1 } else { 2 };
            words[i as usize / 31] |= bit << (2 * (i % 31));
        }
        let a = lanes(words[0], mode);
        let b = lanes(words[1], mode);
        if a[1] + b[1] != p as i64 || a[2] + b[2] != m as i64 {
            return None;
        }
        self.cells[dst] = Cell {
            phase_flags: [3, RETAINED],
            trit_lanes: 3,
            leaf_count: r.leaf_count,
            lineage_count: r.lineage_count,
            rel_addr: ((r.rel_addr >> 29) + 1) << 29 | (((r.rel_addr >> 2) / radix) << 2) | 1,
            cut_epoch: self.epoch(),
            slot0_or_left: words[0] | (1 << 62),
            slot1_or_right: words[1],
            ..Cell::ZERO
        };
        self.writes += 1;
        Some(())
    }

    // Two granted frames per SELF. Evict the whole old frame by advancing
    // the frame index. Every new node is constructed at its final address.
    fn commit(&mut self, message: Cell, mode: u64) -> Option<usize> {
        if message.cut_epoch != self.epoch()
            || message.rank != 0
            || message.phase_flags[0] == OPEN
            || !neighbor(self.home, message.rel_addr)
        {
            return None;
        }
        let k = self.epoch() as usize;
        let width = 2.min(self.cap);
        let frame = k % width;
        let begin = frame * self.cap / width;
        let end = (frame + 1) * self.cap / width;
        if k >= width {
            if self.cells[begin].cut_epoch as usize + width != k {
                return None;
            }
            self.sheds += 1;
        }
        let leaves = (end - begin + 1) / 2;
        let sign = message.phase_flags[0];
        for n in 0..leaves {
            let phase = if n % 2 == 0 { sign } else { 3 - sign };
            let mut c = Cell::atom(phase, self.home, k as u32, RETAINED);
            c.lineage_count = u32::from(n == 0 && k >= width);
            self.cells[begin + n] = c;
            self.writes += 1;
        }
        // Pair the two oldest uncombined nodes. Queue and result share the
        // destination slice, including non-power-of-two leaf counts.
        let mut next = begin + leaves;
        for n in 0..leaves - 1 {
            let left = begin + 2 * n;
            self.branch(next, left, left + 1)?;
            next += 1;
        }
        let root = &self.cells[next - 1];
        let (p, m) = root.counts();
        if p + m != leaves as u32 || root.leaf_count != p + m {
            return None;
        }
        if next < end {
            if root.lineage_count != 0 {
                self.enclose(next, next - 1, if k % 2 == 0 { 4 } else { 8 }, mode)?;
            } else {
                self.cells[next] = Cell::atom(sign, self.home, k as u32, RETAINED);
                self.writes += 1;
            }
        }
        self.high = self.high.max(end);
        Some(end - begin)
    }
    fn dangling(&self) -> usize {
        let mut bad = 0;
        for c in &self.cells[..self.high] {
            if c.rank > 0 {
                for offset in [c.slot0_or_left, c.slot1_or_right] {
                    bad += usize::from(self.child(offset, c.cut_epoch).is_none());
                }
            }
        }
        bad
    }
}

fn neighbor(home: u32, remote: u32) -> bool {
    home & 3 == 1
        && remote & 3 == 2
        && home >> 29 == remote >> 29
        && home >> 6 & 0xfffff == remote >> 6 & 0xfffff
        && ((home ^ remote) >> 2 & 15).count_ones() == 1
}

// Only flat, linear (non-Copy) values enter the channel. Reader and writer
// tickets monotonically increase, including on ring wrap.
struct Link {
    slots: [core::cell::UnsafeCell<Cell>; 2],
    head: AtomicUsize,
    tail: AtomicUsize,
}
struct Producer<'a>(&'a Link);
struct Consumer<'a>(&'a Link);
// SAFETY: split issues one non-Clone endpoint of each kind. Release/acquire
// transfers exclusive access to a slot, first to reader, then to writer.
unsafe impl Sync for Link {}
impl Link {
    fn new() -> Self {
        Self {
            slots: [const { core::cell::UnsafeCell::new(Cell::ZERO) }; 2],
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
        }
    }
    fn split(&mut self) -> (Producer<'_>, Consumer<'_>) {
        (Producer(self), Consumer(self))
    }
}
impl Producer<'_> {
    fn send(&mut self, home: u32, dest: u32, phase: u8, cut: u32) -> Option<()> {
        if !(1..=2).contains(&phase) {
            return None;
        }
        self.transfer(Cell::atom(phase, home, cut, 0), dest)
    }
    fn transfer(&mut self, mut message: Cell, dest: u32) -> Option<()> {
        if message.rank != 0 || message.rel_addr & 3 != 1 {
            return None;
        }
        message.rel_addr = message.rel_addr & !3 | 2;
        if !neighbor(dest, message.rel_addr) {
            return None;
        }
        let link = self.0;
        let at = link.tail.load(Ordering::Relaxed);
        if at.wrapping_sub(link.head.load(Ordering::Acquire)) >= link.slots.len() {
            return None;
        }
        // SAFETY: consumer released this slot before incrementing head.
        unsafe {
            link.slots[at % 2].get().write(message);
        }
        link.tail.store(at.wrapping_add(1), Ordering::Release);
        Some(())
    }
}
impl Consumer<'_> {
    fn receive(&mut self) -> Option<Cell> {
        let link = self.0;
        let at = link.head.load(Ordering::Relaxed);
        if link.tail.load(Ordering::Acquire) == at {
            return None;
        }
        // SAFETY: publication of tail fences the matching producer write.
        let frame = unsafe { link.slots[at % 2].get().replace(Cell::ZERO) };
        link.head.store(at.wrapping_add(1), Ordering::Release);
        Some(frame)
    }
}

// A reflected order puts adjacent centers one axis apart. Pair consecutive
// groups bottom-up. Across n leaves there are exactly n-1 contact checks.
fn pyramid(n: usize) -> Option<(usize, usize)> {
    fn index(mut gray: u8) -> u8 {
        gray ^= gray >> 1;
        gray ^= gray >> 2;
        gray ^ (gray >> 4)
    }
    let mut points = [0u8; LIMIT];
    let mut merged = [0u8; LIMIT];
    let mut tests = 0;
    for (i, v) in points[..n].iter_mut().enumerate() {
        let k = (n - i - 1) as u8;
        *v = k ^ (k >> 1);
    }
    let mut size = 1;
    while size < n {
        for left in (0..n).step_by(2 * size) {
            let mid = (left + size).min(n);
            let end = (left + 2 * size).min(n);
            let (mut a, mut b) = (left, mid);
            for x in &mut merged[left..end] {
                let take_left = if b == end {
                    true
                } else if a == mid {
                    false
                } else {
                    tests += 1;
                    index(points[a]) < index(points[b])
                };
                if take_left {
                    *x = points[a];
                    a += 1;
                } else {
                    *x = points[b];
                    b += 1;
                }
            }
        }
        points[..n].copy_from_slice(&merged[..n]);
        size *= 2;
    }
    let mut contacts = 0;
    size = 1;
    while size < n {
        for seam in (size..n).step_by(2 * size) {
            tests += 1;
            if (points[seam - 1] ^ points[seam]).count_ones() != 1 {
                return None;
            }
            contacts += 1;
        }
        size *= 2;
    }
    Some((contacts, tests))
}

// Seed a ternary store, including the final digit of the maximum-depth
// path, then exercise eviction and the structural counterfactual.
fn probe_store() -> Option<(usize, usize)> {
    let mut table = Trie::<LIMIT>::new();
    let deepest = 3u64.pow(31);
    if !table.put(deepest, 0, 0) || table.len() != 0 {
        return None;
    }
    for key in 0..LIMIT as u64 {
        if !table.put(key, key as i64 + 1, (key % 4) as u32) {
            return None;
        }
    }
    if !table.put(deepest, -1, 2)
        || table.get(0) != 0
        || table.get(4) != 5
        || table.len() != LIMIT
        || table.get(deepest) != -1
    {
        return None;
    }
    let entries = table.len();
    let view = table.without(4);
    if view.get(4) != 0 || view.get(deepest) != -1 || view.len() + 1 != entries {
        return None;
    }
    let growth = table.len().checked_sub(entries)?;
    if table.get(4) != 5 || !table.put(deepest, 0, 0) || table.len() != LIMIT - 1 {
        return None;
    }
    Some((growth, table.sheds))
}

fn walk(cuts: usize, centers: usize, cap: usize, mode: u64) -> Option<[i64; 10]> {
    if mode == 2 && !supported() {
        return None;
    }
    let (contacts, tests) = pyramid(centers)?;
    let (overlay_alloc, store_sheds) = probe_store()?;
    let (mut a, mut b) = (Owner::new(1, cap), Owner::new(5, cap));
    let (mut ab, mut ba) = (Link::new(), Link::new());
    let (mut tx_a, mut rx_b) = ab.split();
    let (mut tx_b, mut rx_a) = ba.split();
    a.prefault();
    b.prefault();
    let mut slots = 0;
    let mut peak = 0;
    let mut regs = [0u64; 2];
    for cut in 0..cuts {
        // The flat 0_D register workload uses two tagged words per cut.
        let shift = 2 * (cut % 31);
        regs[0] = (1 << 62) | (1 << shift);
        regs[1] = (1 << 62) | (2 << shift);
        peak = peak.max(core::mem::size_of_val(&regs));
        let plus = lanes(regs[0], mode);
        let minus = lanes(regs[1], mode);
        if plus != [1, 1, 0, 0] || minus != [1, 0, 1, 0] {
            return None;
        }
        tx_a.send(a.home, b.home, plus[1] as u8, cut as u32)?;
        tx_b.send(b.home, a.home, 2 * minus[2] as u8, cut as u32)?;
        slots += a.commit(rx_a.receive()?, mode)?;
        slots += b.commit(rx_b.receive()?, mode)?;
        let ready = ((cut as u64 + 1) << 32) | END as u64;
        for owner in [&mut a, &mut b] {
            let flash = owner.bump(regs[cut % 2])?;
            if owner.cells[flash].phase_flags != [OPEN, 0]
                || owner.child((64 * flash) as u64, owner.epoch()).is_some()
            {
                return None;
            }
            owner.burn(ready);
            if owner.scratch() != END || owner.epoch() != cut as u32 + 1 {
                return None;
            }
        }
    }
    let sheds = a.sheds + b.sheds;
    let extra = (a.writes + b.writes).checked_sub(slots)?;
    let dangling = a.dangling() + b.dangling();
    if dangling != 0 || extra != 0 || a.high != b.high || contacts + 1 != centers {
        return None;
    }
    let width = cap.min(2);
    if mode == 0 {
        let expired = cuts.saturating_sub(width);
        if sheds != 2 * expired || a.high != cuts.min(width) * cap / width {
            return None;
        }
    } else if mode == 1 {
        let mut count = [0usize; 3];
        count[0] = 1;
        let mut lost = 0;
        for _ in 0..cuts {
            lost += count[width];
            count[width] += count[width - 1];
            for i in (1..width).rev() {
                count[i] = count[i - 1];
            }
            count[0] = 0;
        }
        if sheds != lost * 2 {
            return None;
        }
    }
    Some([
        peak as i64,
        (a.high * size_of::<Cell>()) as i64,
        sheds as i64,
        extra as i64,
        dangling as i64,
        overlay_alloc as i64,
        contacts as i64,
        tests as i64,
        (a.burns + b.burns) as i64,
        store_sheds as i64,
    ])
}
pub(super) fn dimer(cuts: usize, centers: usize, cap: usize, mode: u64, out: &mut [i64]) -> usize {
    if let Some(metrics) = walk(cuts, centers, cap, mode) {
        emit(out, &metrics)
    } else {
        0
    }
}

// The compiler supplies the sink at the statement, before any arena
// storage is reserved. The ELF's initially zeroed RW segment and the
// reference driver's zeroed state share this exact representation.
#[repr(C)]
pub struct Dps {
    owner: Owner,
    pipe: Link,
    cursor: usize,
    limit: usize,
}
impl Dps {
    pub fn begin(&mut self) {
        let a = &mut self.owner;
        if a.cap == 0 {
            a.home = 1;
            a.cap = LIMIT;
            a.position = END as u64;
            a.prefault();
            // The channel must be resident before the first transfer.
            for slot in &mut self.pipe.slots {
                unsafe {
                    core::ptr::write_volatile(&mut slot.get_mut().reserved_0, 0);
                }
            }
        } else {
            let next = a.epoch().wrapping_add(1);
            a.burn(((next as u64) << 32) | END as u64);
        }
        self.cursor = 0;
        self.limit = 0;
    }

    fn reserve(&mut self, sink: i64) -> Option<usize> {
        let a = &mut self.owner;
        match sink & 3 {
            0 => {
                let index = a.scratch().checked_sub(1)?;
                if index < LIMIT {
                    return None;
                }
                a.position -= 1;
                Some(index)
            }
            1 => {
                // Upper bits carry a finite window, zero means one cut.
                let width = (sink as usize >> 2).max(1);
                if width > LIMIT {
                    return None;
                }
                if self.limit == 0 {
                    let frame = a.epoch() as usize % width;
                    self.cursor = frame * LIMIT / width;
                    self.limit = (frame + 1) * LIMIT / width;
                }
                if self.cursor >= self.limit {
                    return None;
                }
                let index = self.cursor;
                self.cursor += 1;
                a.high = a.high.max(self.cursor);
                Some(index)
            }
            _ => None,
        }
    }

    // A flat frame has no offsets. Both region cursors choose the
    // destination before construction. A channel instead consumes a
    // non-Copy frame and publishes it by release/acquire.
    fn flat(
        &mut self,
        sink: i64,
        words: [u64; 4],
        n: u32,
        lines: u32,
        phase: u8,
    ) -> Option<[u64; 4]> {
        let kind = sink & 3;
        if phase == OPEN && kind == 1 {
            return None;
        }
        let home = self.owner.home;
        let epoch = self.owner.epoch();
        let frame = || Cell {
            trit_lanes: words[0] as u16,
            phase_flags: [phase, if kind == 1 { RETAINED } else { 0 }],
            leaf_count: n,
            lineage_count: lines,
            cut_epoch: epoch,
            rel_addr: home,
            slot0_or_left: words[0],
            slot1_or_right: words[1],
            slot2_or_hinge: words[2],
            sha256_hi_or_w3: words[3],
            ..Cell::ZERO
        };
        let incoming;
        let cell = if kind == 2 {
            let remote = home ^ 4;
            let (mut port, mut peer) = self.pipe.split();
            port.transfer(frame(), remote)?;
            incoming = peer.receive()?;
            if !neighbor(remote, incoming.rel_addr) {
                return None;
            }
            &incoming
        } else {
            let dst = self.reserve(sink)?;
            self.owner.cells[dst] = frame();
            self.owner.writes += 1;
            &self.owner.cells[dst]
        };
        if cell.rank != 0
            || cell.cut_epoch != epoch
            || cell.leaf_count != n
            || cell.lineage_count != lines
            || cell.phase_flags[0] != phase
            || (cell.phase_flags[1] & RETAINED != 0) != (kind == 1)
        {
            return None;
        }
        Some([
            cell.slot0_or_left,
            cell.slot1_or_right,
            cell.slot2_or_hinge,
            cell.sha256_hi_or_w3,
        ])
    }

    // Carrier projections lack an ordering. Pack their signed runs in a
    // canonical order without inventing additional certified returns.
    // Unseated crossings occupy independent E2_OPEN cells.
    pub fn wave(&mut self, sink: i64, counts: [i64; 5], mode: u64) -> Option<()> {
        let [p, m, o, lines, n] = counts;
        if counts.iter().any(|&x| x < 0 || x > u32::MAX as i64)
            || n < p + m + o
            || n > LIMIT as i64 * 124
            || (sink & 3 == 1 && o > 0)
            || (mode == 2 && !supported())
        {
            return None;
        }
        if n == 0 {
            return Some(());
        }
        let mut totals = [0; 4];
        let signed = n - o;
        for (start, end, flash) in [(0, signed, false), (signed, n, true)] {
            for first in (start..end).step_by(124) {
                let len = (end - first).min(124) as usize;
                let mut words = [1u64 << 62, 0, 0, 0];
                for j in 0..len {
                    let i = first + j as i64;
                    let digit = if i < p {
                        1
                    } else if i < p + m {
                        2
                    } else {
                        3
                    };
                    words[j / 31] |= digit << (2 * (j % 31));
                }
                let phase = if flash {
                    OPEN
                } else if p == n {
                    1
                } else if m == n {
                    2
                } else {
                    3
                };
                // Rank-zero registers never touch either arena cursor.
                if sink & 3 != 0 || flash || len > 31 || lines > 0 {
                    words = self.flat(
                        sink,
                        words,
                        len as u32,
                        if first == 0 { lines as u32 } else { 0 },
                        phase,
                    )?;
                }
                for word in words {
                    let bins = lanes(word, mode);
                    for i in 0..4 {
                        totals[i] += bins[i];
                    }
                }
            }
        }
        (totals == [n, p, m, n - p - m]).then_some(())
    }

    pub fn text(&mut self, sink: i64, text: &mut [u8]) -> Option<()> {
        for part in text.chunks_mut(24) {
            let mut words = [(1u64 << 62) | part.len() as u64, 0, 0, 0];
            for (j, &byte) in part.iter().enumerate() {
                words[1 + j / 8] |= (byte as u64) << (8 * (j % 8));
            }
            let received = self.flat(sink, words, part.len() as u32, 0, 3)?;
            for (j, byte) in part.iter_mut().enumerate() {
                *byte = (received[1 + j / 8] >> (8 * (j % 8))) as u8;
            }
        }
        Some(())
    }

    pub fn numbers(&mut self, sink: i64, words: &mut [i64]) -> Option<()> {
        for part in words.chunks_mut(3) {
            let mut payload = [(2u64 << 62) | part.len() as u64, 0, 0, 0];
            for (j, &value) in part.iter().enumerate() {
                payload[j + 1] = value as u64;
            }
            let received = self.flat(sink, payload, part.len() as u32, 0, 3)?;
            for (j, value) in part.iter_mut().enumerate() {
                *value = received[j + 1] as i64;
            }
        }
        Some(())
    }
}

pub fn trits(input: &[u8], mode: u64) -> Option<[i64; 4]> {
    if mode == 2 && !supported() {
        return None;
    }
    let mut answer = [0; 4];
    for digits in input.chunks(31) {
        let mut word = 1u64 << 62;
        for (i, t) in digits.iter().enumerate() {
            let bits = match t {
                b'0' => 0,
                b'+' => 1,
                b'-' => 2,
                b'H' => 3,
                _ => return None,
            };
            word |= bits << (2 * i);
        }
        let bins = lanes(word, mode);
        for i in 0..4 {
            answer[i] += bins[i];
        }
    }
    Some(answer)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_grants_evict_only_expired_epochs() {
        for n in 1..=128 {
            let expected = if n == 1 { 12 } else { 10 };
            for mode in 0..3 {
                let r = walk(7, n, n, mode).unwrap();
                assert_eq!(r[1], (64 * n) as i64);
                assert_eq!(r[2], expected);
                assert_eq!(r[3..6], [0; 3]);
                assert_eq!(r[6], n as i64 - 1);
                assert!(r[7] <= 9812);
            }
        }
    }
    #[test]
    fn retained_links_need_live_same_owner_same_frame_and_alignment() {
        let mut a = Owner::new(1, 128);
        a.cells[0] = Cell::atom(1, 1, 0, RETAINED);
        a.cells[1] = Cell::atom(2, 1, 0, RETAINED);
        assert_eq!(a.branch(2, 0, 1), Some(()));
        assert_eq!(a.cells[2].counts(), (1, 1));
        assert_eq!(a.cells[2].leaf_count, 2);
        assert!(a.child(1, 0).is_none());
        assert!(a.child(0, 1).is_none());
        let tmp = a.bump(1).unwrap();
        assert!(a.child((tmp * 64) as u64, 0).is_none());
        a.cells[0].phase_flags[1] = 0;
        assert!(a.branch(2, 0, 1).is_none());
        a.cells[0].phase_flags[1] = RETAINED;
        a.cells[0].rel_addr = 5;
        assert!(a.branch(2, 0, 1).is_none());
        a.cells[0].rel_addr = 1;
        a.cells[0].rank = 32;
        assert!(a.branch(2, 0, 1).is_none());
    }
    #[test]
    fn channel_is_bounded_and_prohibits_nonlocal_contact() {
        let mut q = Link::new();
        let (mut tx, mut rx) = q.split();
        assert!(tx.send(1, 13, 1, 0).is_none());
        assert!(tx.send(1, 1, 1, 0).is_none());
        let mut child = Cell::atom(1, 1, 0, 0);
        child.rank = 1;
        assert!(tx.transfer(child, 5).is_none());
        for i in 0..7 {
            tx.send(1, 5, 1, 2 * i).unwrap();
            tx.send(1, 5, 2, 2 * i + 1).unwrap();
            assert!(tx.send(1, 5, 1, 0).is_none());
            assert_eq!(rx.receive().unwrap().cut_epoch, 2 * i);
            assert_eq!(rx.receive().unwrap().cut_epoch, 2 * i + 1);
            assert!(rx.receive().is_none());
        }
    }
    #[test]
    fn three_sinks_share_no_offsets() {
        // Dps has only integer fields, atomic counters and integer cells.
        let mut d: Dps = unsafe { core::mem::zeroed() };
        for k in 0..4 {
            d.begin();
            d.wave(0, [1, 1, 0, 0, 2], 2).unwrap();
            assert_eq!(d.owner.scratch(), END);
            d.wave(0, [0, 0, 9, 0, 9], 2).unwrap();
            assert_eq!(d.owner.scratch(), END - 1);
            assert_eq!(d.owner.cells[END - 1].phase_flags, [OPEN, 0]);
            assert!(d.wave(1, [0, 0, 9, 0, 9], 2).is_none());
            let sink = 1 + 4 * 128;
            d.wave(sink, [4, 4, 0, 1, 8], 2).unwrap();
            assert!(d.wave(sink, [1, 0, 0, 1, 1], 2).is_none());
            assert_eq!(d.owner.cells[k].lineage_count, 1);
            assert_eq!(d.owner.cells[k].phase_flags, [3, RETAINED]);
            let mut bytes = [b'x'; 96];
            d.text(2, &mut bytes).unwrap();
            assert_eq!(bytes, [b'x'; 96]);
            let mut words = [i64::MIN, -1, 0, 1, i64::MAX];
            d.numbers(2, &mut words).unwrap();
            assert_eq!(words, [i64::MIN, -1, 0, 1, i64::MAX]);
            assert_eq!(d.owner.dangling(), 0);
        }
    }
}
