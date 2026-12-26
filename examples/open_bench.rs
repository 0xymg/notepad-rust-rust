//! Measure one core open per process so peak RSS belongs to that operation alone.
//! Usage: open_bench <auto|promote> <file>. Editor construction and rendering are excluded.
use rspad::document::Source;
use std::{hint::black_box, path::PathBuf, time::Instant};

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
    let mut args = std::env::args_os().skip(1);
    let mode = args.next().expect("Pass auto or promote");
    let path = PathBuf::from(args.next().expect("Pass a fixture path"));
    let promote = match mode.to_str() {
        Some("auto") => false,
        Some("promote") => true,
        _ => panic!("Pass auto or promote"),
    };
    // Promotion starts from the paged view, as it does in the editor.
    let paged = promote.then(|| Source::open_editor(&path).unwrap().0);
    let (cpu, base) = usage();
    let start = Instant::now();
    let (source, text) = match &paged {
        Some(source) => {
            let (source, text, _) = source.edit_large_file().unwrap();
            (source, text)
        }
        None => Source::open_editor(&path).unwrap(),
    };
    let wall = start.elapsed().as_secs_f64() * 1000.0;
    let (end, peak) = usage();
    println!(
        "{{\"bytes\":{},\"text_bytes\":{},\"paged\":{},\"wall_ms\":{wall:.3},\"cpu_ms\":{:.3},\"base_rss\":{base},\"peak_rss\":{peak}}}",
        path.metadata().unwrap().len(),
        text.len(),
        source.page().is_some(),
        end - cpu,
    );
    black_box(text);
}
