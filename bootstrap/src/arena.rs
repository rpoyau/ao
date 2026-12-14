//! One thread owns the compiler. Each phase obtains its temporary Rust
//! allocations from a fresh anonymous slab. Only the serialized/deep-copied
//! handoff survives. The receipt records charged bytes including alignment.
use crate::Error;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

unsafe extern "C" {
    fn mmap(p: *mut u8, n: usize, prot: i32, flags: i32, fd: i32, off: isize) -> *mut u8;
    fn munmap(p: *mut u8, n: usize) -> i32;
}
const CAP: usize = 96 * 1024 * 1024;
static BASE: AtomicUsize = AtomicUsize::new(0);
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Slab;
#[global_allocator]
static HEAP: Slab = Slab;
unsafe impl GlobalAlloc for Slab {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let mut cursor = NEXT.load(Relaxed);
        if cursor == 0 {
            return System.alloc(l);
        }
        loop {
            let at = (cursor + l.align() - 1) & !(l.align() - 1);
            let end = at.saturating_add(l.size());
            if end > BASE.load(Relaxed) + CAP {
                return std::ptr::null_mut();
            }
            match NEXT.compare_exchange_weak(cursor, end, Relaxed, Relaxed) {
                Ok(_) => return at as *mut u8,
                Err(p) => cursor = p,
            }
        }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let base = BASE.load(Relaxed);
        if base == 0 || (p as usize).wrapping_sub(base) >= CAP {
            System.dealloc(p, l)
        }
    }
}
#[derive(Default)]
pub struct Ledger(Vec<(usize, usize)>);
impl Ledger {
    pub fn phase<T: Clone>(&mut self, f: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
        let raw = unsafe { mmap(std::ptr::null_mut(), CAP, 3, 0x22, -1, 0) };
        if raw as isize == -1 {
            return Err(Error::new("arena", 305, 1, 1));
        }
        let base = raw as usize;
        assert_eq!(BASE.swap(base, Relaxed), 0);
        NEXT.store(base, Relaxed);
        let result = f();
        let high = NEXT.swap(0, Relaxed) - base;
        let copy = result.clone();
        drop(result);
        BASE.store(0, Relaxed);
        if unsafe { munmap(raw, CAP) } != 0 || high == 0 && copy.is_ok() {
            return Err(Error::new("arena", 305, 1, 1));
        }
        self.0.push((base, high));
        copy
    }
    pub fn serialize(&self) -> String {
        let mut text = String::from("AO1ARENA 1\npass seq cap high freed addr\n");
        for (i, (addr, high)) in self.0.iter().enumerate() {
            let name = ["ingress", "lexer", "parser", "check", "lower", "elf"][i];
            text.push_str(&format!("{name} {} {CAP} {high} {high} {addr}\n", i + 1));
        }
        text
    }
}
