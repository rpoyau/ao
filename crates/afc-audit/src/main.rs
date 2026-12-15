#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process;

use afc_audit::run_all_gates;
use ao_target_x86_64::{run_landlock_ruleset_verification, sample_rapl_delta_passive, FusedTierKernelBundle, JitTier};

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut verify_all = false;
    let mut bare_metal_probe = false;
    let mut out_path: Option<PathBuf> = None;
    let mut perf_out_path: Option<PathBuf> = None;
    let mut bare_metal_out_path: Option<PathBuf> = None;
    let mut tmpdir_fs_hint: Option<String> = env::var("AO2_TMPDIR_FS_HINT").ok();

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--verify-all" => verify_all = true,
            "--bare-metal-probe" => bare_metal_probe = true,
            "--out" => {
                i += 1;
                if i < args.len() {
                    out_path = Some(PathBuf::from(&args[i]));
                }
            }
            "--perf-out" => {
                i += 1;
                if i < args.len() {
                    perf_out_path = Some(PathBuf::from(&args[i]));
                }
            }
            "--bare-metal-out" => {
                i += 1;
                if i < args.len() {
                    bare_metal_out_path = Some(PathBuf::from(&args[i]));
                }
            }
            "--tmpdir-fs-hint" => {
                i += 1;
                if i < args.len() {
                    tmpdir_fs_hint = Some(args[i].clone());
                }
            }
            other => {
                eprintln!("unknown argument: {}", other);
                process::exit(2);
            }
        }
        i += 1;
    }

    if !verify_all {
        eprintln!(
            "usage: afc-audit --verify-all [--bare-metal-probe] [--out <path>] [--perf-out <path>] [--bare-metal-out <path>] [--tmpdir-fs-hint <fs>]"
        );
        process::exit(2);
    }

    let (report, perf_report) = run_all_gates();
    let json = report.to_json();

    if let Some(path) = out_path {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("failed to create report parent directory");
        }
        fs::write(&path, &json).expect("failed to write acceptance report");
    }

    if let Some(path) = perf_out_path {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("failed to create perf report parent directory");
        }
        fs::write(&path, perf_report.to_json()).expect("failed to write perf report");
    }

    if bare_metal_probe || bare_metal_out_path.is_some() {
        let ll = run_landlock_ruleset_verification().expect("Landlock probe must not error");
        let f2 = FusedTierKernelBundle::compile_for_tier(JitTier::Tier2Bmi)
            .expect("Fused Tier 2 compile");
        let mut words64 = [0u64; 64];
        for (idx, slot) in words64.iter_mut().enumerate() {
            *slot = ((idx as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15)) & 0x3FFF_FFFF_FFFF_FFFF;
        }
        let rapl = sample_rapl_delta_passive(|| {
            f2.fused_dn02_batch.run_batch(&words64, 6).unwrap_or(0)
        });
        let fs_hint_clean: String = tmpdir_fs_hint
            .unwrap_or_else(|| "default".to_string())
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/'))
            .collect();
        let receipt = format!(
            "{{\n  \"schema\": \"AO2_BAREMETAL_RECEIPT_T10_V1\",\n  \"bundle_id\": \"BND-20261215-10\",\n  \"verdict\": \"{}\",\n  \"gates_passed\": {},\n  \"gates_total\": {},\n  \"build_profile\": \"{}\",\n  \"cpu_affinity_list\": \"{}\",\n  \"tmpdir_fs_hint\": \"{}\",\n  \"landlock\": {{\"status\": \"{}\", \"abi\": {}, \"errno\": {}, \"ruleset_active\": {}, \"positive_allow\": {}, \"negative_deny\": {}}},\n  \"rapl_q_ext\": {{\"status\": \"{}\", \"path\": \"{}\", \"errno\": {}, \"delta_uj\": {}, \"v04_passive_only\": {}, \"digest_on_eq_off\": {}, \"digest\": \"{:#018x}\"}},\n  \"fused_tier2_below_17ns_ffi_floor\": {},\n  \"fused_tier2_le_tier0_dn02\": {},\n  \"live_hw_promoted_to_t2\": {},\n  \"live_hw_demoted_under_lag\": {},\n  \"multicore_scaling_mode\": \"{}\",\n  \"tier2_scaling_permille\": {},\n  \"safe_reg_scaling_permille\": {},\n  \"beat_ratio_c0_vs_c1_permille\": {}\n}}\n",
            report.verdict,
            report.gates_passed,
            report.gates_total,
            perf_report.build_profile,
            perf_report.cpu_affinity_list,
            fs_hint_clean,
            ll.status_tag,
            match ll.abi_version {
                Some(a) => a.to_string(),
                None => "null".to_string(),
            },
            ll.probe_errno,
            ll.ruleset_active,
            ll.positive_allowed_open_ok,
            ll.negative_forbidden_open_denied_eacces,
            rapl.status_tag,
            rapl.path,
            match rapl.errno {
                Some(e) => e.to_string(),
                None => "null".to_string(),
            },
            match rapl.delta_uj {
                Some(d) => d.to_string(),
                None => "null".to_string(),
            },
            rapl.v04_passive_only,
            rapl.v04_digest_on_eq_off,
            rapl.digest_on,
            perf_report.fused_tier2_below_t06_ffi_floor,
            perf_report.fused_tier2_le_tier0_on_dn02,
            perf_report.live_hw_loop.promoted_to_tier2,
            perf_report.live_hw_loop.demoted_under_controlled_lag,
            perf_report.multicore_scaling.scaling_mode,
            perf_report.multicore_scaling.tier2_scaling_permille,
            perf_report.multicore_scaling.safe_reg_scaling_permille,
            perf_report.multicore_scaling.beat_ratio_c0_vs_c1_permille,
        );
        if let Some(path) = bare_metal_out_path {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("failed to create bare-metal receipt dir");
            }
            fs::write(&path, &receipt).expect("failed to write bare-metal receipt");
        }
    }

    println!(
        "{} ({}/{} gates passed)",
        report.verdict, report.gates_passed, report.gates_total
    );
    for g in &report.gates {
        println!(
            "  [{}] {} — {}",
            if g.passed { "PASS" } else { "FAIL" },
            g.id,
            g.name
        );
    }

    if report.gates_passed != report.gates_total {
        process::exit(1);
    }
}
