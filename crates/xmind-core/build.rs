//! 由 `assets/markers/{16,24,32}/*.png` 生成三档内嵌图标表，文件名即 XMind marker id。
//!
//! 三档对应 XMind 8 官方的 1x / 1.5x / 2x 资源：按屏幕 DPI 选最接近的档位，
//! 让图标在小尺寸下保持 1:1 像素映射，避免 32px 缩到 16px 时的模糊。

use std::{env, fs, path::PathBuf};

fn scan(dir: &PathBuf) -> Vec<(String, String)> {
    let mut entries: Vec<(String, String)> = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            let is_png = p
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("png"))
                .unwrap_or(false);
            if !is_png {
                continue;
            }
            let id = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            if id.is_empty() {
                continue;
            }
            entries.push((id, p.to_string_lossy().to_string()));
        }
    }
    entries.sort();
    entries
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let root = manifest.join("assets").join("markers");
    println!("cargo:rerun-if-changed=assets/markers");

    let t16 = scan(&root.join("16"));
    let t24 = scan(&root.join("24"));
    let t32 = scan(&root.join("32"));

    let mut out = String::from("// 由 build.rs 生成，勿手改\n");
    for (name, entries) in [
        ("ICONS_16", &t16),
        ("ICONS_24", &t24),
        ("ICONS_32", &t32),
    ] {
        out.push_str(&format!("pub static {name}: &[(&str, &[u8])] = &[\n"));
        for (id, path) in entries.iter() {
            out.push_str(&format!("    ({:?}, include_bytes!({:?})),\n", id, path));
        }
        out.push_str("];\n");
    }
    // 兼容旧名：32 档
    out.push_str("pub static ICONS: &[(&str, &[u8])] = ICONS_32;\n");

    let dest = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("marker_icons.rs");
    fs::write(dest, out).expect("写 marker_icons.rs 失败");
}
