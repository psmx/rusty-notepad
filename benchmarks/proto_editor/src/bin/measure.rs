use proto_editor::*;
use std::{
    fs,
    io::{self, Read, Write},
    time::Instant,
};
#[repr(C)]
#[derive(Default)]
struct Counters {
    cb: u32,
    faults: u32,
    peak_ws: usize,
    ws: usize,
    quota: [usize; 4],
    page: usize,
    peak_page: usize,
    private: usize,
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn K32GetProcessMemoryInfo(handle: isize, data: *mut Counters, size: u32) -> i32;
}
fn private() -> io::Result<usize> {
    let mut m = Counters {
        cb: size_of::<Counters>() as u32,
        ..Default::default()
    };
    // SAFETY: current process pseudo-handle, writable PROCESS_MEMORY_COUNTERS_EX of cb bytes.
    if unsafe { K32GetProcessMemoryInfo(-1, &mut m, m.cb) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(m.private)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().ok_or("input")?;
    let out = args.next().ok_or("output")?;
    let needle = args
        .next()
        .ok_or("needle")?
        .into_string()
        .map_err(|_| "needle")?;
    let before = private()?;
    let start = Instant::now();
    let mut buf = [0; 16384];
    let used = fs::File::open(&path)?.read(&mut buf)?;
    let prefix = std::str::from_utf8(&buf[..used])?;
    let first = DocumentSnapshot::new(prefix.to_owned())
        .line_viewport_slice(LineIndex(0), 0, 16384)
        .ok_or("viewport")?;
    let preview = start.elapsed().as_nanos();
    let start = Instant::now();
    let text = fs::read_to_string(&path)?;
    let read = start.elapsed().as_nanos();
    let start = Instant::now();
    let hits = text.matches(&needle).count();
    let search = start.elapsed().as_nanos();
    let start = Instant::now();
    let mut f = fs::File::create_new(out)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    drop(f);
    let save = start.elapsed().as_nanos();
    let start = Instant::now();
    let d = DocumentSnapshot::new(text);
    let index = start.elapsed().as_nanos();
    let after = private()?;
    let units = d
        .byte_to_utf16_doc_offset(ByteOffset(d.byte_len()))
        .ok_or("end")?
        .0;
    assert_eq!(
        first.utf16_text,
        d.line_viewport_slice(LineIndex(0), 0, 16384)
            .ok_or("first")?
            .utf16_text
    );
    let mut timings = Vec::new();
    for i in 0..200 {
        let line = LineIndex(((d.line_count() - 1) as u64 * i / 200) as u32);
        let col = if d.line_count() == 1 {
            (units * i / 200) as u32
        } else {
            0
        };
        let start = Instant::now();
        let v = d.line_viewport_slice(line, col, 16384).ok_or("slice")?;
        timings.push(start.elapsed().as_nanos());
        let p = LineUtf16Pos {
            line,
            col: LineUtf16Col(v.slice_utf16_start),
        };
        assert_eq!(d.byte_to_line_utf16(v.slice_byte_start), Some(p));
        assert_eq!(d.line_utf16_to_byte(p), Some(v.slice_byte_start));
        let a = v.slice_byte_start.0 as usize;
        let b = v.slice_byte_end.0 as usize;
        assert!(b - a <= 16384);
        assert!(
            String::from_utf16(&v.utf16_text)?
                .bytes()
                .eq((a..b).map(|j| buf[j % 256]))
        );
    }
    println!(
        "{preview},{read},{search},{save},{index},{before},{after},{units},{hits},{}",
        d.line_count()
    );
    for t in timings {
        println!("{t}")
    }
    Ok(())
}
