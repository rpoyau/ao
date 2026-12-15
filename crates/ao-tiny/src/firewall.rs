//! Static Stratum-1 firewalls:
//! - Window kind separation (`[u, v]` contacts vs. `(u, v]` returns / `delta_bip`)
//! - FRG prefix admission ordering (`no model before admission`)
//! - Causal cut ordering (`k_contact < k_retain < k_response`)
//! - Passive write-only observe firewall (`V04 = 304`)
//! - Linear single-use settlement permits (`G4`, `D05-D07`)
//! - Null vs. `0_H` strict type separation

use std::collections::{HashMap, HashSet};

use crate::ast::{FieldValue, Program, ScopeDecl, Stmt, WindowKind};
use crate::error::{AoError, ErrorCode, Span};

pub fn verify_program(program: &Program) -> Result<(), AoError> {
    for scope in &program.scopes {
        verify_scope(scope)?;
    }
    Ok(())
}

fn verify_scope(scope: &ScopeDecl) -> Result<(), AoError> {
    let mut passive_sinks: HashSet<String> = HashSet::new();
    let mut declared_permits: HashSet<String> = HashSet::new();
    let mut consumed_permits: HashSet<String> = HashSet::new();
    let mut declared_windows: HashMap<String, WindowKind> = HashMap::new();
    let mut mounted_paths: HashSet<String> = HashSet::new();
    let mut ctl_adm_map: HashMap<String, i64> = HashMap::new();
    let mut admitted_prefix = false;

    for stmt in &scope.stmts {
        match stmt {
            Stmt::Window(w) => {
                if w.is_contact && matches!(w.window, WindowKind::HalfOpen(_)) {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::HalfOpenWindowInContact,
                        w.span,
                        "contact window requires ClosedWindow [u, v], not HalfOpenWindow (u, v]",
                    ));
                }
                if !w.is_contact && matches!(w.window, WindowKind::Closed(_)) {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::ClosedWindowInDeltaBip,
                        w.span,
                        "returns window requires HalfOpenWindow (u, v], not ClosedWindow [u, v]",
                    ));
                }
                declared_windows.insert(w.name.clone(), w.window);
            }
            Stmt::Causal(c) => {
                if !(c.k_contact < c.k_retain && c.k_retain < c.k_response) {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::CausalOrderViolation,
                        c.span,
                        format!(
                            "strict causal ordering k_contact < k_retain < k_response violated: ({}, {}, {})",
                            c.k_contact, c.k_retain, c.k_response
                        ),
                    ));
                }
            }
            Stmt::AdmitPrefix(_) => {
                admitted_prefix = true;
            }
            Stmt::Mount(m) => {
                check_not_passive(&passive_sinks, &m.target, m.span)?;
                mounted_paths.insert(m.path.clone());
            }
            Stmt::Ctl(c) => {
                if !mounted_paths.contains(&c.path) {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::AmbientHostSyscallForbidden,
                        c.span,
                        format!("unmounted /ctl path '{}' is NOT-SELF and forbidden", c.path),
                    ));
                }
                if c.key == "adm" {
                    ctl_adm_map.insert(c.path.clone(), c.value);
                }
            }
            Stmt::Inject(inj) => {
                if !mounted_paths.contains(&inj.path) {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::AmbientHostSyscallForbidden,
                        inj.span,
                        format!("unmounted inject path '{}' is NOT-SELF and forbidden", inj.path),
                    ));
                }
            }
            Stmt::Respool(r) => {
                check_not_passive(&passive_sinks, &r.from_unspool, r.span)?;
                let Some(ref pname) = r.permit_name else {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::UnpermittedRespool,
                        r.span,
                        "static respool egress requires a bound linear single-use permit (G4)",
                    ));
                };
                check_not_passive(&passive_sinks, pname, r.span)?;
                if !declared_permits.contains(pname) {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::UnknownPermit,
                        r.span,
                        format!("respool references undeclared permit '{}'", pname),
                    ));
                }
                if !consumed_permits.insert(pname.clone()) {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::DuplicatePermitConsumption,
                        r.span,
                        format!("linear single-use permit '{}' cannot be consumed twice (G4)", pname),
                    ));
                }
            }
            Stmt::RetainRef(rr) => {
                if rr.scratch_epoch != rr.current_epoch {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::V05ScratchEscape,
                        rr.span,
                        format!(
                            "retained 0_H cell references expired 0_D scratch epoch {} != active {} (V05=305)",
                            rr.scratch_epoch, rr.current_epoch
                        ),
                    ));
                }
            }
            Stmt::ArenaWrite(aw) => {
                if aw.caller != aw.target {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::CrossOwnerArenaWrite,
                        aw.span,
                        format!(
                            "direct arena write from '{}' into foreign SELF owner '{}' is forbidden",
                            aw.caller, aw.target
                        ),
                    ));
                }
            }
            Stmt::Bypass(b) => {
                return Err(AoError::new(
                    "firewall",
                    ErrorCode::InterposedBypassForbidden,
                    b.span,
                    format!(
                        "inner chamber direct bypass to '{}' around outer interposed containment shell is forbidden",
                        b.path
                    ),
                ));
            }
            Stmt::Observe(obs) => {
                check_not_passive(&passive_sinks, &obs.source_expr, obs.span)?;
                passive_sinks.insert(obs.sink_name.clone());
            }
            Stmt::Walk(w) => {
                check_not_passive(&passive_sinks, &w.boundary, w.span)?;
            }
            Stmt::Resonate(r) => {
                check_not_passive(&passive_sinks, &r.carrier_ref, r.span)?;
                for arm in &r.arms {
                    check_not_passive(&passive_sinks, &arm.offer_target, arm.span)?;
                }
            }
            Stmt::Permit(p) => {
                check_not_passive(&passive_sinks, &p.owner, p.span)?;
                declared_permits.insert(p.name.clone());
            }
            Stmt::Settle(s) => {
                if s.surplus_only || s.permit_name.is_none() {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::SurplusOnlyEmitForbidden,
                        s.span,
                        "surplus-only packet minting without a bound linear permit is forbidden (G4/D07)",
                    ));
                }
                let pname = s.permit_name.as_ref().unwrap();
                check_not_passive(&passive_sinks, pname, s.span)?;
                if !declared_permits.contains(pname) {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::UnknownPermit,
                        s.span,
                        format!("settlement references undeclared permit '{}'", pname),
                    ));
                }
                if !consumed_permits.insert(pname.clone()) {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::DuplicatePermitConsumption,
                        s.span,
                        format!("linear single-use permit '{}' cannot be consumed twice (G4)", pname),
                    ));
                }
            }
            Stmt::Query(q) => {
                // Model evaluation before prefix admission check for FRG queries
                if matches!(q.op.as_str(), "frg_audit" | "frg_eval") && !admitted_prefix {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::ModelBeforeAdmission,
                        q.span,
                        "FRG model readout cannot evaluate before prefix admission (FRG control 1)",
                    ));
                }
                for f in &q.fields {
                    if let FieldValue::Ident(ref id) = f.value {
                        check_not_passive(&passive_sinks, id, f.span)?;
                    }
                    // Reject Null coerced into hinge field
                    if f.key == "hinge" && matches!(f.value, FieldValue::NullLit) {
                        return Err(AoError::new(
                            "firewall",
                            ErrorCode::NullToHingeCoercion,
                            f.span,
                            "Null cannot be coerced to structural hinge 0_H",
                        ));
                    }
                    // Reject ClosedWindow passed to delta_bip / rcd_pair return window
                    if matches!(q.op.as_str(), "delta_bip" | "rcd_pair") && f.key == "window" {
                        match &f.value {
                            FieldValue::Window(WindowKind::Closed(_)) => {
                                return Err(AoError::new(
                                    "firewall",
                                    ErrorCode::ClosedWindowInDeltaBip,
                                    f.span,
                                    "ClosedWindow [u, v] is forbidden for delta_bip / returns; use HalfOpenWindow (u, v]",
                                ));
                            }
                            FieldValue::Ident(wname) => {
                                if let Some(WindowKind::Closed(_)) = declared_windows.get(wname) {
                                    return Err(AoError::new(
                                        "firewall",
                                        ErrorCode::ClosedWindowInDeltaBip,
                                        f.span,
                                        format!("window '{}' is a ClosedWindow [u, v], forbidden in {}", wname, q.op),
                                    ));
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            Stmt::Target(t) => {
                if scope.role == afc_core::BoundaryRole::SelfRole {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::RepresentationLeakD2G5,
                        t.span,
                        "Stratum-2 target profile binding is forbidden above BETWEEN (D2/G5)",
                    ));
                }
                if t.wx_mode == "rwx" {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::WxRwxPageForbidden,
                        t.span,
                        "simultaneous write+exec (rwx) JIT page is strictly forbidden (WX=320)",
                    ));
                }
                if let Some(ref op) = t.opcode {
                    if matches!(
                        op.as_str(),
                        "syscall" | "int80" | "sysenter" | "addsd" | "fadd" | "jmp_ind"
                    ) {
                        return Err(AoError::new(
                            "firewall",
                            ErrorCode::JitForbiddenOpcode,
                            t.span,
                            format!("forbidden guest opcode '{}' in target profile (JIT=321)", op),
                        ));
                    }
                }
            }
            Stmt::T3bInsert(ins) => {
                if ins.source_kind == "adapter_frame" {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::RawAdapterFrameToT3b,
                        ins.span,
                        "raw unspooled AdapterFrame cannot insert directly into zero-omitting .t3b (T3B=322)",
                    ));
                }
            }
            Stmt::OctaveClose(oc) => {
                if oc.packet_ref == "none" {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::OctaveBypassWithoutPacket,
                        oc.span,
                        "outer-octave closure requires a folded BetweenPacket TurnstileEvent arrival (TURNSTILE=323)",
                    ));
                }
            }
            Stmt::CarrierFromCounts(cf) => {
                return Err(AoError::new(
                    "firewall",
                    ErrorCode::CountRebuiltCarrierForgery,
                    cf.span,
                    format!(
                        "reconstructing an OrderedCarrier from POPCNT counts '{}' is strictly forbidden (CARRIER=324)",
                        cf.counts_ref
                    ),
                ));
            }
            Stmt::HwJit(hw) => {
                if scope.role == afc_core::BoundaryRole::SelfRole {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::RepresentationLeakD2G5,
                        hw.span,
                        "Stratum-2 hw_jit controller is forbidden above BETWEEN (D2/G5)",
                    ));
                }
                for req_path in ["/hw/caps", "/hw/tier0", "/ctl/hw"] {
                    if !mounted_paths.contains(req_path) {
                        return Err(AoError::new(
                            "firewall",
                            ErrorCode::UnmountedHwNotSelf,
                            hw.span,
                            format!(
                                "unmounted '{}' is strictly NOT-SELF and unreachable (E_UNMOUNTED_HW_NOT_SELF=326)",
                                req_path
                            ),
                        ));
                    }
                }
                if hw.rapl_source != "none" {
                    check_not_passive(&passive_sinks, &hw.rapl_source, hw.span)?;
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::ObserveReentryV04,
                        hw.span,
                        format!(
                            "passive /observe/rapl telemetry '{}' cannot feed live JIT tier selection (V04=304)",
                            hw.rapl_source
                        ),
                    ));
                }
                let unexposed = (hw.requested_tier == "tier2"
                    && matches!(hw.caps_profile.as_str(), "minimal" | "constrained"))
                    || (hw.requested_tier == "tier1" && hw.caps_profile == "minimal");
                if unexposed {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::UnexposedHwCap,
                        hw.span,
                        format!(
                            "requested tier '{}' exceeds mounted /hw/caps profile '{}' (E_UNEXPOSED_HW_CAP=325)",
                            hw.requested_tier, hw.caps_profile
                        ),
                    ));
                }
            }
            Stmt::FusedCut(fc) => {
                if scope.role == afc_core::BoundaryRole::SelfRole {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::RepresentationLeakD2G5,
                        fc.span,
                        "Stratum-2 fused_cut lowering is forbidden above BETWEEN (D2/G5)",
                    ));
                }
                if fc.jump_target != "bounded_insn" {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::FusedJumpOutOfBounds,
                        fc.span,
                        format!(
                            "unbounded or mid-instruction jump target '{}' in fused_cut '{}' (FUSED=327)",
                            fc.jump_target, fc.name
                        ),
                    ));
                }
                if fc.ops_len == 0 || fc.ops_len > afc_core::MAX_FUSED_CUT_OPS {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::FusedOpsOobLength,
                        fc.span,
                        format!(
                            "fused_cut '{}' ops_len={} exceeds bounded limit 1..={} (FUSED=328)",
                            fc.name,
                            fc.ops_len,
                            afc_core::MAX_FUSED_CUT_OPS
                        ),
                    ));
                }
            }
            Stmt::LiveHwLoop(lh) => {
                if scope.role == afc_core::BoundaryRole::SelfRole {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::RepresentationLeakD2G5,
                        lh.span,
                        "Stratum-2 live_hw_loop is forbidden above BETWEEN (D2/G5)",
                    ));
                }
                for req_path in ["/hw/caps", "/hw/tier0", "/ctl/hw"] {
                    if !mounted_paths.contains(req_path) {
                        return Err(AoError::new(
                            "firewall",
                            ErrorCode::UnmountedHwNotSelf,
                            lh.span,
                            format!(
                                "unmounted '{}' is strictly NOT-SELF and unreachable (E_UNMOUNTED_HW_NOT_SELF=326)",
                                req_path
                            ),
                        ));
                    }
                }
                if lh.ctl_check != "verified"
                    || lh.min_confirm_beats == 0
                    || lh.promote_max_rho_d >= lh.demote_min_rho_d
                {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::LiveHwBypassCtl,
                        lh.span,
                        format!(
                            "live_hw_loop '{}' attempted to bypass /ctl/hw threshold verification (HW=329)",
                            lh.name
                        ),
                    ));
                }
            }
            Stmt::BareMetalProbe(bm) => {
                if scope.role == afc_core::BoundaryRole::SelfRole {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::RepresentationLeakD2G5,
                        bm.span,
                        "Stratum-2 bare_metal_probe is forbidden above BETWEEN (D2/G5)",
                    ));
                }
                if bm.rapl_mode != "passive_q_ext" {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::ObserveReentryV04,
                        bm.span,
                        format!(
                            "bare_metal_probe '{}' must quarantine RAPL as passive_q_ext (V04=304)",
                            bm.name
                        ),
                    ));
                }
            }
            Stmt::MulticoreMesh(mc) => {
                if mc.sync_kind != "wait_free_spsc" {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::SharedMutexCrossSelfForbidden,
                        mc.span,
                        format!(
                            "multicore_mesh '{}' sync_kind='{}' forbids shared mutable cross-SELF locks/pointers; only wait_free_spsc is admissible (MC=330)",
                            mc.name, mc.sync_kind
                        ),
                    ));
                }
            }
            Stmt::ElasticMem(em) => {
                if !mounted_paths.contains(&em.mount_path) || !mounted_paths.contains(&em.ctl_path)
                {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::UnmountedMemBypassForbidden,
                        em.span,
                        format!(
                            "elastic_mem '{}' references unmounted path '{}' or '{}' (MEM=332)",
                            em.name, em.mount_path, em.ctl_path
                        ),
                    ));
                }
                let ctl_clamped = ctl_adm_map.get(&em.ctl_path).copied() == Some(0);
                if em.force_grow_when_clamped
                    || (ctl_clamped && em.burst_extents > em.baseline_extents)
                {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::UnmountedMemBypassForbidden,
                        em.span,
                        format!(
                            "elastic_mem '{}' attempted extent growth while {} adm == 0 (MEM=332)",
                            em.name, em.ctl_path
                        ),
                    ));
                }
            }
            Stmt::StoreBeat(sb) => {
                if sb.surface_mode != "relational_envelope" {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::StoreByteLbaLeakAboveBetween,
                        sb.span,
                        format!(
                            "store_beat '{}' leaked physical storage surface '{}' above BETWEEN (STORE=331)",
                            sb.name, sb.surface_mode
                        ),
                    ));
                }
                if !mounted_paths.contains(&sb.mount_path) || !mounted_paths.contains(&sb.ctl_path)
                {
                    return Err(AoError::new(
                        "firewall",
                        ErrorCode::AmbientHostSyscallForbidden,
                        sb.span,
                        format!(
                            "store_beat '{}' references unmounted store/ctl path ('{}', '{}')",
                            sb.name, sb.mount_path, sb.ctl_path
                        ),
                    ));
                }
            }
            Stmt::Owner(_)
            | Stmt::Boundary(_)
            | Stmt::Carrier(_)
            | Stmt::FrgLink(_)
            | Stmt::Rebalance(_)
            | Stmt::CurlLoop(_)
            | Stmt::Unspool(_) => {}
        }
    }

    Ok(())
}

fn check_not_passive(
    passive_sinks: &HashSet<String>,
    ident: &str,
    span: Span,
) -> Result<(), AoError> {
    if passive_sinks.contains(ident) {
        return Err(AoError::new(
            "observe",
            ErrorCode::ObserveReentryV04,
            span,
            format!(
                "passive write-only observe target '{}' cannot re-enter any source expression (V04=304)",
                ident
            ),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{parse_and_check, ErrorCode};

    #[test]
    fn accepts_unicode_and_ascii_aliases() {
        let src = r#"
            """ Passive doc block """
            scope S0: a0 ⊢ (
                role = SELF;
                carrier c1 = [ ε | 0_H | -ε ];
                carrier c2 = [ +eps | 0_H | -eps ];
                returns r_win = (0, 6];
                contact c_win = [1, 4];
                causal { k_contact = 1; k_retain = 2; k_response = 3; };
                admit_prefix p0 @ 1;
                ! delta_bip { walk = w1; window = (0, 6]; };
            )
        "#;
        let prog = parse_and_check(src).unwrap();
        assert_eq!(prog.scopes.len(), 1);
    }

    #[test]
    fn rejects_passive_observe_reentry_v04() {
        let src = r#"
            scope S0: a0 |- (
                observe tap <= J_D;
                ? mirror_check { carrier = tap; };
            )
        "#;
        let err = parse_and_check(src).unwrap_err();
        assert_eq!(err.code, ErrorCode::ObserveReentryV04);
        assert_eq!(err.code.numeric_gate(), 304);
    }

    #[test]
    fn rejects_float_and_imperative_and_repr_leak() {
        let e1 = parse_and_check("scope S0: a0 |- ( causal { k_contact = 1.5; k_retain = 2; k_response = 3; }; )").unwrap_err();
        assert_eq!(e1.code, ErrorCode::FloatForbidden);

        let e2 = parse_and_check("scope S0: a0 |- ( rule foo )").unwrap_err();
        assert_eq!(e2.code, ErrorCode::ControlConstructForbidden);

        let e3 = parse_and_check("scope S0: a0 |- ( ? x { a = byte_offset; }; )").unwrap_err();
        assert_eq!(e3.code, ErrorCode::RepresentationLeakD2G5);
    }
}
