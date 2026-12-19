#![allow(dead_code)]
#[path = "../runtime.rs"]
mod runtime;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

struct Counter;
static CALLS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

// Standalone single-thread probe only. Forward every layout and pointer
// unchanged to System. No allocation or logging in the hooks.
#[global_allocator]
static ALLOC: Counter = Counter;
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        CALLS.fetch_add(1, Relaxed);
        BYTES.fetch_add(layout.size(), Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        CALLS.fetch_add(1, Relaxed);
        BYTES.fetch_add(size, Relaxed);
        unsafe { System.realloc(ptr, layout, size) }
    }
}

fn main() {
    let input = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let load = || {
        drop(std::hint::black_box(
            runtime::Runtime::read(&input[..]).unwrap(),
        ))
    };
    for _ in 0..100 {
        load();
    }
    let start = Instant::now();
    CALLS.store(0, Relaxed);
    BYTES.store(0, Relaxed);
    for _ in 0..1000 {
        load();
    }
    let calls = CALLS.load(Relaxed);
    let bytes = BYTES.load(Relaxed);
    println!(
        "{} {} {}",
        start.elapsed().as_nanos() / 1000,
        calls / 1000,
        bytes / 1000
    );
}
