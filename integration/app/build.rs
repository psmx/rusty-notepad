//! Pure-Rust build script generating a crisp multi-resolution Windows 11 Fluent Notepad `.ico`
//! and compiling a Win32 resource object (icon + DPI-aware manifest) into `RustyNotepad.exe`.
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// Signed distance to a rounded rectangle centered at `(cx, cy)` with half-extents `(hx, hy)` and corner radius `r`.
fn sd_rounded_rect(x: f32, y: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (x - cx).abs() - (hx - r);
    let qy = (y - cy).abs() - (hy - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

fn alpha_over(dst: [f32; 4], src: [f32; 4]) -> [f32; 4] {
    let a = src[3] + dst[3] * (1.0 - src[3]);
    if a <= 1e-6 {
        return [0.0; 4];
    }
    let mix = |i: usize| (src[i] * src[3] + dst[i] * dst[3] * (1.0 - src[3])) / a;
    [mix(0), mix(1), mix(2), a]
}

fn coverage(sd: f32, aa: f32) -> f32 {
    (0.5 - sd / aa).clamp(0.0, 1.0)
}

/// Rasterize one crisp Windows 11 Notepad icon frame at `size x size` into 32-bit BGRA bottom-up DIB.
fn render_icon_dib(size: u32) -> Vec<u8> {
    let n = size as usize;
    let aa = 1.4 / size as f32;
    let mut pixels = vec![[0.0f32; 4]; n * n];

    for py in 0..n {
        for px in 0..n {
            // 2x2 supersampling for razor-sharp edges at 16px, 24px, 32px, 48px, 64px
            let mut acc = [0.0f32; 4];
            for sy in 0..2 {
                for sx in 0..2 {
                    let u = (px as f32 + (sx as f32 + 0.5) * 0.5) / size as f32;
                    let v = (py as f32 + (sy as f32 + 0.5) * 0.5) / size as f32;
                    let mut col = [0.0f32; 4];

                    // Soft drop shadow
                    let sd_sh = sd_rounded_rect(u, v, 0.50, 0.555, 0.34, 0.37, 0.08);
                    let sh_a = coverage(sd_sh, aa * 2.5) * 0.22;
                    col = alpha_over(col, [0.0, 0.0, 0.0, sh_a]);

                    // Bottom navy cover layer (Win11 Notepad layered notebook cover)
                    let sd_back = sd_rounded_rect(u, v, 0.50, 0.54, 0.34, 0.37, 0.075);
                    let back_a = coverage(sd_back, aa);
                    if back_a > 0.0 {
                        col = alpha_over(col, [0.02, 0.38, 0.68, back_a]);
                    }

                    // Mid cyan sheet
                    let sd_mid = sd_rounded_rect(u, v, 0.50, 0.515, 0.34, 0.355, 0.075);
                    let mid_a = coverage(sd_mid, aa);
                    if mid_a > 0.0 {
                        let t = ((v - 0.16) / 0.72).clamp(0.0, 1.0);
                        let r = 0.20 * (1.0 - t) + 0.08 * t;
                        let g = 0.76 * (1.0 - t) + 0.54 * t;
                        let b = 0.96 * (1.0 - t) + 0.85 * t;
                        col = alpha_over(col, [r, g, b, mid_a]);
                    }

                    // Top subtle header strip on page
                    let sd_hdr = sd_rounded_rect(u, v, 0.50, 0.23, 0.34, 0.075, 0.04);
                    let hdr_a = coverage(sd_hdr, aa) * mid_a;
                    if hdr_a > 0.0 {
                        col = alpha_over(col, [0.00, 0.44, 0.78, hdr_a * 0.55]);
                    }

                    // 4 crisp top spiral binding clips (Win11 Notepad signature detail)
                    for cx in [0.29, 0.43, 0.57, 0.71] {
                        let sd_clip = sd_rounded_rect(u, v, cx, 0.16, 0.032, 0.085, 0.028);
                        let ca = coverage(sd_clip, aa);
                        if ca > 0.0 {
                            col = alpha_over(col, [0.02, 0.27, 0.52, ca]);
                        }
                    }

                    // 3 clean white note lines
                    for (ly, lx, hw) in [(0.42, 0.50, 0.21), (0.55, 0.50, 0.21), (0.68, 0.43, 0.14)]
                    {
                        let sd_ln = sd_rounded_rect(u, v, lx, ly, hw, 0.028, 0.024);
                        let la = coverage(sd_ln, aa);
                        if la > 0.0 {
                            col = alpha_over(col, [0.97, 0.99, 1.0, la * 0.95]);
                        }
                    }

                    for i in 0..4 {
                        acc[i] += col[i] * 0.25;
                    }
                }
            }
            pixels[py * n + px] = acc;
        }
    }

    // Build BITMAPINFOHEADER (40 bytes) + bottom-up BGRA pixels + 1-bpp AND mask
    let mask_row_bytes = (size.div_ceil(32) * 4) as usize;
    let mut dib = Vec::with_capacity(40 + n * n * 4 + mask_row_bytes * n);
    dib.extend_from_slice(&40u32.to_le_bytes()); // biSize
    dib.extend_from_slice(&(size as i32).to_le_bytes()); // biWidth
    dib.extend_from_slice(&((size * 2) as i32).to_le_bytes()); // biHeight (XOR + AND)
    dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    dib.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    dib.extend_from_slice(&0u32.to_le_bytes()); // biCompression = BI_RGB
    dib.extend_from_slice(&((n * n * 4) as u32).to_le_bytes()); // biSizeImage
    dib.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    dib.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    for py in (0..n).rev() {
        for px in 0..n {
            let [r, g, b, a] = pixels[py * n + px];
            dib.push((b.clamp(0.0, 1.0) * 255.0).round() as u8);
            dib.push((g.clamp(0.0, 1.0) * 255.0).round() as u8);
            dib.push((r.clamp(0.0, 1.0) * 255.0).round() as u8);
            dib.push((a.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    // AND mask (all 0s; 32-bit alpha channel controls transparency)
    dib.resize(dib.len() + mask_row_bytes * n, 0);
    dib
}

fn build_ico(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<(u32, Vec<u8>)> = sizes.iter().map(|&s| (s, render_icon_dib(s))).collect();
    let mut ico = Vec::new();
    // ICONDIR
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&(images.len() as u16).to_le_bytes());

    let mut offset = 6 + images.len() * 16;
    for (s, data) in &images {
        ico.push(if *s >= 256 { 0 } else { *s as u8 });
        ico.push(if *s >= 256 { 0 } else { *s as u8 });
        ico.push(0); // color count
        ico.push(0); // reserved
        ico.extend_from_slice(&1u16.to_le_bytes()); // planes
        ico.extend_from_slice(&32u16.to_le_bytes()); // bit count
        ico.extend_from_slice(&(data.len() as u32).to_le_bytes());
        ico.extend_from_slice(&(offset as u32).to_le_bytes());
        offset += data.len();
    }
    for (_, data) in images {
        ico.extend_from_slice(&data);
    }
    ico
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let ico_path = out_dir.join("notepad.ico");
    let rc_path = out_dir.join("app.rc");
    let res_obj = out_dir.join("app_res.o");

    let ico_bytes = build_ico(&[16, 24, 32, 48, 64, 128]);
    fs::write(&ico_path, ico_bytes).expect("write notepad.ico");

    let version = env!("CARGO_PKG_VERSION");
    let numbers = version.replace('.', ",");
    let rc = format!(
        r#"1 ICON "{}"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILEOS 0x40004
FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
   BLOCK "040904B0"
   BEGIN
     VALUE "FileDescription", "Rusty Notepad\0"
     VALUE "FileVersion", "{version}\0"
     VALUE "ProductName", "Rusty Notepad\0"
     VALUE "ProductVersion", "{version}\0"
   END
 END
 BLOCK "VarFileInfo"
 BEGIN
   VALUE "Translation", 0x409, 1200
 END
END
"#,
        ico_path.display().to_string().replace('\\', "\\\\")
    );
    fs::write(&rc_path, rc).expect("write app.rc");

    // Use the Windows SDK resource format for MSVC, including native ARM64 builds.
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let res = out_dir.join("app.res");
        if let Ok(st) = Command::new("rc.exe")
            .arg("/nologo")
            .arg("/fo")
            .arg(&res)
            .arg(&rc_path)
            .status()
            && st.success()
        {
            println!("cargo:rustc-link-arg-bin=RustyNotepad={}", res.display());
        } else {
            println!(
                "cargo:warning=Windows SDK rc.exe unavailable, skipping icon and version resources"
            );
        }
        return;
    }
    let status = Command::new("windres")
        .arg(&rc_path)
        .arg("-O")
        .arg("coff")
        .arg("-o")
        .arg(&res_obj)
        .status();

    if let Ok(st) = status
        && st.success()
    {
        println!(
            "cargo:rustc-link-arg-bin=RustyNotepad={}",
            res_obj.display()
        );
    }
}
