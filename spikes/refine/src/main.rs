//! The spike's modes: `faces`, `sums`, `errors`, `region` and `file` (what gates A and B
//! and question 2 give), `shape` (question 2), `surface`
//! (question 1), `worth`, `worthshape` and `worthtime` with `worthjudge` (question 4), `sound`,
//! `broken`, `combined` and `moved` (question 3), `count` (way
//! D's leaves and bytes) and `time` (their times), which
//! `judge` compares over two processes; `part` with `parttime` and `partjudge` (question 6),
//! and `read` with `readtime` and `readjudge` (question 5). See REPORT.md.
mod count;
mod exact;
mod flow;
mod levels;
mod meshes;
mod part;
mod read;
mod repair;
mod shape;
mod signs;
mod solve;
mod surface;
mod time;
mod verify;
mod worth;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Counts the bytes held, when asked to by `count`.
struct Counting;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { if ON.load(Relaxed) { LIVE.fetch_add(l.size(), Relaxed); } unsafe { System.alloc(l) } }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { if ON.load(Relaxed) { LIVE.fetch_sub(l.size(), Relaxed); } unsafe { System.dealloc(p, l) } }
}
#[global_allocator]
static A: Counting = Counting;
pub fn live() -> usize { LIVE.load(Relaxed) }

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some(p @ ("faces" | "sums" | "errors" | "region" | "file")) => exact::run(p),
        Some("shape") => shape::run(),
        Some("count") => { ON.store(true, Relaxed); count::run() }
        Some("surface") => surface::run(),
        Some("worth") => { ON.store(true, Relaxed); worth::flow() }
        Some("worthshape") => { ON.store(true, Relaxed); worth::shape() }
        Some("worthtime") => { worth::flow_time(); worth::shape_time() }
        Some("worthjudge") => worth::judge(&std::env::args().nth(2).unwrap(), &std::env::args().nth(3).unwrap()),
        Some("sound") => signs::sound(),
        Some("broken") => signs::broken(),
        Some("combined") => signs::combined(),
        Some("moved") => signs::moved(),
        Some("part") => part::same(),
        Some("parttime") => part::time(&std::env::args().nth(2).unwrap()),
        Some("partjudge") => part::judge(&std::env::args().nth(2).unwrap(), &std::env::args().nth(3).unwrap()),
        Some("read") => read::correct(),
        Some("readtime") => read::time(&std::env::args().nth(2).unwrap()),
        Some("readjudge") => read::judge(&std::env::args().nth(2).unwrap(), &std::env::args().nth(3).unwrap()),
        Some("time") => time::run(),
        Some("judge") => time::judge(&std::env::args().nth(2).unwrap(), &std::env::args().nth(3).unwrap()),
        _ => panic!("a mode"),
    }
}
