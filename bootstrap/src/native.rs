#![no_std]
//! Freestanding Linux ABI for the object embedded in the seed. The compiler
//! specializes calls and branches at build time and maps the state as RW/NX.
#![allow(dead_code)]
mod engine;
mod kernel;
use core::arch::asm;
use engine::{Op, State};

unsafe fn io(n: usize, fd: usize, ptr: *const u8, len: usize) -> isize {
    let r: isize;
    asm!("syscall",inlateout("rax") n=>r,in("rdi") fd,in("rsi") ptr,in("rdx") len,
        lateout("rcx") _,lateout("r11") _,options(nostack));
    r
}
#[no_mangle]
pub extern "C" fn ao_stop() -> ! {
    unsafe { asm!("syscall",in("rax") 60usize,in("rdi") 1usize,options(noreturn)) }
}
// Touch each zero-filled RW page exactly once before opening the first cut.
#[no_mangle]
pub unsafe extern "C" fn ao_prefault(state: *mut u8) {
    for offset in (0..core::mem::size_of::<State>()).step_by(4096) {
        state.add(offset).write_volatile(0);
    }
}
#[no_mangle]
pub extern "C" fn ao_next(s: &mut State) -> usize {
    s.size = 0;
    while s.size < s.input.len() {
        let mut c = 0u8;
        let r = unsafe { io(0, 0, &mut c, 1) };
        if r == -4 {
            continue;
        }
        if r < 0 {
            ao_stop()
        }
        if r == 0 || c == 10 {
            break;
        }
        s.input[s.size] = c;
        s.size += 1;
    }
    s.size
}
#[no_mangle]
pub extern "C" fn ao_step(s: &mut State, op: &Op) {
    if s.apply(op, 2).is_none() {
        ao_stop()
    }
}
#[no_mangle]
pub extern "C" fn ao_flush(s: &mut State) {
    let mut pos = 0;
    while pos < s.used {
        let written = unsafe { io(1, 1, s.output[pos..].as_ptr(), s.used - pos) };
        if written == -4 {
            continue;
        }
        if written <= 0 {
            ao_stop()
        }
        pos += written as usize
    }
    s.used = 0;
}
// No libc. Keep the byte loops volatile to avoid recursive LLVM intrinsics.
#[no_mangle]
pub unsafe extern "C" fn memcpy(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    for i in 0..n {
        d.add(i).write_volatile(s.add(i).read_volatile())
    }
    d
}
#[no_mangle]
pub unsafe extern "C" fn memmove(d: *mut u8, s: *const u8, n: usize) -> *mut u8 {
    if (d as usize) < (s as usize) {
        return memcpy(d, s, n);
    }
    for i in (0..n).rev() {
        d.add(i).write_volatile(s.add(i).read_volatile())
    }
    d
}
#[no_mangle]
pub unsafe extern "C" fn memset(d: *mut u8, s: i32, n: usize) -> *mut u8 {
    for i in 0..n {
        d.add(i).write_volatile(s as u8)
    }
    d
}
#[no_mangle]
pub unsafe extern "C" fn memcmp(d: *const u8, s: *const u8, n: usize) -> i32 {
    for i in 0..n {
        let k = d.add(i).read_volatile() as i32 - s.add(i).read_volatile() as i32;
        if k != 0 {
            return k;
        }
    }
    0
}
#[no_mangle]
pub unsafe extern "C" fn bcmp(d: *const u8, s: *const u8, n: usize) -> i32 {
    memcmp(d, s, n)
}
