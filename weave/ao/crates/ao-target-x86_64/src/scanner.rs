//! Typed 3-tier x86-64 stateful register & DN02/ledger kernel emitter, strict
//! instruction-whitelist machine-byte scanner, tier ISA verifier, and pure-Rust SHA-256
//! (`ao-target-x86_64`).
//!
//! 100% safe Rust (zero `unsafe`, zero floats). Every emitted kernel MUST pass
//! `verify_tier_machine_code(tier, bytes)` before `wx_jit` may flip a page `RW -> RX`.
//!
//! Three strictly separated hardware ISA tiers (bit-identical exact semantics):
//! - `Tier0Portable`: Pure baseline x86-64 integer & SWAR bit-ops ONLY (ZERO `POPCNT`
//!   `F3 0F B8` and ZERO VEX `C4`/`C5` bytes).
//! - `Tier1Popcnt`: Hardware `POPCNT` (`F3 0F B8`), ZERO VEX `C4`/`C5` bytes.
//! - `Tier2Bmi`: VEX BMI1 (`andn`) + BMI2 (`shlx`/`shrx`) + `POPCNT` + `cmovg`.

use core::fmt;

/// Hardware ISA tier authorized strictly via supervisor-mounted `/hw/caps`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum JitTier {
    Tier0Portable = 0,
    Tier1Popcnt = 1,
    Tier2Bmi = 2,
}

impl JitTier {
    pub const ALL: [Self; 3] = [Self::Tier0Portable, Self::Tier1Popcnt, Self::Tier2Bmi];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Tier0Portable => "tier0_portable_swar",
            Self::Tier1Popcnt => "tier1_popcnt",
            Self::Tier2Bmi => "tier2_bmi1_bmi2",
        }
    }

    pub const fn level(self) -> u8 {
        self as u8
    }
}

/// Byte-level opcode audit returned by `verify_tier_machine_code`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TierOpcodeAudit {
    pub tier: JitTier,
    pub total_bytes: usize,
    pub popcnt_count: usize,
    pub vex_count: usize,
    pub sha256: [u8; 32],
    pub sha256_hex: String,
}

/// Sealed compile-time witness proving every relative forward/backward jump target in a
/// fused-cut x86-64 kernel lands strictly on a decoded instruction boundary inside `[0, len)`.
///
/// Constructible ONLY via `verify_fused_tier_machine_code`; required by `FusedCutRxKernel`
/// (`cf17_fused_kernel_without_verified_bounds` -> `E0308`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedFusedBounds {
    tier: JitTier,
    code_len: usize,
    sha256: [u8; 32],
    backward_jump_count: usize,
    total_jump_count: usize,
}

impl VerifiedFusedBounds {
    pub const fn tier(&self) -> JitTier {
        self.tier
    }

    pub const fn code_len(&self) -> usize {
        self.code_len
    }

    pub const fn sha256(&self) -> [u8; 32] {
        self.sha256
    }

    pub const fn backward_jump_count(&self) -> usize {
        self.backward_jump_count
    }

    pub const fn total_jump_count(&self) -> usize {
        self.total_jump_count
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JitError {
    EmptyCode,
    MissingRetTerminator,
    ForbiddenSyscallOpcode(usize),
    ForbiddenInt80Opcode(usize),
    ForbiddenFloatOpcode(usize),
    ForbiddenIndirectBranch(usize),
    JumpOutOfBounds {
        offset: usize,
        target: isize,
    },
    JumpMidInstruction {
        offset: usize,
        target: usize,
    },
    FusedOpsOobLength {
        len: usize,
        max: usize,
    },
    TierIsaViolation {
        tier: JitTier,
        offset: usize,
        reason: String,
    },
    UnwhitelistedOpcode {
        offset: usize,
        byte: u8,
    },
    UnexposedHwCap {
        requested: JitTier,
        exposed_caps: u32,
    },
    UnmountedHwNotSelf(String),
    MmapFailed(i32),
    MprotectFailed(i32),
    WxMapsViolation(String),
    ConfinementFailed(String),
}

impl fmt::Display for JitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self)
    }
}

/// Zero-dependency pure-Rust SHA-256 over arbitrary bytes (used to seal verified RX kernels).
pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for i in 0..8 {
        out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

pub fn sha256_hex(digest: &[u8; 32]) -> String {
    let mut s = String::with_capacity(64);
    for b in digest {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

fn verify_machine_code_inner(
    tier: JitTier,
    code: &[u8],
    allow_fused_loops: bool,
) -> Result<(TierOpcodeAudit, VerifiedFusedBounds), JitError> {
    if code.is_empty() {
        return Err(JitError::EmptyCode);
    }
    if *code.last().unwrap() != 0xC3 {
        return Err(JitError::MissingRetTerminator);
    }

    let mut pc = 0usize;
    let n = code.len();
    let mut popcnt_count = 0usize;
    let mut vex_count = 0usize;
    let mut insn_boundaries: Vec<usize> = Vec::with_capacity(n / 3 + 1);
    let mut jump_targets: Vec<(usize, isize, i32)> = Vec::new();

    while pc < n {
        insn_boundaries.push(pc);
        let b0 = code[pc];

        // Explicit security bans checked first for crystal-clear diagnostics
        if b0 == 0x0F && pc + 1 < n && (code[pc + 1] == 0x05 || code[pc + 1] == 0x34) {
            return Err(JitError::ForbiddenSyscallOpcode(pc));
        }
        if b0 == 0xCD && pc + 1 < n && code[pc + 1] == 0x80 {
            return Err(JitError::ForbiddenInt80Opcode(pc));
        }
        if (0xD8..=0xDF).contains(&b0) || b0 == 0xF2 || b0 == 0x66 || b0 == 0xC5 {
            return Err(JitError::ForbiddenFloatOpcode(pc));
        }
        if b0 == 0xFF || b0 == 0xE8 || b0 == 0xEB {
            return Err(JitError::ForbiddenIndirectBranch(pc));
        }
        if b0 == 0xE9 {
            if !allow_fused_loops || pc + 4 >= n {
                return Err(JitError::ForbiddenIndirectBranch(pc));
            }
            let rel = i32::from_le_bytes([code[pc + 1], code[pc + 2], code[pc + 3], code[pc + 4]]);
            let next_pc = pc + 5;
            let target = (next_pc as isize) + (rel as isize);
            jump_targets.push((pc, target, rel));
            pc = next_pc;
            continue;
        }

        // Whitelisted instruction decoder
        if b0 == 0xC3 {
            pc += 1;
            continue;
        }
        // Callee-saved register push/pop strictly for fused loop kernels: push/pop rbx (53/5B)
        if allow_fused_loops && matches!(b0, 0x53 | 0x5B) {
            pc += 1;
            continue;
        }
        // push/pop r12..r13: 41 (54|55|5C|5D)
        if allow_fused_loops
            && b0 == 0x41
            && pc + 1 < n
            && matches!(code[pc + 1], 0x54 | 0x55 | 0x5C | 0x5D)
        {
            pc += 2;
            continue;
        }
        // Load byte from [rdi]: movzx edx, byte ptr [rdi] (0F B6 17)
        if allow_fused_loops
            && b0 == 0x0F
            && pc + 2 < n
            && code[pc + 1] == 0xB6
            && code[pc + 2] == 0x17
        {
            pc += 3;
            continue;
        }
        // PC-relative conditional near jumps: jb/jae/je/jne/jbe/ja rel32 (0F 82..=87)
        if b0 == 0x0F
            && pc + 5 < n
            && matches!(code[pc + 1], 0x82 | 0x83 | 0x84 | 0x85 | 0x86 | 0x87)
        {
            let rel = i32::from_le_bytes([code[pc + 2], code[pc + 3], code[pc + 4], code[pc + 5]]);
            let next_pc = pc + 6;
            let target = (next_pc as isize) + (rel as isize);
            if !allow_fused_loops && (rel <= 0 || target < 0 || (target as usize) >= n) {
                return Err(JitError::ForbiddenIndirectBranch(pc));
            }
            jump_targets.push((pc, target, rel));
            pc = next_pc;
            continue;
        }
        if b0 == 0xF3 {
            // ONLY allow 64-bit POPCNT: F3 [48|49|4C|4D] 0F B8 modrm (5 bytes)
            if pc + 4 < n
                && matches!(code[pc + 1], 0x48 | 0x49 | 0x4C | 0x4D)
                && code[pc + 2] == 0x0F
                && code[pc + 3] == 0xB8
            {
                if tier == JitTier::Tier0Portable {
                    return Err(JitError::TierIsaViolation {
                        tier,
                        offset: pc,
                        reason: "POPCNT (F3 0F B8) forbidden in Tier 0 portable SWAR".into(),
                    });
                }
                popcnt_count += 1;
                pc += 5;
                continue;
            }
            return Err(JitError::ForbiddenFloatOpcode(pc));
        }
        if b0 == 0xC4 {
            // ONLY allow 64-bit VEX3 map=0F38 (0x02) BMI1 ANDN (0xF2) or BMI2 SHLX/SHRX (0xF7)
            if pc + 4 < n
                && (code[pc + 1] & 0x1F) == 0x02
                && matches!(code[pc + 3], 0xF2 | 0xF7)
            {
                if tier != JitTier::Tier2Bmi {
                    return Err(JitError::TierIsaViolation {
                        tier,
                        offset: pc,
                        reason: "VEX BMI1/BMI2 (C4) forbidden below Tier 2".into(),
                    });
                }
                vex_count += 1;
                pc += 5;
                continue;
            }
            return Err(JitError::ForbiddenFloatOpcode(pc));
        }
        if matches!(b0, 0x48 | 0x49 | 0x4C | 0x4D | 0x4F) && pc + 1 < n {
            let op = code[pc + 1];
            match op {
                // movabs r64, imm64: REX + (B8..BF) + imm64 (10 bytes)
                0xB8..=0xBF if pc + 9 < n => {
                    pc += 10;
                    continue;
                }
                // mov/add/and/or/xor/sub/cmp r/m64, r64: REX + op + modrm (3 bytes)
                0x01 | 0x09 | 0x21 | 0x29 | 0x31 | 0x39 | 0x89 if pc + 2 < n => {
                    pc += 3;
                    continue;
                }
                // Fused-loop 64-bit read from [rdi]: mov r9, qword ptr [rdi] (4C 8B 0F)
                0x8B if allow_fused_loops && b0 == 0x4C && pc + 2 < n && code[pc + 2] == 0x0F => {
                    pc += 3;
                    continue;
                }
                // shr/shl r64, 1 (D1) or r64, cl (D3): REX + op + modrm (3 bytes)
                0xD1 | 0xD3 if pc + 2 < n => {
                    pc += 3;
                    continue;
                }
                // not r64: REX + F7 + modrm(/2, i.e. bits [5:3] == 2) (3 bytes)
                0xF7 if pc + 2 < n && ((code[pc + 2] >> 3) & 7) == 2 => {
                    pc += 3;
                    continue;
                }
                // cmp/and/add/sub r64, imm8 or shl/shr r64, imm8: REX + (83|C1) + modrm + imm8 (4 bytes)
                0x83 | 0xC1 if pc + 3 < n => {
                    pc += 4;
                    continue;
                }
                // and/add/cmp r64, imm32 (81) or mov r64, imm32 (C7): REX + op + modrm + imm32 (7 bytes)
                0x81 | 0xC7 if pc + 6 < n => {
                    pc += 7;
                    continue;
                }
                // lea r64, [r64 + r64*2] (SIB): REX + 8D + modrm + sib (4 bytes)
                0x8D if pc + 3 < n => {
                    pc += 4;
                    continue;
                }
                // Two-byte 0F integer ops: cmovg (0F 4F) / imul (0F AF): REX + 0F + op2 + modrm (4 bytes)
                0x0F if pc + 3 < n && matches!(code[pc + 2], 0x4F | 0xAF) => {
                    pc += 4;
                    continue;
                }
                _ => {
                    return Err(JitError::UnwhitelistedOpcode {
                        offset: pc,
                        byte: op,
                    });
                }
            }
        }

        return Err(JitError::UnwhitelistedOpcode {
            offset: pc,
            byte: b0,
        });
    }

    // Second pass: verify EVERY relative forward/backward jump target lands strictly
    // inside [0, n) AND strictly on a decoded instruction boundary!
    let mut backward_jump_count = 0usize;
    for &(jump_pc, target, rel) in &jump_targets {
        if target < 0 || (target as usize) >= n {
            return Err(JitError::JumpOutOfBounds {
                offset: jump_pc,
                target,
            });
        }
        let target_u = target as usize;
        if insn_boundaries.binary_search(&target_u).is_err() {
            return Err(JitError::JumpMidInstruction {
                offset: jump_pc,
                target: target_u,
            });
        }
        if rel < 0 {
            backward_jump_count += 1;
        }
    }

    let digest = sha256_bytes(code);
    let audit = TierOpcodeAudit {
        tier,
        total_bytes: code.len(),
        popcnt_count,
        vex_count,
        sha256: digest,
        sha256_hex: sha256_hex(&digest),
    };
    let bounds = VerifiedFusedBounds {
        tier,
        code_len: code.len(),
        sha256: digest,
        backward_jump_count,
        total_jump_count: jump_targets.len(),
    };
    Ok((audit, bounds))
}

/// Decode and strictly whitelist every x86-64 instruction inside `code`, also enforcing
/// `tier`-specific ISA boundaries (`Tier0Portable` forbids `POPCNT` and VEX; `Tier1Popcnt`
/// forbids VEX; `Tier2Bmi` permits verified `POPCNT` + VEX `andn`/`shlx`/`shrx`).
pub fn verify_tier_machine_code(tier: JitTier, code: &[u8]) -> Result<TierOpcodeAudit, JitError> {
    verify_machine_code_inner(tier, code, false).map(|(audit, _)| audit)
}

/// Verify a fused-cut loop kernel (`allow_fused_loops = true`), proving every forward and
/// backward relative jump lands strictly on a decoded instruction boundary inside `[0, len)`
/// and minting a sealed `VerifiedFusedBounds` compile-time witness token.
pub fn verify_fused_tier_machine_code(
    tier: JitTier,
    code: &[u8],
) -> Result<(TierOpcodeAudit, VerifiedFusedBounds), JitError> {
    verify_machine_code_inner(tier, code, true)
}

/// Verify general x86-64 machine code against the maximal safe whitelist (`Tier2Bmi`).
pub fn verify_machine_code(code: &[u8]) -> Result<[u8; 32], JitError> {
    verify_tier_machine_code(JitTier::Tier2Bmi, code).map(|a| a.sha256)
}

/// Typed x86-64 integer/POPCNT/BMI1/BMI2 micro-emitter (zero floats, zero syscalls, zero indirect jumps).
pub struct X86Emitter {
    buf: Vec<u8>,
}

impl X86Emitter {
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(512),
        }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    pub fn pos(&self) -> usize {
        self.buf.len()
    }

    pub fn emit(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// `movabs r64, imm64` (`reg` in `0..16`).
    pub fn movabs(&mut self, reg: u8, imm: u64) {
        let rex = 0x48 | ((reg >> 3) & 1);
        self.buf.push(rex);
        self.buf.push(0xB8 + (reg & 7));
        self.buf.extend_from_slice(&imm.to_le_bytes());
    }

    /// Emit a forward `0F op2 rel32` conditional jump placeholder, returning the disp32 offset.
    pub fn jcc_rel32_placeholder(&mut self, op2: u8) -> usize {
        self.buf.extend_from_slice(&[0x0F, op2, 0, 0, 0, 0]);
        self.buf.len() - 4
    }

    /// Emit a forward `E9 rel32` unconditional jump placeholder, returning the disp32 offset.
    pub fn jmp_rel32_placeholder(&mut self) -> usize {
        self.buf.extend_from_slice(&[0xE9, 0, 0, 0, 0]);
        self.buf.len() - 4
    }

    /// Emit a backward or forward `0F op2 rel32` conditional jump directly to `target_pos`.
    pub fn jcc_rel32_to(&mut self, op2: u8, target_pos: usize) {
        let next_pc = self.buf.len() + 6;
        let rel = (target_pos as isize - next_pc as isize) as i32;
        self.buf.push(0x0F);
        self.buf.push(op2);
        self.buf.extend_from_slice(&rel.to_le_bytes());
    }

    /// Patch a previously emitted `0F 8x rel32` or `E9 rel32` jump placeholder at `disp_offset`.
    pub fn patch_rel32(&mut self, disp_offset: usize) {
        let next_pc = disp_offset + 4;
        let rel = (self.buf.len() as isize - next_pc as isize) as i32;
        self.buf[disp_offset..disp_offset + 4].copy_from_slice(&rel.to_le_bytes());
    }

    /// Emit 64-bit portable SWAR popcount on register `reg` (`0 = rax` or `2 = rdx`),
    /// clobbering `rcx` and `r11`. ZERO `POPCNT`, ZERO VEX bytes.
    fn emit_swar_popcnt(&mut self, dst_is_rdx: bool) {
        if !dst_is_rdx {
            // Input/output in rax; clobbers rcx, r11
            self.emit(&[0x49, 0x89, 0xC3]); // mov r11, rax
            self.emit(&[0x49, 0xD1, 0xEB]); // shr r11, 1
            self.movabs(1, 0x5555_5555_5555_5555); // movabs rcx, 0x5555...
            self.emit(&[0x49, 0x21, 0xCB]); // and r11, rcx
            self.emit(&[0x4C, 0x29, 0xD8]); // sub rax, r11
            self.movabs(1, 0x3333_3333_3333_3333);
            self.emit(&[0x49, 0x89, 0xC3]); // mov r11, rax
            self.emit(&[0x48, 0x21, 0xC8]); // and rax, rcx
            self.emit(&[0x49, 0xC1, 0xEB, 0x02]); // shr r11, 2
            self.emit(&[0x49, 0x21, 0xCB]); // and r11, rcx
            self.emit(&[0x4C, 0x01, 0xD8]); // add rax, r11
            self.emit(&[0x49, 0x89, 0xC3]); // mov r11, rax
            self.emit(&[0x49, 0xC1, 0xEB, 0x04]); // shr r11, 4
            self.emit(&[0x4C, 0x01, 0xD8]); // add rax, r11
            self.movabs(1, 0x0F0F_0F0F_0F0F_0F0F);
            self.emit(&[0x48, 0x21, 0xC8]); // and rax, rcx
            self.movabs(1, 0x0101_0101_0101_0101);
            self.emit(&[0x48, 0x0F, 0xAF, 0xC1]); // imul rax, rcx
            self.emit(&[0x48, 0xC1, 0xE8, 0x38]); // shr rax, 56
        } else {
            // Input/output in rdx; clobbers rcx, r11
            self.emit(&[0x49, 0x89, 0xD3]); // mov r11, rdx
            self.emit(&[0x49, 0xD1, 0xEB]); // shr r11, 1
            self.movabs(1, 0x5555_5555_5555_5555);
            self.emit(&[0x49, 0x21, 0xCB]); // and r11, rcx
            self.emit(&[0x4C, 0x29, 0xDA]); // sub rdx, r11
            self.movabs(1, 0x3333_3333_3333_3333);
            self.emit(&[0x49, 0x89, 0xD3]); // mov r11, rdx
            self.emit(&[0x48, 0x21, 0xCA]); // and rdx, rcx
            self.emit(&[0x49, 0xC1, 0xEB, 0x02]); // shr r11, 2
            self.emit(&[0x49, 0x21, 0xCB]); // and r11, rcx
            self.emit(&[0x4C, 0x01, 0xDA]); // add rdx, r11
            self.emit(&[0x49, 0x89, 0xD3]); // mov r11, rdx
            self.emit(&[0x49, 0xC1, 0xEB, 0x04]); // shr r11, 4
            self.emit(&[0x4C, 0x01, 0xDA]); // add rdx, r11
            self.movabs(1, 0x0F0F_0F0F_0F0F_0F0F);
            self.emit(&[0x48, 0x21, 0xCA]); // and rdx, rcx
            self.movabs(1, 0x0101_0101_0101_0101);
            self.emit(&[0x48, 0x0F, 0xAF, 0xD1]); // imul rdx, rcx
            self.emit(&[0x48, 0xC1, 0xEA, 0x38]); // shr rdx, 56
        }
    }
}

impl Default for X86Emitter {
    fn default() -> Self {
        Self::new()
    }
}

/// Emit real stateful x86-64 blind Q4 register transition kernel for `tier`:
/// `extern "sysv64" fn(meta: u64, carrier: u64, step_op: u64, adm_mask: u64) -> BlindRegPair`.
///
/// Mutates arbitrary runtime `(vertex in 0..15, ordered 2-bit carrier[0..31], len, dwell_m)`
/// across any atomic `(+eps@e1..e4, -eps@e1..e4, 0_H, 0_D)` strictly gated by `adm_mask`.
/// ZERO `class_id` constant tables! `+eps` and `-eps` execute identical branchless instructions.
pub fn emit_stateful_step_kernel_bytes(tier: JitTier) -> Vec<u8> {
    let mut e = X86Emitter::new();
    let use_bmi = tier == JitTier::Tier2Bmi;

    // mov rax, rdi (meta_in)
    e.emit(&[0x48, 0x89, 0xF8]);
    // mov r8, rdx; and r8, 3 (kind = 0,1,2,3)
    e.emit(&[0x49, 0x89, 0xD0]);
    e.emit(&[0x49, 0x83, 0xE0, 0x03]);
    // mov r9, rdx; shr r9, 2; and r9, 3 (axis = 0..3)
    e.emit(&[0x49, 0x89, 0xD1]);
    e.emit(&[0x49, 0xC1, 0xE9, 0x02]);
    e.emit(&[0x49, 0x83, 0xE1, 0x03]);

    // Determine adm_slot in r10: axis if kind<2; 4 if kind==2; 5 if kind==3
    e.emit(&[0x4D, 0x89, 0xCA]); // mov r10, r9
    e.emit(&[0x49, 0x83, 0xF8, 0x02]); // cmp r8, 2
    let jb_adm = e.jcc_rel32_placeholder(0x82); // jb .Ladm_ready
    e.emit(&[0x49, 0xC7, 0xC2, 0x04, 0x00, 0x00, 0x00]); // mov r10, 4
    let je_adm = e.jcc_rel32_placeholder(0x84); // je .Ladm_ready
    e.emit(&[0x49, 0xC7, 0xC2, 0x05, 0x00, 0x00, 0x00]); // mov r10, 5

    // .Ladm_ready:
    e.patch_rel32(jb_adm);
    e.patch_rel32(je_adm);
    if use_bmi {
        // shrx r11, rcx, r10  (BMI2 VEX!)
        e.emit(&[0xC4, 0x62, 0xAB, 0xF7, 0xD9]);
    } else {
        // mov r11, rcx; mov rcx, r10; shr r11, cl
        e.emit(&[0x49, 0x89, 0xCB]);
        e.emit(&[0x4C, 0x89, 0xD1]);
        e.emit(&[0x49, 0xD3, 0xEB]);
    }
    e.emit(&[0x49, 0x83, 0xE3, 0x01]); // and r11, 1
    e.emit(&[0x49, 0x83, 0xFB, 0x00]); // cmp r11, 0
    let je_blocked = e.jcc_rel32_placeholder(0x84); // je .Lblocked

    // Dispatch kind: ==2 -> hinge, >2 -> dwell, <2 -> edge (Pos/Neg identical path)
    e.emit(&[0x49, 0x83, 0xF8, 0x02]); // cmp r8, 2
    let je_hinge = e.jcc_rel32_placeholder(0x84); // je .Lhinge
    let ja_dwell = e.jcc_rel32_placeholder(0x87); // ja .Ldwell

    // --- Edge (+eps kind=0 -> trit=1; -eps kind=1 -> trit=2) ---
    if use_bmi {
        e.emit(&[0x49, 0xC7, 0xC2, 0x01, 0x00, 0x00, 0x00]); // mov r10, 1
        e.emit(&[0xC4, 0x42, 0xB1, 0xF7, 0xD2]); // shlx r10, r10, r9
    } else {
        e.emit(&[0x4C, 0x89, 0xC9]); // mov rcx, r9
        e.emit(&[0x49, 0xC7, 0xC2, 0x01, 0x00, 0x00, 0x00]); // mov r10, 1
        e.emit(&[0x49, 0xD3, 0xE2]); // shl r10, cl
    }
    e.emit(&[0x4C, 0x31, 0xD0]); // xor rax, r10 (flip Q4Vertex bit)
    e.emit(&[0x49, 0x89, 0xC2]); // mov r10, rax
    e.emit(&[0x49, 0xC1, 0xEA, 0x08]); // shr r10, 8
    e.emit(&[0x49, 0x83, 0xE2, 0x1F]); // and r10, 31 (len)
    e.emit(&[0x49, 0x83, 0xFA, 0x1F]); // cmp r10, 31
    let jae_edge_full = e.jcc_rel32_placeholder(0x83); // jae .Ldone_edge
    e.emit(&[0x4C, 0x89, 0xD1]); // mov rcx, r10
    e.emit(&[0x48, 0x01, 0xC9]); // add rcx, rcx (2 * len)
    e.emit(&[0x49, 0xC7, 0xC3, 0x03, 0x00, 0x00, 0x00]); // mov r11, 3
    if use_bmi {
        e.emit(&[0xC4, 0x42, 0xF1, 0xF7, 0xDB]); // shlx r11, r11, rcx
        e.emit(&[0xC4, 0xE2, 0xA0, 0xF2, 0xF6]); // andn rsi, r11, rsi
        e.emit(&[0x4D, 0x89, 0xC3]); // mov r11, r8
        e.emit(&[0x49, 0x83, 0xC3, 0x01]); // add r11, 1 (trit = kind + 1)
        e.emit(&[0xC4, 0x42, 0xF1, 0xF7, 0xDB]); // shlx r11, r11, rcx
    } else {
        e.emit(&[0x49, 0xD3, 0xE3]); // shl r11, cl
        e.emit(&[0x49, 0xF7, 0xD3]); // not r11
        e.emit(&[0x4C, 0x21, 0xDE]); // and rsi, r11
        e.emit(&[0x4D, 0x89, 0xC3]); // mov r11, r8
        e.emit(&[0x49, 0x83, 0xC3, 0x01]); // add r11, 1
        e.emit(&[0x49, 0xD3, 0xE3]); // shl r11, cl
    }
    e.emit(&[0x4C, 0x09, 0xDE]); // or rsi, r11
    e.emit(&[0x49, 0xC7, 0xC2, 0x00, 0x01, 0x00, 0x00]); // mov r10, 256
    e.emit(&[0x4C, 0x01, 0xD0]); // add rax, r10 (len += 1)
    e.patch_rel32(jae_edge_full);
    e.emit(&[0x48, 0x89, 0xF2]); // mov rdx, rsi
    e.emit(&[0xC3]); // ret

    // --- Hinge (0_H -> clears dwell_m, appends trit 0b11 if len < 31) ---
    e.patch_rel32(je_hinge);
    e.emit(&[0x49, 0xC7, 0xC2, 0x00, 0x00, 0xFF, 0x00]); // mov r10, 0xFF0000
    if use_bmi {
        e.emit(&[0xC4, 0xE2, 0xA8, 0xF2, 0xC0]); // andn rax, r10, rax
    } else {
        e.emit(&[0x49, 0xF7, 0xD2]); // not r10
        e.emit(&[0x4C, 0x21, 0xD0]); // and rax, r10
    }
    e.emit(&[0x49, 0x89, 0xC2]); // mov r10, rax
    e.emit(&[0x49, 0xC1, 0xEA, 0x08]); // shr r10, 8
    e.emit(&[0x49, 0x83, 0xE2, 0x1F]); // and r10, 31
    e.emit(&[0x49, 0x83, 0xFA, 0x1F]); // cmp r10, 31
    let jae_hinge_full = e.jcc_rel32_placeholder(0x83); // jae .Ldone_hinge
    e.emit(&[0x4C, 0x89, 0xD1]); // mov rcx, r10
    e.emit(&[0x48, 0x01, 0xC9]); // add rcx, rcx
    e.emit(&[0x49, 0xC7, 0xC3, 0x03, 0x00, 0x00, 0x00]); // mov r11, 3
    if use_bmi {
        e.emit(&[0xC4, 0x42, 0xF1, 0xF7, 0xDB]); // shlx r11, r11, rcx
        e.emit(&[0xC4, 0xE2, 0xA0, 0xF2, 0xF6]); // andn rsi, r11, rsi
        e.emit(&[0x49, 0xC7, 0xC3, 0x03, 0x00, 0x00, 0x00]); // mov r11, 3
        e.emit(&[0xC4, 0x42, 0xF1, 0xF7, 0xDB]); // shlx r11, r11, rcx
    } else {
        e.emit(&[0x49, 0xD3, 0xE3]); // shl r11, cl
        e.emit(&[0x49, 0xF7, 0xD3]); // not r11
        e.emit(&[0x4C, 0x21, 0xDE]); // and rsi, r11
        e.emit(&[0x49, 0xC7, 0xC3, 0x03, 0x00, 0x00, 0x00]); // mov r11, 3
        e.emit(&[0x49, 0xD3, 0xE3]); // shl r11, cl
    }
    e.emit(&[0x4C, 0x09, 0xDE]); // or rsi, r11
    e.emit(&[0x49, 0xC7, 0xC2, 0x00, 0x01, 0x00, 0x00]); // mov r10, 256
    e.emit(&[0x4C, 0x01, 0xD0]); // add rax, r10
    e.patch_rel32(jae_hinge_full);
    e.emit(&[0x48, 0x89, 0xF2]); // mov rdx, rsi
    e.emit(&[0xC3]); // ret

    // --- Dwell (0_D -> dwell_m = (dwell_m + 1) & 0xFF, 0 carrier growth!) ---
    e.patch_rel32(ja_dwell);
    e.emit(&[0x49, 0x89, 0xC2]); // mov r10, rax
    e.emit(&[0x49, 0xC1, 0xEA, 0x10]); // shr r10, 16
    e.emit(&[0x49, 0x81, 0xE2, 0xFF, 0x00, 0x00, 0x00]); // and r10, 0xFF
    e.emit(&[0x49, 0x83, 0xC2, 0x01]); // add r10, 1
    e.emit(&[0x49, 0x81, 0xE2, 0xFF, 0x00, 0x00, 0x00]); // and r10, 0xFF
    e.emit(&[0x49, 0xC1, 0xE2, 0x10]); // shl r10, 16
    e.emit(&[0x49, 0xC7, 0xC3, 0x00, 0x00, 0xFF, 0x00]); // mov r11, 0xFF0000
    if use_bmi {
        e.emit(&[0xC4, 0xE2, 0xA0, 0xF2, 0xC0]); // andn rax, r11, rax
    } else {
        e.emit(&[0x49, 0xF7, 0xD3]); // not r11
        e.emit(&[0x4C, 0x21, 0xD8]); // and rax, r11
    }
    e.emit(&[0x4C, 0x09, 0xD0]); // or rax, r10
    e.emit(&[0x48, 0x89, 0xF2]); // mov rdx, rsi
    e.emit(&[0xC3]); // ret

    // --- Blocked (adm_bit == 0 -> state returned unchanged) ---
    e.patch_rel32(je_blocked);
    e.emit(&[0x48, 0x89, 0xF2]); // mov rdx, rsi
    e.emit(&[0xC3]); // ret

    e.into_bytes()
}

/// Emit tier-specific DN02 window-clipping kernel operating on arbitrary runtime
/// `(trit_word: rdi, width: rsi) -> rax = plus | (minus << 8) | (P << 16) | (Q << 24)`:
/// - `Tier0Portable`: 64-bit SWAR popcount + `not`/`and` (ZERO `POPCNT`, ZERO VEX)
/// - `Tier1Popcnt`: `not`/`and` + hardware `POPCNT` (ZERO VEX)
/// - `Tier2Bmi`: VEX BMI1 `andn` + hardware `POPCNT` + `cmovg`.
pub fn emit_dn02_clip_kernel_bytes(tier: JitTier) -> Vec<u8> {
    let mut e = X86Emitter::new();
    e.movabs(8, crate::trit_word::M_LO_31);
    e.emit(&[0x49, 0x89, 0xF9]); // mov r9, rdi
    e.emit(&[0x4D, 0x21, 0xC1]); // and r9, r8 (lo)
    e.emit(&[0x49, 0x89, 0xFA]); // mov r10, rdi
    e.emit(&[0x49, 0xD1, 0xEA]); // shr r10, 1
    e.emit(&[0x4D, 0x21, 0xC2]); // and r10, r8 (hi)

    match tier {
        JitTier::Tier0Portable => {
            // pos_lanes = (~hi) & lo -> rax
            e.emit(&[0x4C, 0x89, 0xD0]); // mov rax, r10
            e.emit(&[0x48, 0xF7, 0xD0]); // not rax
            e.emit(&[0x4C, 0x21, 0xC8]); // and rax, r9
            e.emit_swar_popcnt(false); // rax = plus
            // neg_lanes = (~lo) & hi -> rdx
            e.emit(&[0x4C, 0x89, 0xCA]); // mov rdx, r9
            e.emit(&[0x48, 0xF7, 0xD2]); // not rdx
            e.emit(&[0x4C, 0x21, 0xD2]); // and rdx, r10
            e.emit_swar_popcnt(true); // rdx = minus
            e.emit(&[0x48, 0x89, 0xD1]); // mov rcx, rdx (minus in rcx)
        }
        JitTier::Tier1Popcnt => {
            e.emit(&[0x4D, 0x89, 0xD3]); // mov r11, r10
            e.emit(&[0x49, 0xF7, 0xD3]); // not r11
            e.emit(&[0x4D, 0x21, 0xCB]); // and r11, r9 (pos_lanes)
            e.emit(&[0xF3, 0x49, 0x0F, 0xB8, 0xC3]); // popcnt rax, r11 (plus)
            e.emit(&[0x4D, 0x89, 0xCB]); // mov r11, r9
            e.emit(&[0x49, 0xF7, 0xD3]); // not r11
            e.emit(&[0x4D, 0x21, 0xD3]); // and r11, r10 (neg_lanes)
            e.emit(&[0xF3, 0x49, 0x0F, 0xB8, 0xCB]); // popcnt rcx, r11 (minus)
        }
        JitTier::Tier2Bmi => {
            e.emit(&[0xC4, 0x42, 0xA8, 0xF2, 0xD9]); // andn r11, r10, r9 (pos_lanes)
            e.emit(&[0xF3, 0x49, 0x0F, 0xB8, 0xC3]); // popcnt rax, r11 (plus)
            e.emit(&[0xC4, 0x42, 0xB0, 0xF2, 0xDA]); // andn r11, r9, r10 (neg_lanes)
            e.emit(&[0xF3, 0x49, 0x0F, 0xB8, 0xCB]); // popcnt rcx, r11 (minus)
        }
    }

    // Clip active = plus + minus against width (rsi) -> P, Q
    e.emit(&[0x49, 0x89, 0xC0]); // mov r8, rax
    e.emit(&[0x49, 0x01, 0xC8]); // add r8, rcx (active)
    e.emit(&[0x4D, 0x89, 0xC2]); // mov r10, r8 (rho_w)
    e.emit(&[0x49, 0x39, 0xF2]); // cmp r10, rsi
    e.emit(&[0x4C, 0x0F, 0x4F, 0xD6]); // cmovg r10, rsi
    e.emit(&[0x4F, 0x8D, 0x1C, 0x52]); // lea r11, [r10 + r10*2] (P = 3 * rho_w)
    e.emit(&[0x4D, 0x29, 0xD0]); // sub r8, r10
    e.emit(&[0x4F, 0x8D, 0x0C, 0x40]); // lea r9, [r8 + r8*2] (Q = 3 * (active - rho_w))
    e.emit(&[0x48, 0xC1, 0xE1, 0x08]); // shl rcx, 8
    e.emit(&[0x48, 0x09, 0xC8]); // or rax, rcx
    e.emit(&[0x49, 0xC1, 0xE3, 0x10]); // shl r11, 16
    e.emit(&[0x4C, 0x09, 0xD8]); // or rax, r11
    e.emit(&[0x49, 0xC1, 0xE1, 0x18]); // shl r9, 24
    e.emit(&[0x4C, 0x09, 0xC8]); // or rax, r9
    e.emit(&[0xC3]); // ret
    e.into_bytes()
}

/// Emit tier-specific read-only trit-word ledger kernel:
/// `extern "sysv64" fn(trit_word: u64) -> u64` returning `plus | (minus << 16) | (hinge << 32)`.
pub fn emit_trit_ledger_kernel_bytes(tier: JitTier) -> Vec<u8> {
    let mut e = X86Emitter::new();
    e.movabs(8, crate::trit_word::M_LO_31);
    e.emit(&[0x49, 0x89, 0xF9]); // mov r9, rdi
    e.emit(&[0x4D, 0x21, 0xC1]); // and r9, r8 (lo)
    e.emit(&[0x49, 0x89, 0xFA]); // mov r10, rdi
    e.emit(&[0x49, 0xD1, 0xEA]); // shr r10, 1
    e.emit(&[0x4D, 0x21, 0xC2]); // and r10, r8 (hi)

    match tier {
        JitTier::Tier0Portable => {
            // plus in rax
            e.emit(&[0x4C, 0x89, 0xD0]); // mov rax, r10
            e.emit(&[0x48, 0xF7, 0xD0]); // not rax
            e.emit(&[0x4C, 0x21, 0xC8]); // and rax, r9
            e.emit_swar_popcnt(false);
            // minus in rdx
            e.emit(&[0x4C, 0x89, 0xCA]); // mov rdx, r9
            e.emit(&[0x48, 0xF7, 0xD2]); // not rdx
            e.emit(&[0x4C, 0x21, 0xD2]); // and rdx, r10
            e.emit_swar_popcnt(true);
            e.emit(&[0x48, 0xC1, 0xE2, 0x10]); // shl rdx, 16
            e.emit(&[0x48, 0x09, 0xD0]); // or rax, rdx
            // hinge in rdx = lo & hi
            e.emit(&[0x4C, 0x89, 0xCA]); // mov rdx, r9
            e.emit(&[0x4C, 0x21, 0xD2]); // and rdx, r10
            e.emit_swar_popcnt(true);
            e.emit(&[0x48, 0xC1, 0xE2, 0x20]); // shl rdx, 32
            e.emit(&[0x48, 0x09, 0xD0]); // or rax, rdx
        }
        JitTier::Tier1Popcnt => {
            e.emit(&[0x4D, 0x89, 0xD3]); // mov r11, r10
            e.emit(&[0x49, 0xF7, 0xD3]); // not r11
            e.emit(&[0x4D, 0x21, 0xCB]); // and r11, r9
            e.emit(&[0xF3, 0x49, 0x0F, 0xB8, 0xC3]); // popcnt rax, r11
            e.emit(&[0x4D, 0x89, 0xCB]); // mov r11, r9
            e.emit(&[0x49, 0xF7, 0xD3]); // not r11
            e.emit(&[0x4D, 0x21, 0xD3]); // and r11, r10
            e.emit(&[0xF3, 0x49, 0x0F, 0xB8, 0xD3]); // popcnt rdx, r11
            e.emit(&[0x48, 0xC1, 0xE2, 0x10]);
            e.emit(&[0x48, 0x09, 0xD0]);
            e.emit(&[0x4D, 0x89, 0xCB]); // mov r11, r9
            e.emit(&[0x4D, 0x21, 0xD3]); // and r11, r10
            e.emit(&[0xF3, 0x49, 0x0F, 0xB8, 0xD3]); // popcnt rdx, r11
            e.emit(&[0x48, 0xC1, 0xE2, 0x20]);
            e.emit(&[0x48, 0x09, 0xD0]);
        }
        JitTier::Tier2Bmi => {
            e.emit(&[0xC4, 0x42, 0xA8, 0xF2, 0xD9]); // andn r11, r10, r9
            e.emit(&[0xF3, 0x49, 0x0F, 0xB8, 0xC3]); // popcnt rax, r11
            e.emit(&[0xC4, 0x42, 0xB0, 0xF2, 0xDA]); // andn r11, r9, r10
            e.emit(&[0xF3, 0x49, 0x0F, 0xB8, 0xD3]); // popcnt rdx, r11
            e.emit(&[0x48, 0xC1, 0xE2, 0x10]);
            e.emit(&[0x48, 0x09, 0xD0]);
            e.emit(&[0x4D, 0x89, 0xCB]); // mov r11, r9
            e.emit(&[0x4D, 0x21, 0xD3]); // and r11, r10
            e.emit(&[0xF3, 0x49, 0x0F, 0xB8, 0xD3]); // popcnt rdx, r11
            e.emit(&[0x48, 0xC1, 0xE2, 0x20]);
            e.emit(&[0x48, 0x09, 0xD0]);
        }
    }
    e.emit(&[0xC3]);
    e.into_bytes()
}

/// Convenience alias returning the Tier 2 BMI1+POPCNT trit-ledger kernel bytes.
pub fn emit_trit_ledger_popcnt_bytes() -> Vec<u8> {
    emit_trit_ledger_kernel_bytes(JitTier::Tier2Bmi)
}

/// Shared fused multi-step blind Q4 register transition loop body.
///
/// Precondition on entry:
/// - `rax` = `meta`, `rsi` = `carrier`, `rdi` = `ops_ptr: *const u8`,
///   `rbx` = `ops_len: u64`, `r12` = `adm_mask: u64`.
/// - Executes `ops[0..ops_len]` in ONE RX entry (`ops_len == 0` or `ops_len > 64` skips loop).
/// - `+eps` and `-eps` execute identical branchless instructions (`trit = kind + 1`).
fn emit_fused_cut_loop_body(e: &mut X86Emitter, tier: JitTier) {
    let use_bmi = tier == JitTier::Tier2Bmi;

    // Guard ops_len == 0 or ops_len > MAX_FUSED_CUT_OPS (64)
    e.emit(&[0x48, 0x83, 0xFB, 0x00]); // cmp rbx, 0
    let je_done = e.jcc_rel32_placeholder(0x84); // je .Ldone
    e.emit(&[0x48, 0x83, 0xFB, 0x40]); // cmp rbx, 64
    let ja_done = e.jcc_rel32_placeholder(0x87); // ja .Ldone

    let loop_top = e.pos();
    // Load next atomic step_op byte from [rdi] and advance pointer
    e.emit(&[0x0F, 0xB6, 0x17]); // movzx edx, byte ptr [rdi]
    e.emit(&[0x48, 0x83, 0xC7, 0x01]); // add rdi, 1

    // kind = rdx & 3 -> r8; axis = (rdx >> 2) & 3 -> r9
    e.emit(&[0x49, 0x89, 0xD0]); // mov r8, rdx
    e.emit(&[0x49, 0x83, 0xE0, 0x03]); // and r8, 3
    e.emit(&[0x49, 0x89, 0xD1]); // mov r9, rdx
    e.emit(&[0x49, 0xC1, 0xE9, 0x02]); // shr r9, 2
    e.emit(&[0x49, 0x83, 0xE1, 0x03]); // and r9, 3

    // adm_slot in r10: axis if kind<2; 4 if kind==2; 5 if kind==3
    e.emit(&[0x4D, 0x89, 0xCA]); // mov r10, r9
    e.emit(&[0x49, 0x83, 0xF8, 0x02]); // cmp r8, 2
    let jb_adm = e.jcc_rel32_placeholder(0x82); // jb .Ladm_ready
    e.emit(&[0x49, 0xC7, 0xC2, 0x04, 0x00, 0x00, 0x00]); // mov r10, 4
    let je_adm = e.jcc_rel32_placeholder(0x84); // je .Ladm_ready
    e.emit(&[0x49, 0xC7, 0xC2, 0x05, 0x00, 0x00, 0x00]); // mov r10, 5

    // .Ladm_ready:
    e.patch_rel32(jb_adm);
    e.patch_rel32(je_adm);
    if use_bmi {
        // shrx r11, r12, r10  (BMI2 VEX)
        e.emit(&[0xC4, 0x42, 0xAB, 0xF7, 0xDC]);
    } else {
        e.emit(&[0x4D, 0x89, 0xE3]); // mov r11, r12
        e.emit(&[0x4C, 0x89, 0xD1]); // mov rcx, r10
        e.emit(&[0x49, 0xD3, 0xEB]); // shr r11, cl
    }
    e.emit(&[0x49, 0x83, 0xE3, 0x01]); // and r11, 1
    e.emit(&[0x49, 0x83, 0xFB, 0x00]); // cmp r11, 0
    let je_blocked = e.jcc_rel32_placeholder(0x84); // je .Lnext

    // Dispatch kind: ==2 -> hinge, >2 -> dwell, <2 -> edge (+eps/-eps identical path)
    e.emit(&[0x49, 0x83, 0xF8, 0x02]); // cmp r8, 2
    let je_hinge = e.jcc_rel32_placeholder(0x84); // je .Lhinge
    let ja_dwell = e.jcc_rel32_placeholder(0x87); // ja .Ldwell

    // --- Edge (+eps kind=0 -> trit=1; -eps kind=1 -> trit=2) ---
    if use_bmi {
        e.emit(&[0x49, 0xC7, 0xC2, 0x01, 0x00, 0x00, 0x00]); // mov r10, 1
        e.emit(&[0xC4, 0x42, 0xB1, 0xF7, 0xD2]); // shlx r10, r10, r9
    } else {
        e.emit(&[0x4C, 0x89, 0xC9]); // mov rcx, r9
        e.emit(&[0x49, 0xC7, 0xC2, 0x01, 0x00, 0x00, 0x00]); // mov r10, 1
        e.emit(&[0x49, 0xD3, 0xE2]); // shl r10, cl
    }
    e.emit(&[0x4C, 0x31, 0xD0]); // xor rax, r10 (flip Q4Vertex bit)
    e.emit(&[0x49, 0x89, 0xC2]); // mov r10, rax
    e.emit(&[0x49, 0xC1, 0xEA, 0x08]); // shr r10, 8
    e.emit(&[0x49, 0x83, 0xE2, 0x1F]); // and r10, 31 (len)
    e.emit(&[0x49, 0x83, 0xFA, 0x1F]); // cmp r10, 31
    let jae_edge_full = e.jcc_rel32_placeholder(0x83); // jae .Lnext
    e.emit(&[0x4C, 0x89, 0xD1]); // mov rcx, r10
    e.emit(&[0x48, 0x01, 0xC9]); // add rcx, rcx (2 * len)
    e.emit(&[0x49, 0xC7, 0xC3, 0x03, 0x00, 0x00, 0x00]); // mov r11, 3
    if use_bmi {
        e.emit(&[0xC4, 0x42, 0xF1, 0xF7, 0xDB]); // shlx r11, r11, rcx
        e.emit(&[0xC4, 0xE2, 0xA0, 0xF2, 0xF6]); // andn rsi, r11, rsi
        e.emit(&[0x4D, 0x89, 0xC3]); // mov r11, r8
        e.emit(&[0x49, 0x83, 0xC3, 0x01]); // add r11, 1
        e.emit(&[0xC4, 0x42, 0xF1, 0xF7, 0xDB]); // shlx r11, r11, rcx
    } else {
        e.emit(&[0x49, 0xD3, 0xE3]); // shl r11, cl
        e.emit(&[0x49, 0xF7, 0xD3]); // not r11
        e.emit(&[0x4C, 0x21, 0xDE]); // and rsi, r11
        e.emit(&[0x4D, 0x89, 0xC3]); // mov r11, r8
        e.emit(&[0x49, 0x83, 0xC3, 0x01]); // add r11, 1
        e.emit(&[0x49, 0xD3, 0xE3]); // shl r11, cl
    }
    e.emit(&[0x4C, 0x09, 0xDE]); // or rsi, r11
    e.emit(&[0x49, 0xC7, 0xC2, 0x00, 0x01, 0x00, 0x00]); // mov r10, 256
    e.emit(&[0x4C, 0x01, 0xD0]); // add rax, r10
    let jmp_edge_next = e.jmp_rel32_placeholder(); // jmp .Lnext

    // --- Hinge (0_H -> clears dwell_m, appends trit 0b11 if len < 31) ---
    e.patch_rel32(je_hinge);
    e.emit(&[0x49, 0xC7, 0xC2, 0x00, 0x00, 0xFF, 0x00]); // mov r10, 0xFF0000
    if use_bmi {
        e.emit(&[0xC4, 0xE2, 0xA8, 0xF2, 0xC0]); // andn rax, r10, rax
    } else {
        e.emit(&[0x49, 0xF7, 0xD2]); // not r10
        e.emit(&[0x4C, 0x21, 0xD0]); // and rax, r10
    }
    e.emit(&[0x49, 0x89, 0xC2]); // mov r10, rax
    e.emit(&[0x49, 0xC1, 0xEA, 0x08]); // shr r10, 8
    e.emit(&[0x49, 0x83, 0xE2, 0x1F]); // and r10, 31
    e.emit(&[0x49, 0x83, 0xFA, 0x1F]); // cmp r10, 31
    let jae_hinge_full = e.jcc_rel32_placeholder(0x83); // jae .Lnext
    e.emit(&[0x4C, 0x89, 0xD1]); // mov rcx, r10
    e.emit(&[0x48, 0x01, 0xC9]); // add rcx, rcx
    e.emit(&[0x49, 0xC7, 0xC3, 0x03, 0x00, 0x00, 0x00]); // mov r11, 3
    if use_bmi {
        e.emit(&[0xC4, 0x42, 0xF1, 0xF7, 0xDB]); // shlx r11, r11, rcx
        e.emit(&[0xC4, 0xE2, 0xA0, 0xF2, 0xF6]); // andn rsi, r11, rsi
        e.emit(&[0x49, 0xC7, 0xC3, 0x03, 0x00, 0x00, 0x00]); // mov r11, 3
        e.emit(&[0xC4, 0x42, 0xF1, 0xF7, 0xDB]); // shlx r11, r11, rcx
    } else {
        e.emit(&[0x49, 0xD3, 0xE3]); // shl r11, cl
        e.emit(&[0x49, 0xF7, 0xD3]); // not r11
        e.emit(&[0x4C, 0x21, 0xDE]); // and rsi, r11
        e.emit(&[0x49, 0xC7, 0xC3, 0x03, 0x00, 0x00, 0x00]); // mov r11, 3
        e.emit(&[0x49, 0xD3, 0xE3]); // shl r11, cl
    }
    e.emit(&[0x4C, 0x09, 0xDE]); // or rsi, r11
    e.emit(&[0x49, 0xC7, 0xC2, 0x00, 0x01, 0x00, 0x00]); // mov r10, 256
    e.emit(&[0x4C, 0x01, 0xD0]); // add rax, r10
    let jmp_hinge_next = e.jmp_rel32_placeholder(); // jmp .Lnext

    // --- Dwell (0_D -> dwell_m = (dwell_m + 1) & 0xFF, 0 carrier growth!) ---
    e.patch_rel32(ja_dwell);
    e.emit(&[0x49, 0x89, 0xC2]); // mov r10, rax
    e.emit(&[0x49, 0xC1, 0xEA, 0x10]); // shr r10, 16
    e.emit(&[0x49, 0x81, 0xE2, 0xFF, 0x00, 0x00, 0x00]); // and r10, 0xFF
    e.emit(&[0x49, 0x83, 0xC2, 0x01]); // add r10, 1
    e.emit(&[0x49, 0x81, 0xE2, 0xFF, 0x00, 0x00, 0x00]); // and r10, 0xFF
    e.emit(&[0x49, 0xC1, 0xE2, 0x10]); // shl r10, 16
    e.emit(&[0x49, 0xC7, 0xC3, 0x00, 0x00, 0xFF, 0x00]); // mov r11, 0xFF0000
    if use_bmi {
        e.emit(&[0xC4, 0xE2, 0xA0, 0xF2, 0xC0]); // andn rax, r11, rax
    } else {
        e.emit(&[0x49, 0xF7, 0xD3]); // not r11
        e.emit(&[0x4C, 0x21, 0xD8]); // and rax, r11
    }
    e.emit(&[0x4C, 0x09, 0xD0]); // or rax, r10

    // .Lnext:
    e.patch_rel32(je_blocked);
    e.patch_rel32(jae_edge_full);
    e.patch_rel32(jmp_edge_next);
    e.patch_rel32(jae_hinge_full);
    e.patch_rel32(jmp_hinge_next);
    e.emit(&[0x48, 0x83, 0xEB, 0x01]); // sub rbx, 1
    e.jcc_rel32_to(0x85, loop_top); // jne .Lloop (bounded backward jump!)

    // .Ldone:
    e.patch_rel32(je_done);
    e.patch_rel32(ja_done);
}

/// Emit fused multi-step blind Q4 cut loop kernel for `tier`:
/// `extern "sysv64" fn(meta: u64, carrier: u64, ops_ptr: *const u8, ops_len: u64, adm_mask: u64) -> BlindRegPair`.
///
/// Executes an entire cut (up to 64 atomic steps) in ONE W^X `RX` entry with zero per-step FFI calls.
pub fn emit_fused_cut_kernel_bytes(tier: JitTier) -> Vec<u8> {
    let mut e = X86Emitter::new();
    // Prologue: save rbx, r12
    e.emit(&[0x53]); // push rbx
    e.emit(&[0x41, 0x54]); // push r12
    e.emit(&[0x48, 0x89, 0xF8]); // mov rax, rdi (meta)
    e.emit(&[0x48, 0x89, 0xD7]); // mov rdi, rdx (ops_ptr)
    e.emit(&[0x48, 0x89, 0xCB]); // mov rbx, rcx (ops_len)
    e.emit(&[0x4D, 0x89, 0xC4]); // mov r12, r8  (adm_mask)

    emit_fused_cut_loop_body(&mut e, tier);

    // Epilogue: return (rax=meta, rdx=carrier)
    e.emit(&[0x48, 0x89, 0xF2]); // mov rdx, rsi
    e.emit(&[0x41, 0x5C]); // pop r12
    e.emit(&[0x5B]); // pop rbx
    e.emit(&[0xC3]); // ret
    e.into_bytes()
}

/// Emit fused multi-step cut + inline tier-specific DN02 window clip kernel:
/// `extern "sysv64" fn(meta: u64, carrier: u64, ops_ptr: *const u8, ops_len: u64, adm_mask: u64, width: u64) -> u64`.
///
/// Executes the entire cut in ONE RX entry, then computes the exact DN02 window clip on the
/// resulting ordered carrier word (`Tier 0`: SWAR 0 POPCNT / 0 VEX; `Tier 1`: POPCNT / 0 VEX;
/// `Tier 2`: VEX BMI1 `andn` + `POPCNT` + `cmovg`).
pub fn emit_fused_cut_dn02_kernel_bytes(tier: JitTier) -> Vec<u8> {
    let mut e = X86Emitter::new();
    // Prologue: save rbx, r12, r13
    e.emit(&[0x53]); // push rbx
    e.emit(&[0x41, 0x54]); // push r12
    e.emit(&[0x41, 0x55]); // push r13
    e.emit(&[0x48, 0x89, 0xF8]); // mov rax, rdi (meta)
    e.emit(&[0x48, 0x89, 0xD7]); // mov rdi, rdx (ops_ptr)
    e.emit(&[0x48, 0x89, 0xCB]); // mov rbx, rcx (ops_len)
    e.emit(&[0x4D, 0x89, 0xC4]); // mov r12, r8  (adm_mask)
    e.emit(&[0x4D, 0x89, 0xCD]); // mov r13, r9  (width)

    emit_fused_cut_loop_body(&mut e, tier);

    // Inline tier-specific DN02 clip on resulting carrier (rsi) with width (r13)
    e.emit(&[0x48, 0x89, 0xF7]); // mov rdi, rsi (trit_word)
    e.emit(&[0x4C, 0x89, 0xEE]); // mov rsi, r13 (width)
    e.movabs(8, crate::trit_word::M_LO_31);
    e.emit(&[0x49, 0x89, 0xF9]); // mov r9, rdi
    e.emit(&[0x4D, 0x21, 0xC1]); // and r9, r8 (lo)
    e.emit(&[0x49, 0x89, 0xFA]); // mov r10, rdi
    e.emit(&[0x49, 0xD1, 0xEA]); // shr r10, 1
    e.emit(&[0x4D, 0x21, 0xC2]); // and r10, r8 (hi)

    match tier {
        JitTier::Tier0Portable => {
            e.emit(&[0x4C, 0x89, 0xD0]); // mov rax, r10
            e.emit(&[0x48, 0xF7, 0xD0]); // not rax
            e.emit(&[0x4C, 0x21, 0xC8]); // and rax, r9
            e.emit_swar_popcnt(false);
            e.emit(&[0x4C, 0x89, 0xCA]); // mov rdx, r9
            e.emit(&[0x48, 0xF7, 0xD2]); // not rdx
            e.emit(&[0x4C, 0x21, 0xD2]); // and rdx, r10
            e.emit_swar_popcnt(true);
            e.emit(&[0x48, 0x89, 0xD1]); // mov rcx, rdx
        }
        JitTier::Tier1Popcnt => {
            e.emit(&[0x4D, 0x89, 0xD3]); // mov r11, r10
            e.emit(&[0x49, 0xF7, 0xD3]); // not r11
            e.emit(&[0x4D, 0x21, 0xCB]); // and r11, r9
            e.emit(&[0xF3, 0x49, 0x0F, 0xB8, 0xC3]); // popcnt rax, r11
            e.emit(&[0x4D, 0x89, 0xCB]); // mov r11, r9
            e.emit(&[0x49, 0xF7, 0xD3]); // not r11
            e.emit(&[0x4D, 0x21, 0xD3]); // and r11, r10
            e.emit(&[0xF3, 0x49, 0x0F, 0xB8, 0xCB]); // popcnt rcx, r11
        }
        JitTier::Tier2Bmi => {
            e.emit(&[0xC4, 0x42, 0xA8, 0xF2, 0xD9]); // andn r11, r10, r9
            e.emit(&[0xF3, 0x49, 0x0F, 0xB8, 0xC3]); // popcnt rax, r11
            e.emit(&[0xC4, 0x42, 0xB0, 0xF2, 0xDA]); // andn r11, r9, r10
            e.emit(&[0xF3, 0x49, 0x0F, 0xB8, 0xCB]); // popcnt rcx, r11
        }
    }

    e.emit(&[0x49, 0x89, 0xC0]); // mov r8, rax
    e.emit(&[0x49, 0x01, 0xC8]); // add r8, rcx (active)
    e.emit(&[0x4D, 0x89, 0xC2]); // mov r10, r8
    e.emit(&[0x49, 0x39, 0xF2]); // cmp r10, rsi
    e.emit(&[0x4C, 0x0F, 0x4F, 0xD6]); // cmovg r10, rsi
    e.emit(&[0x4F, 0x8D, 0x1C, 0x52]); // lea r11, [r10 + r10*2] (P)
    e.emit(&[0x4D, 0x29, 0xD0]); // sub r8, r10
    e.emit(&[0x4F, 0x8D, 0x0C, 0x40]); // lea r9, [r8 + r8*2] (Q)
    e.emit(&[0x48, 0xC1, 0xE1, 0x08]); // shl rcx, 8
    e.emit(&[0x48, 0x09, 0xC8]); // or rax, rcx
    e.emit(&[0x49, 0xC1, 0xE3, 0x10]); // shl r11, 16
    e.emit(&[0x4C, 0x09, 0xD8]); // or rax, r11
    e.emit(&[0x49, 0xC1, 0xE1, 0x18]); // shl r9, 24
    e.emit(&[0x4C, 0x09, 0xC8]); // or rax, r9

    e.emit(&[0x41, 0x5D]); // pop r13
    e.emit(&[0x41, 0x5C]); // pop r12
    e.emit(&[0x5B]); // pop rbx
    e.emit(&[0xC3]); // ret
    e.into_bytes()
}

/// Emit fused multi-word DN02 batch kernel (`words_len <= 64`) in ONE W^X `RX` entry:
/// `extern "sysv64" fn(words_ptr: *const u64, words_len: u64, width: u64) -> u64`.
///
/// Accumulates exact wrapping sum of packed DN02 clips across every word in the cut, keeping
/// `M_LO_31` live in `r8` across all iterations with zero per-word FFI dispatch.
pub fn emit_fused_dn02_batch_kernel_bytes(tier: JitTier) -> Vec<u8> {
    let mut e = X86Emitter::new();
    e.emit(&[0x53]); // push rbx
    e.emit(&[0x41, 0x54]); // push r12
    e.emit(&[0x41, 0x55]); // push r13
    e.emit(&[0x4D, 0x31, 0xE4]); // xor r12, r12 (acc = 0)
    e.emit(&[0x48, 0x89, 0xF3]); // mov rbx, rsi (words_len)
    e.emit(&[0x49, 0x89, 0xD5]); // mov r13, rdx (width)
    e.movabs(8, crate::trit_word::M_LO_31); // r8 = M_LO_31 (loop-invariant!)

    e.emit(&[0x48, 0x83, 0xFB, 0x00]); // cmp rbx, 0
    let je_done = e.jcc_rel32_placeholder(0x84);
    e.emit(&[0x48, 0x83, 0xFB, 0x40]); // cmp rbx, 64
    let ja_done = e.jcc_rel32_placeholder(0x87);

    let loop_top = e.pos();
    e.emit(&[0x4C, 0x8B, 0x0F]); // mov r9, qword ptr [rdi]
    e.emit(&[0x48, 0x83, 0xC7, 0x08]); // add rdi, 8
    e.emit(&[0x4D, 0x89, 0xCA]); // mov r10, r9
    e.emit(&[0x4D, 0x21, 0xC1]); // and r9, r8 (lo)
    e.emit(&[0x49, 0xD1, 0xEA]); // shr r10, 1
    e.emit(&[0x4D, 0x21, 0xC2]); // and r10, r8 (hi)

    match tier {
        JitTier::Tier0Portable => {
            e.emit(&[0x4C, 0x89, 0xD0]); // mov rax, r10
            e.emit(&[0x48, 0xF7, 0xD0]); // not rax
            e.emit(&[0x4C, 0x21, 0xC8]); // and rax, r9
            e.emit_swar_popcnt(false); // rax = plus
            e.emit(&[0x4C, 0x89, 0xCA]); // mov rdx, r9
            e.emit(&[0x48, 0xF7, 0xD2]); // not rdx
            e.emit(&[0x4C, 0x21, 0xD2]); // and rdx, r10
            e.emit_swar_popcnt(true); // rdx = minus
            e.emit(&[0x48, 0x89, 0xD1]); // mov rcx, rdx
        }
        JitTier::Tier1Popcnt => {
            e.emit(&[0x4D, 0x89, 0xD3]); // mov r11, r10
            e.emit(&[0x49, 0xF7, 0xD3]); // not r11
            e.emit(&[0x4D, 0x21, 0xCB]); // and r11, r9
            e.emit(&[0xF3, 0x49, 0x0F, 0xB8, 0xC3]); // popcnt rax, r11
            e.emit(&[0x4D, 0x89, 0xCB]); // mov r11, r9
            e.emit(&[0x49, 0xF7, 0xD3]); // not r11
            e.emit(&[0x4D, 0x21, 0xD3]); // and r11, r10
            e.emit(&[0xF3, 0x49, 0x0F, 0xB8, 0xCB]); // popcnt rcx, r11
        }
        JitTier::Tier2Bmi => {
            e.emit(&[0xC4, 0x42, 0xA8, 0xF2, 0xD9]); // andn r11, r10, r9
            e.emit(&[0xF3, 0x49, 0x0F, 0xB8, 0xC3]); // popcnt rax, r11
            e.emit(&[0xC4, 0x42, 0xB0, 0xF2, 0xDA]); // andn r11, r9, r10
            e.emit(&[0xF3, 0x49, 0x0F, 0xB8, 0xCB]); // popcnt rcx, r11
        }
    }

    // Clip active = rax + rcx against r13 (width), preserving r8 = M_LO_31
    e.emit(&[0x48, 0x89, 0xC2]); // mov rdx, rax
    e.emit(&[0x48, 0x01, 0xCA]); // add rdx, rcx (active)
    e.emit(&[0x49, 0x89, 0xD2]); // mov r10, rdx (rho_w)
    e.emit(&[0x4D, 0x39, 0xEA]); // cmp r10, r13
    e.emit(&[0x4D, 0x0F, 0x4F, 0xD5]); // cmovg r10, r13
    e.emit(&[0x4F, 0x8D, 0x1C, 0x52]); // lea r11, [r10 + r10*2] (P)
    e.emit(&[0x4C, 0x29, 0xD2]); // sub rdx, r10
    e.emit(&[0x4C, 0x8D, 0x0C, 0x52]); // lea r9, [rdx + rdx*2] (Q)
    e.emit(&[0x48, 0xC1, 0xE1, 0x08]); // shl rcx, 8
    e.emit(&[0x48, 0x09, 0xC8]); // or rax, rcx
    e.emit(&[0x49, 0xC1, 0xE3, 0x10]); // shl r11, 16
    e.emit(&[0x4C, 0x09, 0xD8]); // or rax, r11
    e.emit(&[0x49, 0xC1, 0xE1, 0x18]); // shl r9, 24
    e.emit(&[0x4C, 0x09, 0xC8]); // or rax, r9
    e.emit(&[0x49, 0x01, 0xC4]); // add r12, rax

    e.emit(&[0x48, 0x83, 0xEB, 0x01]); // sub rbx, 1
    e.jcc_rel32_to(0x85, loop_top); // jne .Lloop

    e.patch_rel32(je_done);
    e.patch_rel32(ja_done);
    e.emit(&[0x4C, 0x89, 0xE0]); // mov rax, r12
    e.emit(&[0x41, 0x5D]); // pop r13
    e.emit(&[0x41, 0x5C]); // pop r12
    e.emit(&[0x5B]); // pop rbx
    e.emit(&[0xC3]); // ret
    e.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scanner_enforces_tier_isa_boundaries_and_rejects_poisoned_opcodes() {
        // Tier 0: strictly ZERO POPCNT and ZERO VEX across all kernels
        for bytes in [
            emit_stateful_step_kernel_bytes(JitTier::Tier0Portable),
            emit_dn02_clip_kernel_bytes(JitTier::Tier0Portable),
            emit_trit_ledger_kernel_bytes(JitTier::Tier0Portable),
        ] {
            let a = verify_tier_machine_code(JitTier::Tier0Portable, &bytes).unwrap();
            assert_eq!(a.popcnt_count, 0);
            assert_eq!(a.vex_count, 0);
        }

        // Tier 1: hardware POPCNT > 0 on DN02/ledger, strictly ZERO VEX everywhere
        let t1_step = verify_tier_machine_code(
            JitTier::Tier1Popcnt,
            &emit_stateful_step_kernel_bytes(JitTier::Tier1Popcnt),
        )
        .unwrap();
        assert_eq!(t1_step.vex_count, 0);
        let t1_dn02 = verify_tier_machine_code(
            JitTier::Tier1Popcnt,
            &emit_dn02_clip_kernel_bytes(JitTier::Tier1Popcnt),
        )
        .unwrap();
        assert!(t1_dn02.popcnt_count >= 2);
        assert_eq!(t1_dn02.vex_count, 0);
        // Feeding Tier 1 POPCNT bytes into Tier 0 verifier MUST fail closed!
        assert!(matches!(
            verify_tier_machine_code(
                JitTier::Tier0Portable,
                &emit_dn02_clip_kernel_bytes(JitTier::Tier1Popcnt)
            ),
            Err(JitError::TierIsaViolation { .. })
        ));

        // Tier 2: VEX BMI1/BMI2 > 0 on BOTH stateful step and DN02/ledger; rejected by Tier 1!
        let t2_step = verify_tier_machine_code(
            JitTier::Tier2Bmi,
            &emit_stateful_step_kernel_bytes(JitTier::Tier2Bmi),
        )
        .unwrap();
        assert!(t2_step.vex_count >= 4);
        let t2_dn02 = verify_tier_machine_code(
            JitTier::Tier2Bmi,
            &emit_dn02_clip_kernel_bytes(JitTier::Tier2Bmi),
        )
        .unwrap();
        assert!(t2_dn02.vex_count >= 2 && t2_dn02.popcnt_count >= 2);
        assert!(matches!(
            verify_tier_machine_code(
                JitTier::Tier1Popcnt,
                &emit_dn02_clip_kernel_bytes(JitTier::Tier2Bmi)
            ),
            Err(JitError::TierIsaViolation { .. })
        ));

        // Falsifier F4(b): synthetic poisoned machine buffers MUST fail scanner
        assert!(matches!(
            verify_machine_code(&[0x0F, 0x05, 0xC3]),
            Err(JitError::ForbiddenSyscallOpcode(0))
        ));
        assert!(matches!(
            verify_machine_code(&[0xCD, 0x80, 0xC3]),
            Err(JitError::ForbiddenInt80Opcode(0))
        ));
        assert!(matches!(
            verify_machine_code(&[0xF2, 0x0F, 0x58, 0xC1, 0xC3]),
            Err(JitError::ForbiddenFloatOpcode(0))
        ));
        assert!(matches!(
            verify_machine_code(&[0xFF, 0xE0, 0xC3]),
            Err(JitError::ForbiddenIndirectBranch(0))
        ));
    }
}
