//! Generates an embedded payload table AND embeds the crisp pure-Rust Windows 11 Notepad icon
//! into `RustyNotepadSetup.exe` and `uninstall.exe`.
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut items: Vec<_> = entries.filter_map(Result::ok).collect();
    items.sort_by_key(|e| e.file_name());
    for entry in items {
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, out);
        } else if path.is_file()
            && let Ok(rel) = path.strip_prefix(root)
        {
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            out.push((rel_str, path));
        }
    }
}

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

fn render_icon_dib(size: u32) -> Vec<u8> {
    let n = size as usize;
    let aa = 1.4 / size as f32;
    let mut pixels = vec![[0.0f32; 4]; n * n];
    for py in 0..n {
        for px in 0..n {
            let mut acc = [0.0f32; 4];
            for sy in 0..2 {
                for sx in 0..2 {
                    let u = (px as f32 + (sx as f32 + 0.5) * 0.5) / size as f32;
                    let v = (py as f32 + (sy as f32 + 0.5) * 0.5) / size as f32;
                    let mut col = [0.0f32; 4];
                    let sd_sh = sd_rounded_rect(u, v, 0.50, 0.555, 0.34, 0.37, 0.08);
                    col = alpha_over(col, [0.0, 0.0, 0.0, coverage(sd_sh, aa * 2.5) * 0.22]);
                    let sd_back = sd_rounded_rect(u, v, 0.50, 0.54, 0.34, 0.37, 0.075);
                    let back_a = coverage(sd_back, aa);
                    if back_a > 0.0 {
                        col = alpha_over(col, [0.02, 0.38, 0.68, back_a]);
                    }
                    let sd_mid = sd_rounded_rect(u, v, 0.50, 0.515, 0.34, 0.355, 0.075);
                    let mid_a = coverage(sd_mid, aa);
                    if mid_a > 0.0 {
                        let t = ((v - 0.16) / 0.72).clamp(0.0, 1.0);
                        col = alpha_over(
                            col,
                            [
                                0.20 * (1.0 - t) + 0.08 * t,
                                0.76 * (1.0 - t) + 0.54 * t,
                                0.96 * (1.0 - t) + 0.85 * t,
                                mid_a,
                            ],
                        );
                    }
                    for cx in [0.29, 0.43, 0.57, 0.71] {
                        let ca = coverage(sd_rounded_rect(u, v, cx, 0.16, 0.032, 0.085, 0.028), aa);
                        if ca > 0.0 {
                            col = alpha_over(col, [0.02, 0.27, 0.52, ca]);
                        }
                    }
                    for (ly, lx, hw) in [(0.42, 0.50, 0.21), (0.55, 0.50, 0.21), (0.68, 0.43, 0.14)]
                    {
                        let la = coverage(sd_rounded_rect(u, v, lx, ly, hw, 0.028, 0.024), aa);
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
    let mask_row_bytes = (size.div_ceil(32) * 4) as usize;
    let mut dib = Vec::with_capacity(40 + n * n * 4 + mask_row_bytes * n);
    dib.extend_from_slice(&40u32.to_le_bytes());
    dib.extend_from_slice(&(size as i32).to_le_bytes());
    dib.extend_from_slice(&((size * 2) as i32).to_le_bytes());
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&32u16.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&((n * n * 4) as u32).to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    for py in (0..n).rev() {
        for px in 0..n {
            let [r, g, b, a] = pixels[py * n + px];
            dib.push((b.clamp(0.0, 1.0) * 255.0).round() as u8);
            dib.push((g.clamp(0.0, 1.0) * 255.0).round() as u8);
            dib.push((r.clamp(0.0, 1.0) * 255.0).round() as u8);
            dib.push((a.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    dib.resize(dib.len() + mask_row_bytes * n, 0);
    dib
}

fn build_ico(sizes: &[u32]) -> Vec<u8> {
    let images: Vec<(u32, Vec<u8>)> = sizes.iter().map(|&s| (s, render_icon_dib(s))).collect();
    let mut ico = Vec::new();
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + images.len() * 16;
    for (s, data) in &images {
        ico.push(if *s >= 256 { 0 } else { *s as u8 });
        ico.push(if *s >= 256 { 0 } else { *s as u8 });
        ico.push(0);
        ico.push(0);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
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
    println!("cargo:rerun-if-env-changed=RUSTY_SETUP_PAYLOAD_DIR");
    println!("cargo:rerun-if-env-changed=RUSTY_APP_VERSION");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let version =
        env::var("RUSTY_APP_VERSION").unwrap_or_else(|_| env!("CARGO_PKG_VERSION").to_owned());

    let mut code = String::new();
    code.push_str(&format!("pub const APP_VERSION: &str = {version:?};\n"));
    code.push_str("pub const PAYLOAD_FILES: &[(&str, &[u8])] = &[\n");

    if let Ok(payload_dir) = env::var("RUSTY_SETUP_PAYLOAD_DIR") {
        let root = PathBuf::from(&payload_dir);
        println!("cargo:rerun-if-changed={}", root.display());
        let mut files = Vec::new();
        collect_files(&root, &root, &mut files);
        for (rel, full) in files {
            println!("cargo:rerun-if-changed={}", full.display());
            let abs = full.to_string_lossy().replace('\\', "\\\\");
            code.push_str(&format!("    ({rel:?}, include_bytes!(\"{abs}\")),\n"));
        }
    } else {
        code.push_str("    (\"README.txt\", b\"Rusty Notepad installer test payload\\r\\n\"),\n");
    }

    code.push_str("];\n");
    fs::write(out_dir.join("payload_gen.rs"), code).expect("write payload_gen.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let ico_path = out_dir.join("setup.ico");
        let rc_path = out_dir.join("setup.rc");
        let res_obj = out_dir.join("setup_res.o");
        fs::write(&ico_path, build_ico(&[16, 24, 32, 48, 64])).expect("write setup.ico");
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
     VALUE "FileDescription", "Rusty Notepad Setup\0"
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
        fs::write(&rc_path, rc).expect("write setup.rc");
        if let Ok(st) = Command::new("windres")
            .arg(&rc_path)
            .arg("-O")
            .arg("coff")
            .arg("-o")
            .arg(&res_obj)
            .status()
            && st.success()
        {
            println!(
                "cargo:rustc-link-arg-bin=RustyNotepadSetup={}",
                res_obj.display()
            );
            println!("cargo:rustc-link-arg-bin=uninstall={}", res_obj.display());
        }
    }
}
