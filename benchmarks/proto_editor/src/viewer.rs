//! Offscreen Win32 viewport and DirectWrite hit-test probe. Synthetic inputs only.
use proto_editor::{DocumentSnapshot, LineIndex, MAX_LAYOUT_SLICE_BYTES};
use std::{fs, mem::size_of, path::PathBuf, sync::mpsc, time::Instant};
use windows::{
    Win32::{
        Foundation::{HWND, RECT},
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::*,
        },
        System::{ProcessStatus::*, Threading::GetCurrentProcess},
        UI::WindowsAndMessaging::*,
    },
    core::{BOOL, w},
};
use windows_numerics::Vector2;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const W: i32 = 960;
const H: i32 = 600;
const AR: &str = "«عَمّان 2026 — note.txt 👩🏽‍💻»";
struct Surface {
    window: HWND,
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    pixels: *mut u8,
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if !self.old.is_invalid() {
                SelectObject(self.dc, self.old);
            }
            if !self.bitmap.is_invalid() {
                let _ = DeleteObject(self.bitmap.into());
            }
            if !self.dc.is_invalid() {
                let _ = DeleteDC(self.dc);
            }
            if !self.window.is_invalid() {
                let _ = DestroyWindow(self.window);
            }
        }
    }
}
impl Surface {
    fn new() -> Result<Self> {
        unsafe {
            let mut s = Self {
                window: CreateWindowExW(
                    Default::default(),
                    w!("STATIC"),
                    w!("A2 viewer"),
                    WS_POPUP,
                    0,
                    0,
                    W,
                    H,
                    None,
                    None,
                    None,
                    None,
                )?,
                dc: CreateCompatibleDC(None),
                bitmap: Default::default(),
                old: Default::default(),
                pixels: std::ptr::null_mut(),
            };
            if s.dc.is_invalid() {
                return Err("CreateCompatibleDC failed".into());
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as _,
                    biWidth: W,
                    biHeight: -H,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            s.bitmap = CreateDIBSection(Some(s.dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            s.old = SelectObject(s.dc, s.bitmap.into());
            if bits.is_null() || s.old.is_invalid() {
                return Err("No bitmap".into());
            }
            s.pixels = bits.cast();
            Ok(s)
        }
    }
    fn save(&self, path: PathBuf) -> Result<()> {
        // Top-down 32bpp DIB is selected for the entire surface lifetime.
        let data = unsafe { std::slice::from_raw_parts(self.pixels, (W * H * 4) as usize) };
        if !data.as_chunks::<4>().0.iter().any(|p| p[0] < 100) {
            return Err("Blank frame".into());
        }
        let mut bmp = Vec::from(*b"BM");
        for n in [
            54 + W * H * 4,
            0,
            54,
            40,
            W,
            -H,
            32 << 16 | 1,
            0,
            W * H * 4,
            3780,
            3780,
            0,
            0,
        ] {
            bmp.extend(n.to_le_bytes());
        }
        bmp.extend(data);
        fs::write(path, bmp)?;
        Ok(())
    }
}
fn private_bytes() -> Result<usize> {
    unsafe {
        let n = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let mut c = PROCESS_MEMORY_COUNTERS_EX {
            cb: n,
            ..Default::default()
        };
        K32GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut c).cast(), n).ok()?;
        Ok(c.PrivateUsage)
    }
}
fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--profile-dir")) {
        return Err("Expected --profile-dir PATH".into());
    }
    let dir = PathBuf::from(args.next().ok_or("Missing profile")?).join("viewer");
    fs::create_dir_all(&dir)?;
    let limit = match args.next().as_deref().and_then(|s| s.to_str()) {
        None => 1024,
        Some("--baseline") => MAX_LAYOUT_SLICE_BYTES,
        _ => return Err("Unexpected argument".into()),
    };
    let surface = Surface::new()?;
    // The DC outlives the bound render target. All COM drawing stays on this thread.
    unsafe {
        let d2: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let rt = d2.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            dpiX: 96.,
            dpiY: 96.,
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            ..Default::default()
        })?;
        rt.BindDC(
            surface.dc,
            &RECT {
                left: 0,
                top: 0,
                right: W,
                bottom: H,
            },
        )?;
        let white = D2D1_COLOR_F {
            r: 1.,
            g: 1.,
            b: 1.,
            a: 1.,
        };
        let ink = rt.CreateSolidColorBrush(
            &D2D1_COLOR_F {
                r: 0.06,
                g: 0.12,
                b: 0.18,
                a: 1.,
            },
            None,
        )?;
        let font = dw.CreateTextFormat(
            w!("Consolas"),
            None,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            16.,
            w!("ar-JO"),
        )?;
        font.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        println!(
            "case,bytes,frame,first_line,start16,lines,units,clusters,points,load_us,frame_us,clusters_ns,position_ns,point_ns,private_bytes"
        );
        for (name, seed, repeats, rtl) in [
            ("arabic", AR, 1, true),
            ("mixed", include_str!("../../fixtures/mixed.txt"), 1, false),
            (
                "single",
                include_str!("../../fixtures/single.txt"),
                1,
                false,
            ),
            (
                "single10",
                include_str!("../../fixtures/single.txt"),
                1024,
                false,
            ),
            (
                "mixed100",
                include_str!("../../fixtures/mixed.txt"),
                10240,
                false,
            ),
        ] {
            let t = Instant::now();
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(DocumentSnapshot::new(seed.repeat(repeats)));
            });
            let doc = loop {
                match rx.recv_timeout(std::time::Duration::from_millis(4)) {
                    Ok(doc) => break doc,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return Err("Load failed".into()),
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        let mut m = MSG::default();
                        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                            DispatchMessageW(&m);
                        }
                    }
                }
            };
            let load = t.elapsed().as_micros();
            font.SetReadingDirection(if rtl {
                DWRITE_READING_DIRECTION_RIGHT_TO_LEFT
            } else {
                DWRITE_READING_DIRECTION_LEFT_TO_RIGHT
            })?;
            for frame in 0..if repeats > 1 { 11 } else { 1 } {
                let start = Instant::now();
                let first = if doc.line_count() > 1 {
                    frame * (doc.line_count().saturating_sub(24) / 10)
                } else {
                    0
                };
                let col = if doc.line_count() == 1 {
                    frame * (seed.encode_utf16().count() as u32 * repeats as u32 / 11)
                } else {
                    0
                };
                let mut layouts = vec![];
                let mut points = 0;
                let (mut units, mut clusters, mut cn, mut pn, mut hn) = (0, 0, 0, 0, 0);
                for line in first..doc.line_count().min(first + 24) {
                    let s = doc
                        .line_viewport_slice(LineIndex(line), col, limit)
                        .ok_or("missing slice")?;
                    assert!(s.slice_byte_end.0 - s.slice_byte_start.0 <= limit as u64);
                    let text = &s.utf16_text;
                    if text.is_empty() {
                        continue;
                    }
                    let l = dw.CreateTextLayout(text, &font, 928., 24.)?;
                    let mut cm = vec![DWRITE_CLUSTER_METRICS::default(); text.len()];
                    let mut n = 0;
                    let tick = Instant::now();
                    l.GetClusterMetrics(Some(&mut cm), &mut n)?;
                    cn += tick.elapsed().as_nanos();
                    assert_eq!(
                        cm[..n as usize]
                            .iter()
                            .map(|c| c.length as usize)
                            .sum::<usize>(),
                        text.len()
                    );
                    units += text.len();
                    clusters += n;
                    let (mut x, mut y, mut hit) = (0., 0., DWRITE_HIT_TEST_METRICS::default());
                    let mut pos = 0;
                    for c in &cm[..n as usize] {
                        let tick = Instant::now();
                        l.HitTestTextPosition(pos, false, &mut x, &mut y, &mut hit)?;
                        pn += tick.elapsed().as_nanos();
                        if hit.width > 0. && hit.left >= 0. && hit.left + hit.width <= 928. {
                            let (mut trailing, mut inside, mut back) = (
                                BOOL::default(),
                                BOOL::default(),
                                DWRITE_HIT_TEST_METRICS::default(),
                            );
                            let tick = Instant::now();
                            l.HitTestPoint(
                                hit.left + hit.width * 0.25,
                                hit.top + hit.height * 0.5,
                                &mut trailing,
                                &mut inside,
                                &mut back,
                            )?;
                            points += 1;
                            hn += tick.elapsed().as_nanos();
                            assert!(
                                inside.as_bool() && back.textPosition == hit.textPosition,
                                "{name}: hit {pos} -> {}",
                                back.textPosition
                            );
                        }
                        pos += c.length as u32;
                        if !rtl && x > 928. {
                            break;
                        }
                    }
                    layouts.push((line - first, l));
                }
                assert!(points > 0, "No visible hit tests");
                rt.BeginDraw();
                rt.Clear(Some(&white));
                for (i, l) in &layouts {
                    rt.DrawTextLayout(
                        Vector2 {
                            X: 16.,
                            Y: 10. + *i as f32 * 24.,
                        },
                        l,
                        &ink,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                }
                rt.EndDraw(None, None)?;
                let elapsed = start.elapsed().as_micros();
                println!(
                    "{name},{},{frame},{first},{col},{},{units},{clusters},{points},{load},{elapsed},{cn},{pn},{hn},{}",
                    doc.byte_len(),
                    layouts.len(),
                    private_bytes()?
                );
                surface.save(dir.join(format!("{name}-{frame}-{limit}.bmp")))?;
            }
        }
    }
    Ok(())
}
