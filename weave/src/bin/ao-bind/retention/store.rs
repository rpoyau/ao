//! The cold tier retains only the ordered relations read from the receiver.
//! A port reference is the two left/right choices down the ordered ++ tree.
use super::{Boundary, Result, MAX_BYTES};
use afc_core::{
    CarrierAtom as Atom, CommittedCell, OrderedCarrier, ScopeId, T3bEntry, T3bMaskOverlay, T3bTrie,
};
use ao_runtime::{respool_bytes_with_permit, RuntimePermit};
use std::{collections::HashSet, fmt::Write};

pub(super) const PAGE: usize = 32;
const MAGIC: &[u8] = b"AO2\x01";
const SYMBOLS: usize = 1 + 6 * (4 * 2 + 1);
const PACKED: usize = SYMBOLS.div_ceil(4);
pub(super) const LIMIT: usize = (4 + PACKED) * MAX_BYTES + 64;
const TEXT: &[&str] = &["text"];
const STUDY: &[&str] = &["plan", "studies", "events", "expressions"];

pub(super) type Cell = [[u8; 4]; 6];
pub(super) type Parts = Vec<(String, Vec<u8>)>;

pub(super) fn class(mates: [u8; 4]) -> Result<usize> {
    for (i, &m) in mates.iter().enumerate() {
        if m as usize == i || mates.get(m as usize) != Some(&(i as u8)) {
            return Err("not a perfect matching of four distinct ports".into());
        }
    }
    Ok((mates[0] - 1) as usize)
}

fn commit(key: u32, cell: &Cell) -> Result<CommittedCell> {
    let mut carrier = OrderedCarrier::empty();
    carrier.push(Atom::HINGE);
    for &links in cell {
        class(links)?;
        for m in links {
            for side in [2, 1] {
                carrier.push(if m & side == 0 { Atom::NEG } else { Atom::POS });
            }
        }
        carrier.push(Atom::HINGE);
    }
    Ok(CommittedCell {
        key_digest: key as u64,
        carrier,
        dwell_m: 0,
    })
}

fn links(entry: &T3bEntry) -> Result<Cell> {
    let c = entry.decode_non_dwell_carrier();
    let s = c.as_slice();
    if s.len() != SYMBOLS || s[0] != Atom::HINGE {
        return Err("incomplete receiver cell".into());
    }
    let mut cell = Cell::default();
    for (group, mates) in s[1..].chunks_exact(9).zip(&mut cell) {
        if group[8] != Atom::HINGE {
            return Err("missing relation separator".into());
        }
        for (pair, m) in group[..8].chunks_exact(2).zip(mates.iter_mut()) {
            for &atom in pair {
                *m = 2 * *m
                    + match atom {
                        Atom::NEG => 0,
                        Atom::POS => 1,
                        _ => return Err("invalid port path".into()),
                    };
            }
        }
        class(*mates)?;
    }
    Ok(cell)
}

// Check for accidental changes to a snapshot. This is not authentication.
fn checksum(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf29ce484222325u64, |h, &v| {
        (h ^ u64::from(v)).wrapping_mul(0x100000001b3)
    })
}

fn lookup(trie: &T3bTrie, key: u32, mask: &T3bMaskOverlay) -> Result<T3bEntry> {
    trie.lookup_with_overlay(key.into(), mask)
        .copied()
        .ok_or_else(|| "unbound occurrence".into())
}

fn clear(trie: &mut T3bTrie, start: u32, n: usize) -> Result<()> {
    for i in start..start + n as u32 {
        if trie.prune_coldest_branch_o1() != Some(u64::from(i)) {
            return Err("cold tier eviction order".into());
        }
    }
    if !trie.is_empty() || trie.omitted_dwell_symbols() != 0 {
        return Err("incomplete eviction or lost positions".into());
    }
    Ok(())
}

pub(super) struct Snapshot {
    data: Vec<u8>,
    trie: T3bTrie,
    next: u32,
}
impl Snapshot {
    pub(super) fn new(bound: Boundary, parts: &Parts) -> Result<Self> {
        let mut data = MAGIC.to_vec();
        data.extend(bound.owner.to_le_bytes());
        data.extend(bound.scope.to_le_bytes());
        let schema = if parts.len() == 1 { TEXT } else { STUDY };
        if parts
            .iter()
            .map(|p| p.0.as_str())
            .ne(schema.iter().copied())
            || parts.iter().map(|p| p.1.len()).sum::<usize>() > MAX_BYTES
        {
            return Err("unknown schema or receiver capacity exceeded".into());
        }
        data.push(schema.len() as u8);
        for (_, part) in parts {
            data.extend((part.len() as u32).to_le_bytes());
        }
        Ok(Self {
            data,
            trie: T3bTrie::new(),
            next: 1,
        })
    }

    pub(super) fn append(&mut self, cells: &[Cell]) -> Result<()> {
        for group in cells.chunks(PAGE) {
            let first = self.next;
            for cell in group {
                self.trie
                    .insert_committed_cell(commit(self.next, cell)?)
                    .ok_or("retention full")?;
                self.next += 1;
            }
            for key in first..self.next {
                let e = lookup(&self.trie, key, &T3bMaskOverlay::empty())?;
                if e.symbol_count as usize != SYMBOLS || e.byte_len as usize != PACKED {
                    return Err("truncated relation".into());
                }
                self.data.extend(key.to_le_bytes());
                self.data.extend(&e.packed_bytes[..PACKED]);
            }
            clear(&mut self.trie, first, group.len())?;
        }
        Ok(())
    }

    pub(super) fn finish(mut self) -> Result<Vec<u8>> {
        if self.trie.compaction_folds() != u64::from(self.next - 1) {
            return Err("eviction census".into());
        }
        self.data.extend(checksum(&self.data).to_le_bytes());
        Ok(self.data)
    }
}

struct Grant {
    scope: u32,
    token: RuntimePermit,
}
impl Grant {
    fn issue(bound: Boundary, n: usize, id: u64) -> Self {
        Self {
            scope: bound.scope,
            token: RuntimePermit {
                issue_id: id,
                owner: ScopeId::new(bound.owner),
                authorized_bytes: n,
            },
        }
    }
    fn expose(
        self,
        request: Boundary,
        frames: &[OrderedCarrier],
        spent: &mut HashSet<u64>,
    ) -> Result<Vec<u8>> {
        if self.scope != request.scope
            || self.token.owner != ScopeId::new(request.owner)
            || self.token.authorized_bytes != frames.len()
        {
            return Err("egress scope or length mismatch".into());
        }
        respool_bytes_with_permit(frames, Some(self.token), spent)
            .map_err(|e| format!("expose {e:?}"))
    }
}

fn take<'a>(s: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    let (front, rest) = s.split_at_checked(n).ok_or("truncated snapshot")?;
    *s = rest;
    Ok(front)
}
fn number(s: &mut &[u8]) -> Result<u32> {
    Ok(u32::from_le_bytes(take(s, 4)?.try_into().unwrap()))
}

pub(super) struct Recovered {
    pub parts: Parts,
    pub revision: u64,
    pub inspection: String,
}

pub(super) fn recover(input: &[u8], request: Boundary, inspect: bool) -> Result<Recovered> {
    if !(8..=LIMIT).contains(&input.len()) {
        return Err("bad snapshot size".into());
    }
    let (mut s, footer) = input.split_at(input.len() - 8);
    let revision = checksum(s);
    if revision.to_le_bytes() != footer || take(&mut s, MAGIC.len())? != MAGIC {
        return Err("snapshot checksum or version".into());
    }
    let bound = Boundary {
        owner: number(&mut s)?,
        scope: number(&mut s)?,
    };
    if bound != request {
        return Err("unbound receiver".into());
    }
    let schema = match take(&mut s, 1)?[0] {
        1 => TEXT,
        4 => STUDY,
        _ => return Err("unrecognized schema".into()),
    };
    let sizes = (0..schema.len())
        .map(|_| number(&mut s).map(|n| n as usize))
        .collect::<Result<Vec<_>>>()?;
    if sizes.iter().any(|&n| n > MAX_BYTES)
        || sizes.iter().sum::<usize>() > MAX_BYTES
        || sizes.iter().sum::<usize>() * (4 + PACKED) != s.len()
    {
        return Err("incomplete or trailing occurrences".into());
    }
    let mut trie = T3bTrie::new();
    let mut spent = HashSet::new();
    let mut key = 1u32;
    let mut parts = Vec::new();
    let mut inspection = String::new();
    for (id, (&field, n)) in schema.iter().zip(sizes).enumerate() {
        let grant = Grant::issue(bound, n, id as u64 + 1);
        let mut frames = Vec::with_capacity(n);
        while frames.len() < n {
            let count = PAGE.min(n - frames.len());
            let first = key;
            for _ in 0..count {
                if number(&mut s)? != key {
                    return Err("reordered or repeated occurrence".into());
                }
                let packed = take(&mut s, PACKED)?;
                let mut e = T3bEntry::EMPTY;
                e.symbol_count = SYMBOLS as u8;
                e.packed_bytes[..PACKED].copy_from_slice(packed);
                let cell = links(&e)?;
                trie.insert_committed_cell(commit(key, &cell)?)
                    .ok_or("cannot restore cell")?;
                if &lookup(&trie, key, &T3bMaskOverlay::empty())?.packed_bytes[..PACKED] != packed {
                    return Err("noncanonical relation".into());
                }
                key += 1;
            }
            for k in first..key {
                let cell = links(&lookup(&trie, k, &T3bMaskOverlay::empty())?)?;
                let mut frame = OrderedCarrier::empty();
                frame.push(Atom::HINGE);
                if inspect {
                    write!(inspection, "{field}\t{k}").unwrap()
                }
                for mates in cell {
                    if inspect {
                        let [a, b, c, d] = mates;
                        write!(inspection, "\t{a}{b}{c}{d}").unwrap();
                    }
                    frame.push([Atom::DWELL, Atom::POS, Atom::NEG][class(mates)?]);
                }
                if inspect {
                    inspection.push('\n')
                }
                frame.push(Atom::HINGE);
                frames.push(frame);
            }
            clear(&mut trie, first, count)?;
        }
        parts.push((
            field.to_string(),
            grant.expose(request, &frames, &mut spent)?,
        ));
    }
    Ok(Recovered {
        parts,
        revision,
        inspection,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: Boundary = Boundary {
        owner: 11,
        scope: 4,
    };
    const L: [u8; 4] = [1, 0, 3, 2];
    const R: [u8; 4] = [2, 3, 0, 1];
    #[test]
    fn keep_remove_restore_with_the_same_future_probe() {
        let mut t = T3bTrie::new();
        let idx = t
            .insert_committed_cell(commit(1, &[L; 6]).unwrap())
            .unwrap();
        t.insert_committed_cell(commit(2, &[R; 6]).unwrap())
            .unwrap();
        let mut mask = T3bMaskOverlay::empty();
        let probe = |m: &T3bMaskOverlay| -> Result<_> {
            let other = links(&lookup(&t, 2, m)?)?;
            assert_eq!(other, [R; 6]);
            links(&lookup(&t, 1, m)?)
        };
        assert_eq!(probe(&mask).unwrap(), [L; 6]);
        mask.mask_out(idx);
        assert!(probe(&mask).is_err());
        mask.restore(idx);
        assert_eq!(probe(&mask).unwrap(), [L; 6]);
        clear(&mut t, 1, 2).unwrap();
        assert!(lookup(&t, 1, &mask).is_err());
    }
    #[test]
    fn structural_damage_is_refused_even_with_recomputed_checksum() {
        let mut s = Snapshot::new(ID, &vec![("text".into(), vec![0, 0])]).unwrap();
        s.append(&[[L; 6], [L; 6]]).unwrap();
        let mut raw = s.finish().unwrap();
        assert_eq!(recover(&raw, ID, false).unwrap().parts[0].1, [0, 0]);
        raw.truncate(raw.len() - 8);
        let check = |mut bytes: Vec<u8>| {
            bytes.extend(checksum(&bytes).to_le_bytes());
            assert!(recover(&bytes, ID, false).is_err());
        };
        for (i, bit) in [(17, 3), (35, 3), (21, 1), (21, 12), (34, 128), (13, 1)] {
            let mut changed = raw.clone();
            changed[i] ^= bit;
            check(changed);
        }
        let mut swap = raw.clone();
        swap[17..].rotate_left(18);
        check(swap);
        let mut repeated = raw.clone();
        repeated.copy_within(17..35, 35);
        check(repeated);
        check(raw[..35].to_vec());
        assert!(commit(2, &[[1, 0, 2, 3]; 6]).is_err());
        assert!(class([1, 0, 9, 2]).is_err());
        let mut s = Snapshot::new(ID, &vec![("text".into(), vec![0])]).unwrap();
        s.append(&[[R; 6]]).unwrap();
        // A legitimate matching at each position can still exceed an octet.
        assert!(recover(&s.finish().unwrap(), ID, false).is_err());
    }
    #[test]
    fn scope_exact_length_and_linear_exposure_are_required() {
        let mut spent = HashSet::new();
        let frames = ao_runtime::unspool_bytes_to_carriers(b"x");
        assert!(respool_bytes_with_permit(&frames, None, &mut spent).is_err());
        for bad in [Boundary { owner: 3, ..ID }, Boundary { scope: 3, ..ID }] {
            assert!(Grant::issue(ID, 1, 1)
                .expose(bad, &frames, &mut spent)
                .is_err());
        }
        for n in [0, 2] {
            assert!(Grant::issue(ID, n, 1)
                .expose(ID, &frames, &mut spent)
                .is_err())
        }
        assert_eq!(
            Grant::issue(ID, 1, 1)
                .expose(ID, &frames, &mut spent)
                .unwrap(),
            b"x"
        );
        assert!(Grant::issue(ID, 1, 1)
            .expose(ID, &frames, &mut spent)
            .is_err());
        assert!(Grant::issue(ID, 1, 2)
            .expose(ID, &[OrderedCarrier::empty()], &mut spent)
            .is_err())
    }
}
