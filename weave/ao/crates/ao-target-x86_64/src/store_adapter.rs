//! Quarantined Below-`BETWEEN` Wear-Safe Active Slower-Beat SSD `/between/store` +
//! `/ctl/store` + `/observe/store` Adapter (`ao-target-x86_64`).
//!
//! STRICT NON-BYTE REPRESENTATION FIREWALL:
//! All raw physical details — 4 KiB write blocks, 16 KiB erase-block aligned segments,
//! append-only file offsets, write coalescing, Linux `fallocate(FALLOC_FL_PUNCH_HOLE)`
//! discard/TRIM, and physical write-budget clamping — live EXCLUSIVELY inside this
//! quarantined below-`BETWEEN` module.
//!
//! Above `BETWEEN`, `afc-core` and `ao-runtime` interact strictly through the relational
//! `BetweenStorePort` trait and `StoreBeatEnvelope` carriers.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use afc_core::{
    BetweenStorePort, CarrierAtom, FibreZero, LocalContrast, OrderedCarrier, ScopeId,
    StoreBeatEnvelope, StoreControlError, StoreSpillAck,
};

/// Physical write-block alignment unit quarantined strictly below `BETWEEN` (4 KiB).
pub const STORE_WRITE_BLOCK_BYTES: usize = 4096;

/// Physical erase-block segment size quarantined strictly below `BETWEEN` (16 KiB = 4 blocks).
pub const STORE_ERASE_BLOCK_BYTES: usize = 16 * 1024;

/// Number of `StoreBeatEnvelope`s coalesced per physical 4 KiB write block (`0` trickle writes).
pub const STORE_COALESCE_BATCH_SIZE: usize = 4;

const FALLOC_FL_KEEP_SIZE: i32 = 0x01;
const FALLOC_FL_PUNCH_HOLE: i32 = 0x02;

extern "C" {
    fn fallocate(fd: i32, mode: i32, offset: i64, len: i64) -> i32;
}

static NEXT_STORE_FILE_SEQ: AtomicU64 = AtomicU64::new(1);

/// Quarantined below-`BETWEEN` physical block descriptor.
///
/// Used by compile-fail test `cf20_store_byte_leak_above_between` to prove that passing
/// raw byte/LBA/erase-block metadata into `afc_core::accept_relational_store_envelope`
/// fails at compile time (`E0308`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalBlockDescriptor {
    pub byte_offset: u64,
    pub lba_sector: u64,
    pub erase_block_id: u32,
    pub page_4k_index: u32,
}

/// One physical append-only write recorded below `BETWEEN` for Falsifier F14(a) auditing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalAppendRecord {
    pub byte_offset: u64,
    pub bytes_written: usize,
    pub erase_block_id: u32,
    pub envelope_count: usize,
    pub is_sub_block_trickle: bool,
}

/// Passive write-only `/observe/store` telemetry record (`V04 = 304`, zero feedback).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoreObserveEvent {
    pub event_seq: u64,
    pub kind_code: u8, // 1 = spill_staged, 2 = block_flushed, 3 = recalled, 4 = segment_discarded, 5 = budget_clamped
    pub lineage_digest: u64,
    pub physical_blocks_total: u64,
}

/// Read-only audit summary of the physical below-`BETWEEN` SSD segment log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SsdStorePhysicalAudit {
    pub physical_blocks_written: u64,
    pub write_budget_blocks: u64,
    pub budget_exhausted_clamps: u64,
    pub in_place_overwrites: u64,
    pub strictly_monotonic_offsets: bool,
    pub sub_block_trickle_flushes: u64,
    pub coalesced_envelopes_flushed: u64,
    pub recalls_served_from_disk: u64,
    pub segments_sealed: u64,
    pub segments_discarded: u64,
    pub discard_syscall_supported: bool,
    pub discard_last_errno: i32,
    pub observe_events_recorded: u64,
    pub ctl_adm_final: u8,
}

#[derive(Debug, Clone, Copy)]
struct EnvelopeDiskLoc {
    block_offset: u64,
    slot_in_block: usize,
    erase_block_id: u32,
}

#[derive(Debug, Default)]
struct SegmentState {
    start_offset: u64,
    blocks_written: usize,
    live_lineages: HashSet<u64>,
    discarded: bool,
}

/// Quarantined below-`BETWEEN` append-only erase-block-aligned SSD storage adapter
/// implementing `afc_core::BetweenStorePort`.
pub struct AppendOnlySsdStoreAdapter {
    path: PathBuf,
    file: File,
    ctl_adm: u8,
    write_budget_blocks: u64,
    physical_blocks_written: u64,
    budget_exhausted_clamps: u64,
    next_append_offset: u64,
    last_written_offset: Option<u64>,
    in_place_overwrites: u64,
    sub_block_trickle_flushes: u64,
    coalesced_envelopes_flushed: u64,
    recalls_served_from_disk: u64,
    segments_discarded: u64,
    discard_syscall_supported: bool,
    discard_last_errno: i32,
    pending_batch: Vec<StoreBeatEnvelope>,
    disk_index: HashMap<u64, EnvelopeDiskLoc>,
    segments: BTreeMap<u32, SegmentState>,
    append_log: Vec<PhysicalAppendRecord>,
    observe_enabled: bool,
    observe_seq: u64,
    observe_sink: Vec<StoreObserveEvent>,
}

impl AppendOnlySsdStoreAdapter {
    /// Open a new temporary append-only erase-block-aligned backing file (`O_CLOEXEC` via std).
    pub fn new(write_budget_blocks: u64, observe_enabled: bool) -> std::io::Result<Self> {
        let seq = NEXT_STORE_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("ao2_t08b_store_{}_{}.seg", pid, seq));
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&path)?;

        Ok(Self {
            path,
            file,
            ctl_adm: 1,
            write_budget_blocks,
            physical_blocks_written: 0,
            budget_exhausted_clamps: 0,
            next_append_offset: 0,
            last_written_offset: None,
            in_place_overwrites: 0,
            sub_block_trickle_flushes: 0,
            coalesced_envelopes_flushed: 0,
            recalls_served_from_disk: 0,
            segments_discarded: 0,
            discard_syscall_supported: false,
            discard_last_errno: 0,
            pending_batch: Vec::with_capacity(STORE_COALESCE_BATCH_SIZE),
            disk_index: HashMap::new(),
            segments: BTreeMap::new(),
            append_log: Vec::new(),
            observe_enabled,
            observe_seq: 0,
            observe_sink: Vec::new(),
        })
    }

    pub fn set_observe_enabled(&mut self, enabled: bool) {
        self.observe_enabled = enabled;
    }

    pub fn observe_events(&self) -> &[StoreObserveEvent] {
        &self.observe_sink
    }

    pub fn append_log(&self) -> &[PhysicalAppendRecord] {
        &self.append_log
    }

    fn record_observe(&mut self, kind_code: u8, lineage_digest: u64) {
        if self.observe_enabled {
            self.observe_seq += 1;
            self.observe_sink.push(StoreObserveEvent {
                event_seq: self.observe_seq,
                kind_code,
                lineage_digest,
                physical_blocks_total: self.physical_blocks_written,
            });
        }
    }

    fn encode_envelope_into(buf: &mut [u8], env: &StoreBeatEnvelope) {
        // Fixed 128-byte slot layout inside a 4 KiB write block:
        // [0..4]   scope u32 LE
        // [4..6]   carrier_len u16 LE
        // [8..12]  dwell_m u32 LE
        // [12..16] residency_beats u32 LE
        // [16..24] lineage_digest u64 LE
        // [24..32] fold_generation u64 LE
        // [32..40] cert_digest u64 LE
        // [40..104] carrier atoms (up to 64 atoms, 1 byte code each)
        buf[0..4].copy_from_slice(&env.scope.raw().to_le_bytes());
        let atoms = env.carrier.as_slice();
        buf[4..6].copy_from_slice(&(atoms.len() as u16).to_le_bytes());
        buf[8..12].copy_from_slice(&env.dwell_m.to_le_bytes());
        buf[12..16].copy_from_slice(&env.residency_beats.to_le_bytes());
        buf[16..24].copy_from_slice(&env.lineage_digest.to_le_bytes());
        buf[24..32].copy_from_slice(&env.fold_generation.to_le_bytes());
        buf[32..40].copy_from_slice(&env.cert_digest.to_le_bytes());
        for (i, atom) in atoms.iter().enumerate() {
            buf[40 + i] = match atom {
                CarrierAtom::Contrast(LocalContrast::Pos) => 1,
                CarrierAtom::Contrast(LocalContrast::Neg) => 2,
                CarrierAtom::Zero(FibreZero::Hinge) => 3,
                CarrierAtom::Zero(FibreZero::Dwell) => 4,
            };
        }
    }

    fn decode_envelope_from(buf: &[u8]) -> Option<StoreBeatEnvelope> {
        if buf.len() < 128 {
            return None;
        }
        let scope_raw = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
        let len = u16::from_le_bytes([buf[4], buf[5]]) as usize;
        if len > 64 {
            return None;
        }
        let dwell_m = u32::from_le_bytes([buf[8], buf[9], buf[10], buf[11]]);
        let residency_beats = u32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]);
        let lineage_digest = u64::from_le_bytes([
            buf[16], buf[17], buf[18], buf[19], buf[20], buf[21], buf[22], buf[23],
        ]);
        let fold_generation = u64::from_le_bytes([
            buf[24], buf[25], buf[26], buf[27], buf[28], buf[29], buf[30], buf[31],
        ]);
        let cert_digest = u64::from_le_bytes([
            buf[32], buf[33], buf[34], buf[35], buf[36], buf[37], buf[38], buf[39],
        ]);
        let mut carrier = OrderedCarrier::empty();
        for &code in &buf[40..40 + len] {
            let atom = match code {
                1 => CarrierAtom::POS,
                2 => CarrierAtom::NEG,
                3 => CarrierAtom::HINGE,
                4 => CarrierAtom::DWELL,
                _ => return None,
            };
            carrier.push(atom);
        }
        let env = StoreBeatEnvelope {
            scope: ScopeId::new(scope_raw),
            lineage_digest,
            fold_generation,
            dwell_m,
            residency_beats,
            carrier,
            cert_digest,
        };
        if env.verify_integrity() {
            Some(env)
        } else {
            None
        }
    }

    /// Flush the currently staged envelopes into one strictly append-only 4 KiB aligned block.
    fn commit_aligned_block(&mut self) -> Result<u64, StoreControlError> {
        if self.pending_batch.is_empty() {
            return Ok(0);
        }
        if self.physical_blocks_written >= self.write_budget_blocks {
            // Physical write-budget exhausted: clamp `/ctl/store` upward cleanly (`adm = 0`).
            self.ctl_adm = 0;
            self.budget_exhausted_clamps += 1;
            self.record_observe(5, 0);
            return Err(StoreControlError::WriteBudgetExhausted);
        }

        let offset = self.next_append_offset;
        if let Some(prev) = self.last_written_offset {
            if offset <= prev {
                self.in_place_overwrites += 1;
            }
        }

        let mut block = [0u8; STORE_WRITE_BLOCK_BYTES];
        block[0..4].copy_from_slice(b"AO2S");
        let count = self.pending_batch.len().min(31);
        block[4..8].copy_from_slice(&(count as u32).to_le_bytes());

        let erase_block_id = (offset / (STORE_ERASE_BLOCK_BYTES as u64)) as u32;
        let seg_start = (erase_block_id as u64) * (STORE_ERASE_BLOCK_BYTES as u64);

        let seg = self.segments.entry(erase_block_id).or_insert_with(|| SegmentState {
            start_offset: seg_start,
            blocks_written: 0,
            live_lineages: HashSet::new(),
            discarded: false,
        });

        let batch: Vec<StoreBeatEnvelope> = self.pending_batch.drain(..count).collect();
        for (slot, env) in batch.iter().enumerate() {
            let slot_off = 128 + slot * 128;
            Self::encode_envelope_into(&mut block[slot_off..slot_off + 128], env);
            self.disk_index.insert(
                env.lineage_digest,
                EnvelopeDiskLoc {
                    block_offset: offset,
                    slot_in_block: slot,
                    erase_block_id,
                },
            );
            seg.live_lineages.insert(env.lineage_digest);
        }
        seg.blocks_written += 1;

        if self.file.seek(SeekFrom::Start(offset)).is_err()
            || self.file.write_all(&block).is_err()
        {
            return Err(StoreControlError::CtlAdmissibilityClosed);
        }

        let is_trickle = block.len() < STORE_WRITE_BLOCK_BYTES
            || (offset as usize) % STORE_WRITE_BLOCK_BYTES != 0;
        if is_trickle {
            self.sub_block_trickle_flushes += 1;
        }

        self.last_written_offset = Some(offset);
        self.next_append_offset = offset + (STORE_WRITE_BLOCK_BYTES as u64);
        self.physical_blocks_written += 1;
        self.coalesced_envelopes_flushed += count as u64;
        self.append_log.push(PhysicalAppendRecord {
            byte_offset: offset,
            bytes_written: STORE_WRITE_BLOCK_BYTES,
            erase_block_id,
            envelope_count: count,
            is_sub_block_trickle: is_trickle,
        });
        self.record_observe(2, batch[0].lineage_digest);

        // If this flush consumed the final block of the write budget, clamp `adm = 0` now.
        if self.physical_blocks_written >= self.write_budget_blocks {
            self.ctl_adm = 0;
            self.budget_exhausted_clamps += 1;
            self.record_observe(5, batch[count - 1].lineage_digest);
        }

        Ok(count as u64)
    }

    fn try_discard_drained_segment(&mut self, erase_block_id: u32) {
        let should_discard = match self.segments.get(&erase_block_id) {
            Some(seg) => {
                !seg.discarded
                    && seg.blocks_written > 0
                    && seg.live_lineages.is_empty()
            }
            None => false,
        };
        if !should_discard {
            return;
        }
        let start_offset = self.segments[&erase_block_id].start_offset;
        let len_bytes = (self.segments[&erase_block_id].blocks_written * STORE_WRITE_BLOCK_BYTES)
            .min(STORE_ERASE_BLOCK_BYTES) as i64;
        let fd = self.file.as_raw_fd();
        let rc = unsafe {
            fallocate(
                fd,
                FALLOC_FL_PUNCH_HOLE | FALLOC_FL_KEEP_SIZE,
                start_offset as i64,
                len_bytes,
            )
        };
        if rc == 0 {
            self.discard_syscall_supported = true;
            self.discard_last_errno = 0;
        } else {
            self.discard_last_errno = std::io::Error::last_os_error().raw_os_error().unwrap_or(-1);
        }
        if let Some(seg) = self.segments.get_mut(&erase_block_id) {
            seg.discarded = true;
        }
        self.segments_discarded += 1;
        self.record_observe(4, erase_block_id as u64);
    }

    /// Produce a read-only physical audit report for Task 08B Gate G26 / Falsifier F14.
    pub fn physical_audit(&self) -> SsdStorePhysicalAudit {
        let mut strictly_monotonic = true;
        for pair in self.append_log.windows(2) {
            if pair[1].byte_offset <= pair[0].byte_offset {
                strictly_monotonic = false;
            }
        }
        SsdStorePhysicalAudit {
            physical_blocks_written: self.physical_blocks_written,
            write_budget_blocks: self.write_budget_blocks,
            budget_exhausted_clamps: self.budget_exhausted_clamps,
            in_place_overwrites: self.in_place_overwrites,
            strictly_monotonic_offsets: strictly_monotonic,
            sub_block_trickle_flushes: self.sub_block_trickle_flushes,
            coalesced_envelopes_flushed: self.coalesced_envelopes_flushed,
            recalls_served_from_disk: self.recalls_served_from_disk,
            segments_sealed: self.segments.len() as u64,
            segments_discarded: self.segments_discarded,
            discard_syscall_supported: self.discard_syscall_supported,
            discard_last_errno: self.discard_last_errno,
            observe_events_recorded: self.observe_sink.len() as u64,
            ctl_adm_final: self.ctl_adm,
        }
    }
}

impl Drop for AppendOnlySsdStoreAdapter {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

impl BetweenStorePort for AppendOnlySsdStoreAdapter {
    #[inline]
    fn ctl_adm(&self) -> u8 {
        self.ctl_adm
    }

    #[inline]
    fn set_ctl_adm(&mut self, adm: u8) {
        // Never allow reopening past an exhausted physical write budget.
        if adm != 0 && self.physical_blocks_written >= self.write_budget_blocks {
            self.ctl_adm = 0;
            return;
        }
        self.ctl_adm = if adm == 0 { 0 } else { 1 };
    }

    fn spill_envelope(&mut self, env: StoreBeatEnvelope) -> Result<StoreSpillAck, StoreControlError> {
        // AO2S slots cannot round-trip opaque terms. Reject before staging,
        // reporting a spill or touching the write budget.
        if env.carrier.terms().is_some() || !env.verify_integrity() {
            return Err(StoreControlError::InvalidEnvelope);
        }
        if self.physical_blocks_written >= self.write_budget_blocks {
            self.ctl_adm = 0;
            self.budget_exhausted_clamps += 1;
            self.record_observe(5, env.lineage_digest);
            return Err(StoreControlError::WriteBudgetExhausted);
        }
        if self.ctl_adm == 0 {
            return Err(StoreControlError::CtlAdmissibilityClosed);
        }

        let lineage = env.lineage_digest;
        self.pending_batch.push(env);
        self.record_observe(1, lineage);

        let (beat_lag_rho_d, coalesced_pending) =
            if self.pending_batch.len() >= STORE_COALESCE_BATCH_SIZE {
                self.commit_aligned_block()?;
                // Coalesced slower-beat physical commit carries a deterministic beat lag (`rho^D = +3`).
                (3, false)
            } else {
                // Staged in coalescing buffer pending aligned full-block write (`rho^D = +1`).
                (1, true)
            };

        Ok(StoreSpillAck {
            lineage_digest: lineage,
            beat_lag_rho_d,
            coalesced_pending,
        })
    }

    fn recall_envelope(
        &mut self,
        lineage_digest: u64,
    ) -> Result<StoreBeatEnvelope, StoreControlError> {
        if let Some(&env) = self
            .pending_batch
            .iter()
            .rev()
            .find(|e| e.lineage_digest == lineage_digest)
        {
            self.record_observe(3, lineage_digest);
            return Ok(env);
        }

        let loc = *self
            .disk_index
            .get(&lineage_digest)
            .ok_or(StoreControlError::LineageNotFound)?;
        let mut block = [0u8; STORE_WRITE_BLOCK_BYTES];
        if self.file.seek(SeekFrom::Start(loc.block_offset)).is_err()
            || self.file.read_exact(&mut block).is_err()
        {
            return Err(StoreControlError::LineageNotFound);
        }
        if &block[0..4] != b"AO2S" {
            return Err(StoreControlError::InvalidEnvelope);
        }
        let slot_off = 128 + loc.slot_in_block * 128;
        let env = Self::decode_envelope_from(&block[slot_off..slot_off + 128])
            .ok_or(StoreControlError::InvalidEnvelope)?;
        self.recalls_served_from_disk += 1;
        self.record_observe(3, lineage_digest);
        Ok(env)
    }

    fn mark_drained(&mut self, lineage_digest: u64) -> bool {
        let mut found = false;
        let prev_len = self.pending_batch.len();
        self.pending_batch
            .retain(|e| e.lineage_digest != lineage_digest);
        if self.pending_batch.len() != prev_len {
            found = true;
        }
        if let Some(loc) = self.disk_index.remove(&lineage_digest) {
            found = true;
            let eb_id = loc.erase_block_id;
            if let Some(seg) = self.segments.get_mut(&eb_id) {
                seg.live_lineages.remove(&lineage_digest);
            }
            self.try_discard_drained_segment(eb_id);
        }
        found
    }

    fn flush_coalesced_batch(&mut self) -> u64 {
        self.commit_aligned_block().unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use afc_core::{FoldedEnvelope, IncomingEdge, OctalAnchor, Q4Vertex};

    fn sample_envelope(gen: u64) -> StoreBeatEnvelope {
        let mut c = OrderedCarrier::empty();
        c.push(CarrierAtom::POS);
        c.push(CarrierAtom::HINGE);
        c.push(CarrierAtom::DWELL);
        c.push(CarrierAtom::DWELL);
        c.push(CarrierAtom::NEG);
        let scope = ScopeId::new(1);
        let anchor = OctalAnchor::new(0o100 + gen);
        let v = Q4Vertex::from_bits((gen & 0x0F) as u8).unwrap();
        let cert_digest = FoldedEnvelope::compute_digest(
            scope,
            anchor,
            v,
            v,
            IncomingEdge::Root,
            gen as i64,
            2,
            &c,
        );
        let folded = FoldedEnvelope {
            scope,
            anchor,
            origin_vertex: v,
            end_vertex: v,
            incoming: IncomingEdge::Root,
            fold_cut: gen as i64,
            dwell_m: 2,
            inner_carrier: c,
            cert_digest,
        };
        StoreBeatEnvelope::from_folded(scope, &folded, gen, 4).expect("valid")
    }

    #[test]
    fn legacy_spill_rejects_present_terms_without_side_effects() {
        use afc_core::{RelationBinding, SelfOwner};

        for budget in [0, 1] {
            let mut store = AppendOnlySsdStoreAdapter::new(budget, true).unwrap();
            if budget != 0 {
                for i in 1..STORE_COALESCE_BATCH_SIZE {
                    store.spill_envelope(sample_envelope(i as u64)).unwrap();
                }
            }
            let audit = store.physical_audit();
            let pending = store.pending_batch.clone();
            for words in [[0; 3], [u128::MAX, 1, 2]] {
                let s = ScopeId::new(1);
                let mut owner = SelfOwner::new_with_terms(
                    s,
                    OctalAnchor::ROOT,
                    RelationBinding::UNBOUND,
                    Some(words),
                );
                let p = owner.fold_for_between(s, ScopeId::new(2)).unwrap().unwrap();
                let env = StoreBeatEnvelope::from_folded(s, &p.envelope, 9, 4).unwrap();
                assert!(env.verify_integrity());
                assert_eq!(
                    store.spill_envelope(env),
                    Err(StoreControlError::InvalidEnvelope)
                );
                assert_eq!(store.physical_audit(), audit);
                assert_eq!(store.pending_batch, pending);
                assert!(store.disk_index.is_empty());
                assert_eq!(store.file.metadata().unwrap().len(), 0);
            }
        }
    }

    #[test]
    fn ssd_adapter_append_only_coalescing_recall_discard_and_budget_clamp() {
        let mut store = AppendOnlySsdStoreAdapter::new(2, true).expect("open store");
        let mut lineages = Vec::new();
        for g in 1..=8u64 {
            let env = sample_envelope(g);
            lineages.push((env.lineage_digest, env.carrier));
            let ack = store.spill_envelope(env).expect("spill ok");
            assert_eq!(ack.lineage_digest, env.lineage_digest);
        }
        // Budget of 2 blocks (8 envelopes) is now exhausted -> adm clamped to 0!
        assert_eq!(store.ctl_adm(), 0);
        let env9 = sample_envelope(9);
        assert_eq!(
            store.spill_envelope(env9),
            Err(StoreControlError::WriteBudgetExhausted)
        );

        // Lossless Expose↓ recall from disk for every committed envelope.
        for &(lin, expected_carrier) in &lineages {
            let recalled = store.recall_envelope(lin).expect("recall ok");
            assert_eq!(recalled.expose_carrier(), Some(expected_carrier));
        }

        // Drain all 8 lineages -> segment 0 becomes empty and triggers discard.
        for &(lin, _) in &lineages {
            assert!(store.mark_drained(lin));
        }

        let audit = store.physical_audit();
        assert_eq!(audit.physical_blocks_written, 2);
        assert_eq!(audit.in_place_overwrites, 0);
        assert!(audit.strictly_monotonic_offsets);
        assert_eq!(audit.sub_block_trickle_flushes, 0);
        assert_eq!(audit.recalls_served_from_disk, 8);
        assert_eq!(audit.segments_discarded, 1);
        assert!(audit.budget_exhausted_clamps >= 1);
        assert!(audit.observe_events_recorded > 0);
    }
}
