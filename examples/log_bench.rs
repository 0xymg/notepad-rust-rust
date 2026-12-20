//! Build this example in each revision and run both against the same disposable fixture.
use rspad::{
    document::monitor::Tail,
    search::{Mode, Query},
};
use std::{cell::Cell, fs::File, hint::black_box, io::Write, path::PathBuf, time::Instant};

fn usage() -> (f64, i64) {
    // SAFETY: getrusage initializes the struct on success.
    let mut r = std::mem::MaybeUninit::uninit();
    let status = unsafe { libc::getrusage(libc::RUSAGE_SELF, r.as_mut_ptr()) };
    assert_eq!(status, 0);
    let r = unsafe { r.assume_init() };
    let ms = |t: libc::timeval| t.tv_sec as f64 * 1000.0 + t.tv_usec as f64 / 1000.0;
    (ms(r.ru_utime) + ms(r.ru_stime), r.ru_maxrss)
}
fn main() {
    let path = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .expect("Pass an unused fixture path"),
    );
    if !path.exists() {
        let mut f = File::create_new(&path).unwrap();
        let data = "0123456789abcde\n".repeat(65536);
        for _ in 0..1024 {
            f.write_all(data.as_bytes()).unwrap();
        }
        f.sync_all().unwrap();
    }
    assert_eq!(path.metadata().unwrap().len(), 1 << 30);
    let source = Tail::open(&path).unwrap().source;
    let q = Query::new("not-in-this-log", Mode::Literal, true, false).unwrap();
    let start = usage().0;
    for _ in 0..1000 {
        black_box(Tail::open(&path).unwrap());
    }
    let snapshot = usage().0;
    for _ in 0..10000 {
        assert!(Tail::poll(&source).unwrap().is_none());
    }
    let idle = usage().0;
    let mut times = vec![];
    for _ in 0..21 {
        let checks = Cell::new(0);
        let start = Instant::now();
        let result = q.paged(&source, 10, || {
            checks.set(checks.get() + 1);
            checks.get() > 128
        });
        assert!(result.unwrap_err().contains("cancel"));
        times.push(start.elapsed().as_micros());
    }
    times.sort_unstable();
    println!(
        "snapshot_ms={:.2} idle_ms={:.2} cancel_median_us={} maxrss={} (bytes on macOS)",
        snapshot - start,
        idle - snapshot,
        times[10],
        usage().1
    );
}
