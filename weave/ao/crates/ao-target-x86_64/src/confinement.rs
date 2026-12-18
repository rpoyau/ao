//! Forked OS & capability confinement worker (`PR_SET_NO_NEW_PRIVS = 1`, strict
//! `Seccomp-BPF` allowlist filter, and honest Linux Landlock ABI probe).
//!
//! Executes a verified W^X `RX` kernel inside a confined child returning exact digest
//! over pipe, plus a separate negative-control confined child proving forbidden syscalls
//! (`SYS_openat`, `SYS_socket`) fail closed with `EPERM` or `SIGSYS`.

use std::ffi::c_void;
use std::ptr;

use crate::scanner::{verify_machine_code, JitError};

const PR_SET_NO_NEW_PRIVS: i32 = 38;
const PR_SET_SECCOMP: i32 = 22;
const SECCOMP_MODE_FILTER: usize = 2;

const BPF_LD: u16 = 0x00;
const BPF_W: u16 = 0x00;
const BPF_ABS: u16 = 0x20;
const BPF_JMP: u16 = 0x05;
const BPF_JEQ: u16 = 0x10;
const BPF_K: u16 = 0x00;
const BPF_RET: u16 = 0x06;

const SECCOMP_RET_ALLOW: u32 = 0x7FFF_0000;
const SECCOMP_RET_ERRNO: u32 = 0x0005_0000;
const EPERM: u32 = 1;

// Linux x86_64 syscall numbers
const SYS_WRITE: u32 = 1;
const SYS_CLOSE: u32 = 3;
const SYS_MUNMAP: u32 = 11;
const SYS_RT_SIGRETURN: u32 = 15;
const SYS_SOCKET: i64 = 41;
const SYS_EXIT: u32 = 60;
const SYS_EXIT_GROUP: u32 = 231;
const SYS_OPENAT: i64 = 257;
const SYS_LANDLOCK_CREATE_RULESET: i64 = 444;
const SYS_LANDLOCK_ADD_RULE: i64 = 445;
const SYS_LANDLOCK_RESTRICT_SELF: i64 = 446;
const LANDLOCK_CREATE_RULESET_VERSION: u32 = 1;
const LANDLOCK_RULE_PATH_BENEATH: u32 = 1;
const LANDLOCK_ACCESS_FS_READ_FILE: u64 = 1 << 2;
const LANDLOCK_ACCESS_FS_READ_DIR: u64 = 1 << 3;
const AT_FDCWD: i64 = -100;
const O_RDONLY: i64 = 0;
const O_PATH: i64 = 0o10000000;
const O_CLOEXEC: i64 = 0o2000000;
const EACCES: u8 = 13;

#[repr(C)]
struct LandlockRulesetAttr {
    handled_access_fs: u64,
}

#[repr(C, packed)]
struct LandlockPathBeneathAttr {
    allowed_access: u64,
    parent_fd: i32,
}

const PROT_READ: i32 = 1;
const PROT_WRITE: i32 = 2;
const PROT_EXEC: i32 = 4;
const MAP_PRIVATE: i32 = 0x02;
const MAP_ANONYMOUS: i32 = 0x20;
const PAGE_SIZE: usize = 4096;

#[repr(C)]
#[derive(Clone, Copy)]
struct SockFilter {
    code: u16,
    jt: u8,
    jf: u8,
    k: u32,
}

#[repr(C)]
struct SockFprog {
    len: u16,
    filter: *const SockFilter,
}

extern "C" {
    fn fork() -> i32;
    fn pipe(fds: *mut i32) -> i32;
    fn read(fd: i32, buf: *mut c_void, count: usize) -> isize;
    fn write(fd: i32, buf: *const c_void, count: usize) -> isize;
    fn close(fd: i32) -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(status: i32) -> !;
    fn prctl(option: i32, arg2: usize, arg3: usize, arg4: usize, arg5: usize) -> i32;
    fn syscall(num: i64, ...) -> i64;
    fn mmap(
        addr: *mut c_void,
        length: usize,
        prot: i32,
        flags: i32,
        fd: i32,
        offset: isize,
    ) -> *mut c_void;
    fn mprotect(addr: *mut c_void, len: usize, prot: i32) -> i32;
    fn munmap(addr: *mut c_void, length: usize) -> i32;
}

/// Probe Linux Landlock ABI honestly without faking availability (`None` on `ENOSYS`).
pub fn probe_landlock_abi() -> (Option<i32>, i32) {
    let rc = unsafe {
        syscall(
            SYS_LANDLOCK_CREATE_RULESET,
            0usize,
            0usize,
            LANDLOCK_CREATE_RULESET_VERSION as usize,
        )
    };
    if rc >= 1 {
        (Some(rc as i32), 0)
    } else {
        let err = std::io::Error::last_os_error().raw_os_error().unwrap_or(-1);
        (None, err)
    }
}

/// Honest Linux Landlock ruleset confinement report (verified active when ABI >= 1;
/// honestly reports `ENOSYS` on VM kernels that do not expose Landlock LSM).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LandlockReport {
    pub abi_version: Option<i32>,
    pub probe_errno: i32,
    pub ruleset_active: bool,
    pub positive_allowed_open_ok: bool,
    pub negative_forbidden_open_denied_eacces: bool,
    pub status_tag: String,
}

/// Execute real Linux Landlock ruleset confinement inside a forked child when host kernel
/// exposes Landlock ABI >= 1 (`landlock_create_ruleset` -> `landlock_add_rule` ->
/// `landlock_restrict_self`), verifying BOTH positive allow (reading a file inside the
/// permitted temp dir) and negative deny (`openat("/etc/hostname")` fails with `EACCES`).
/// When the host kernel returns `ENOSYS` (38), reports that honestly without faking active status.
pub fn run_landlock_ruleset_verification() -> Result<LandlockReport, JitError> {
    let (abi_opt, probe_errno) = probe_landlock_abi();
    let Some(abi) = abi_opt else {
        return Ok(LandlockReport {
            abi_version: None,
            probe_errno,
            ruleset_active: false,
            positive_allowed_open_ok: false,
            negative_forbidden_open_denied_eacces: false,
            status_tag: format!("UNEXPOSED_KERNEL_ERRNO_{}", probe_errno),
        });
    };

    let tmp_dir = std::env::temp_dir().join(format!("ao2_landlock_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir)
        .map_err(|e| JitError::ConfinementFailed(format!("landlock mkdir failed: {}", e)))?;
    let allowed_file = tmp_dir.join("allowed_probe.txt");
    std::fs::write(&allowed_file, b"ao2_landlock_ok\n")
        .map_err(|e| JitError::ConfinementFailed(format!("landlock write failed: {}", e)))?;

    let mut dir_cstr = tmp_dir.to_string_lossy().as_bytes().to_vec();
    dir_cstr.push(0);
    let mut allowed_cstr = allowed_file.to_string_lossy().as_bytes().to_vec();
    allowed_cstr.push(0);

    let mut fds = [0i32; 2];
    if unsafe { pipe(fds.as_mut_ptr()) } != 0 {
        let _ = std::fs::remove_dir_all(&tmp_dir);
        return Err(JitError::ConfinementFailed("landlock pipe failed".into()));
    }
    let pid = unsafe { fork() };
    if pid < 0 {
        unsafe {
            close(fds[0]);
            close(fds[1]);
        }
        let _ = std::fs::remove_dir_all(&tmp_dir);
        return Err(JitError::ConfinementFailed("landlock fork failed".into()));
    }
    if pid == 0 {
        unsafe {
            close(fds[0]);
            if prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
                _exit(31);
            }
            let handled = LANDLOCK_ACCESS_FS_READ_FILE | LANDLOCK_ACCESS_FS_READ_DIR;
            let attr = LandlockRulesetAttr {
                handled_access_fs: handled,
            };
            let ruleset_fd = syscall(
                SYS_LANDLOCK_CREATE_RULESET,
                (&attr as *const LandlockRulesetAttr) as usize,
                std::mem::size_of::<LandlockRulesetAttr>(),
                0usize,
            );
            if ruleset_fd < 0 {
                _exit(32);
            }
            let dir_fd = syscall(
                SYS_OPENAT,
                AT_FDCWD,
                dir_cstr.as_ptr() as i64,
                O_PATH | O_CLOEXEC,
                0i64,
            );
            if dir_fd < 0 {
                let _ = close(ruleset_fd as i32);
                _exit(33);
            }
            let rule = LandlockPathBeneathAttr {
                allowed_access: handled,
                parent_fd: dir_fd as i32,
            };
            let add_rc = syscall(
                SYS_LANDLOCK_ADD_RULE,
                ruleset_fd as usize,
                LANDLOCK_RULE_PATH_BENEATH as usize,
                (&rule as *const LandlockPathBeneathAttr) as usize,
                0usize,
            );
            let _ = close(dir_fd as i32);
            if add_rc != 0 {
                let _ = close(ruleset_fd as i32);
                _exit(34);
            }
            let restrict_rc = syscall(SYS_LANDLOCK_RESTRICT_SELF, ruleset_fd as usize, 0usize);
            let _ = close(ruleset_fd as i32);
            if restrict_rc != 0 {
                _exit(35);
            }

            // Positive control: open permitted file inside allowed temp dir
            let ok_fd = syscall(
                SYS_OPENAT,
                AT_FDCWD,
                allowed_cstr.as_ptr() as i64,
                O_RDONLY,
                0i64,
            );
            let pos_ok = ok_fd >= 0;
            if ok_fd >= 0 {
                let _ = close(ok_fd as i32);
            }

            // Negative control: open forbidden file outside ruleset (/etc/hostname)
            let deny_path = b"/etc/hostname\0";
            let deny_fd = syscall(
                SYS_OPENAT,
                AT_FDCWD,
                deny_path.as_ptr() as i64,
                O_RDONLY,
                0i64,
            );
            let deny_errno = if deny_fd < 0 {
                std::io::Error::last_os_error().raw_os_error().unwrap_or(0) as u8
            } else {
                let _ = close(deny_fd as i32);
                0
            };
            let report = [u8::from(pos_ok), u8::from(deny_fd < 0), deny_errno, 1u8];
            let _ = write(fds[1], report.as_ptr() as *const c_void, 4);
            let _ = close(fds[1]);
            _exit(0);
        }
    }

    let mut buf = [0u8; 4];
    let mut status = 0i32;
    let nread = unsafe {
        close(fds[1]);
        let r = read(fds[0], buf.as_mut_ptr() as *mut c_void, 4);
        close(fds[0]);
        waitpid(pid, &mut status, 0);
        r
    };
    let _ = std::fs::remove_dir_all(&tmp_dir);

    let child_ok = (status & 0x7f) == 0 && ((status >> 8) & 0xff) == 0 && nread == 4;
    let positive_allowed_open_ok = child_ok && buf[0] == 1;
    let negative_forbidden_open_denied_eacces =
        child_ok && buf[1] == 1 && (buf[2] == EACCES || buf[2] == EPERM as u8);
    let ruleset_active =
        child_ok && buf[3] == 1 && positive_allowed_open_ok && negative_forbidden_open_denied_eacces;

    Ok(LandlockReport {
        abi_version: Some(abi),
        probe_errno: 0,
        ruleset_active,
        positive_allowed_open_ok,
        negative_forbidden_open_denied_eacces,
        status_tag: if ruleset_active {
            format!("ACTIVE_ABI_{}", abi)
        } else {
            format!("ABI_{}_ENFORCEMENT_FAILED", abi)
        },
    })
}

/// Strict Seccomp-BPF allowlist: permits ONLY `write`, `close`, `munmap`, `rt_sigreturn`,
/// `exit`, and `exit_group`. Every other syscall (including `openat`, `socket`, `execve`,
/// `mmap`, `mprotect`, `clone`) returns `EPERM`.
fn strict_seccomp_filter() -> [SockFilter; 9] {
    let allow = SockFilter {
        code: BPF_RET | BPF_K,
        jt: 0,
        jf: 0,
        k: SECCOMP_RET_ALLOW,
    };
    let deny = SockFilter {
        code: BPF_RET | BPF_K,
        jt: 0,
        jf: 0,
        k: SECCOMP_RET_ERRNO | EPERM,
    };
    [
        // Load seccomp_data.nr (offset 0)
        SockFilter {
            code: BPF_LD | BPF_W | BPF_ABS,
            jt: 0,
            jf: 0,
            k: 0,
        },
        SockFilter {
            code: BPF_JMP | BPF_JEQ | BPF_K,
            jt: 6,
            jf: 0,
            k: SYS_WRITE,
        },
        SockFilter {
            code: BPF_JMP | BPF_JEQ | BPF_K,
            jt: 5,
            jf: 0,
            k: SYS_CLOSE,
        },
        SockFilter {
            code: BPF_JMP | BPF_JEQ | BPF_K,
            jt: 4,
            jf: 0,
            k: SYS_MUNMAP,
        },
        SockFilter {
            code: BPF_JMP | BPF_JEQ | BPF_K,
            jt: 3,
            jf: 0,
            k: SYS_RT_SIGRETURN,
        },
        SockFilter {
            code: BPF_JMP | BPF_JEQ | BPF_K,
            jt: 2,
            jf: 0,
            k: SYS_EXIT,
        },
        SockFilter {
            code: BPF_JMP | BPF_JEQ | BPF_K,
            jt: 1,
            jf: 0,
            k: SYS_EXIT_GROUP,
        },
        deny,
        allow,
    ]
}

unsafe fn install_no_new_privs_and_seccomp() -> bool {
    if prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
        return false;
    }
    let filter = strict_seccomp_filter();
    let fprog = SockFprog {
        len: filter.len() as u16,
        filter: filter.as_ptr(),
    };
    prctl(
        PR_SET_SECCOMP,
        SECCOMP_MODE_FILTER,
        (&fprog as *const SockFprog) as usize,
        0,
        0,
    ) == 0
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfinementReport {
    pub no_new_privs_enforced: bool,
    pub seccomp_bpf_enforced: bool,
    pub landlock_abi: Option<i32>,
    pub landlock_probe_errno: i32,
    pub positive_child_exit_zero: bool,
    pub positive_rx_digest: u64,
    pub negative_openat_denied_eperm_or_sigsys: bool,
    pub negative_socket_denied_eperm_or_sigsys: bool,
}

/// Run BOTH:
/// 1. Positive-control forked confined child (`NoNewPrivs=1` + strict `Seccomp-BPF`) executing
///    the verified W^X `RX` kernel on `test_word` and returning the exact `u64` digest over pipe.
/// 2. Negative-control forked confined child attempting forbidden `openat` and `socket` syscalls,
///    proving both fail closed (`EPERM` or `SIGSYS`).
pub fn run_confined_rx_verification(
    kernel_bytes: &[u8],
    test_word: u64,
) -> Result<ConfinementReport, JitError> {
    let _ = verify_machine_code(kernel_bytes)?;
    let (landlock_abi, landlock_probe_errno) = probe_landlock_abi();

    // --- 1. Positive-control forked worker ---
    let mut fds = [0i32; 2];
    if unsafe { pipe(fds.as_mut_ptr()) } != 0 {
        return Err(JitError::ConfinementFailed("pipe failed".into()));
    }
    let pid = unsafe { fork() };
    if pid < 0 {
        unsafe {
            close(fds[0]);
            close(fds[1]);
        }
        return Err(JitError::ConfinementFailed("fork failed".into()));
    }
    if pid == 0 {
        unsafe {
            close(fds[0]);
            let ptr = mmap(
                ptr::null_mut(),
                PAGE_SIZE,
                PROT_READ | PROT_WRITE,
                MAP_PRIVATE | MAP_ANONYMOUS,
                -1,
                0,
            );
            if ptr.is_null() || ptr == (-1isize as *mut c_void) {
                _exit(11);
            }
            ptr::copy_nonoverlapping(kernel_bytes.as_ptr(), ptr as *mut u8, kernel_bytes.len());
            if mprotect(ptr, PAGE_SIZE, PROT_READ | PROT_EXEC) != 0 {
                _exit(12);
            }
            if !install_no_new_privs_and_seccomp() {
                _exit(13);
            }
            let entry: extern "sysv64" fn(u64) -> u64 = std::mem::transmute(ptr);
            let out = entry(test_word);
            let bytes = out.to_le_bytes();
            let written = write(fds[1], bytes.as_ptr() as *const c_void, bytes.len());
            let _ = munmap(ptr, PAGE_SIZE);
            close(fds[1]);
            if written == 8 {
                _exit(0);
            } else {
                _exit(14);
            }
        }
    }

    let mut buf = [0u8; 8];
    let mut status = 0i32;
    let nread = unsafe {
        close(fds[1]);
        let r = read(fds[0], buf.as_mut_ptr() as *mut c_void, 8);
        close(fds[0]);
        waitpid(pid, &mut status, 0);
        r
    };
    let pos_exit_zero = (status & 0x7f) == 0 && ((status >> 8) & 0xff) == 0 && nread == 8;
    let positive_rx_digest = u64::from_le_bytes(buf);

    // --- 2. Negative-control forked worker attempting forbidden openat & socket ---
    let mut nfds = [0i32; 2];
    if unsafe { pipe(nfds.as_mut_ptr()) } != 0 {
        return Err(JitError::ConfinementFailed("neg pipe failed".into()));
    }
    let npid = unsafe { fork() };
    if npid < 0 {
        unsafe {
            close(nfds[0]);
            close(nfds[1]);
        }
        return Err(JitError::ConfinementFailed("neg fork failed".into()));
    }
    if npid == 0 {
        unsafe {
            close(nfds[0]);
            if !install_no_new_privs_and_seccomp() {
                _exit(21);
            }
            let path = b"/etc/hostname\0";
            let rc_open = syscall(SYS_OPENAT, -100i64, path.as_ptr() as i64, 0i64, 0i64);
            let err_open = std::io::Error::last_os_error().raw_os_error().unwrap_or(0) as u8;
            let rc_sock = syscall(SYS_SOCKET, 2i64, 1i64, 0i64);
            let err_sock = std::io::Error::last_os_error().raw_os_error().unwrap_or(0) as u8;
            let report_bytes = [
                u8::from(rc_open == -1),
                err_open,
                u8::from(rc_sock == -1),
                err_sock,
            ];
            let _ = write(nfds[1], report_bytes.as_ptr() as *const c_void, 4);
            close(nfds[1]);
            _exit(0);
        }
    }

    let mut nbuf = [0u8; 4];
    let mut nstatus = 0i32;
    let nnread = unsafe {
        close(nfds[1]);
        let r = read(nfds[0], nbuf.as_mut_ptr() as *mut c_void, 4);
        close(nfds[0]);
        waitpid(npid, &mut nstatus, 0);
        r
    };
    let sigsys_killed = (nstatus & 0x7f) == 31; // SIGSYS
    let neg_openat_denied = sigsys_killed || (nnread == 4 && nbuf[0] == 1 && nbuf[1] == EPERM as u8);
    let neg_socket_denied = sigsys_killed || (nnread == 4 && nbuf[2] == 1 && nbuf[3] == EPERM as u8);

    Ok(ConfinementReport {
        no_new_privs_enforced: pos_exit_zero,
        seccomp_bpf_enforced: pos_exit_zero && neg_openat_denied && neg_socket_denied,
        landlock_abi,
        landlock_probe_errno,
        positive_child_exit_zero: pos_exit_zero,
        positive_rx_digest,
        negative_openat_denied_eperm_or_sigsys: neg_openat_denied,
        negative_socket_denied_eperm_or_sigsys: neg_socket_denied,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::emit_trit_ledger_popcnt_bytes;
    use crate::trit_word::TritRegisterWord;
    use afc_core::{CarrierAtom, OrderedCarrier};

    #[test]
    fn confined_forked_worker_executes_rx_and_blocks_forbidden_syscalls() {
        let _test_guard = crate::TestExclusiveGuard::acquire();
        let code = emit_trit_ledger_popcnt_bytes();
        let c = OrderedCarrier::from_slice(&[
            CarrierAtom::POS,
            CarrierAtom::HINGE,
            CarrierAtom::NEG,
            CarrierAtom::POS,
        ])
        .unwrap();
        let tw = TritRegisterWord::encode_ordered_carrier(&c).unwrap();
        let expected = TritRegisterWord::pack_popcnt_triad(tw.read_only_ledger_counts());

        let rep = run_confined_rx_verification(&code, tw.raw_word()).unwrap();
        assert!(rep.no_new_privs_enforced);
        assert!(rep.seccomp_bpf_enforced);
        assert!(rep.positive_child_exit_zero);
        assert_eq!(rep.positive_rx_digest, expected);
        assert!(rep.negative_openat_denied_eperm_or_sigsys);
        assert!(rep.negative_socket_denied_eperm_or_sigsys);
    }
}
