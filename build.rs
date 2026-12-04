//! Embeds the built web interface (`web/dist`) into the binary.
//!
//! Generates `$OUT_DIR/ui_assets.rs`, a table of `(path, content type,
//! bytes)` using `include_bytes!`. When `web/dist` has not been built the
//! table is empty and the server shows a short "build the UI" page instead,
//! so the crate always compiles without Node.

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let dist = manifest.join("web").join("dist");
    println!("cargo:rerun-if-changed=web/dist");

    let mut files = Vec::new();
    if dist.join("index.html").is_file() {
        collect(&dist, &dist, &mut files);
        files.sort();
    } else {
        println!(
            "cargo:warning=web/dist not found: the web interface will not be embedded \
             (run `npm ci && npm run build` in web/)"
        );
    }

    let mut out = String::from("pub static ASSETS: &[(&str, &str, &[u8])] = &[\n");
    for (route, path) in &files {
        println!("cargo:rerun-if-changed={}", path.display());
        writeln!(
            out,
            "    ({route:?}, {:?}, include_bytes!({:?})),",
            content_type(path),
            path.display().to_string()
        )
        .unwrap();
    }
    out.push_str("];\n");

    let target = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("ui_assets.rs");
    fs::write(target, out).unwrap();
}

fn collect(root: &Path, dir: &Path, files: &mut Vec<(String, PathBuf)>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        // Directories are watched too, so added or removed files trigger a rebuild.
        println!("cargo:rerun-if-changed={}", path.display());
        if path.is_dir() {
            collect(root, &path, files);
        } else {
            let relative = path.strip_prefix(root).unwrap();
            let route = format!(
                "/{}",
                relative
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/")
            );
            files.push((route, path));
        }
    }
}

fn content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
    {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}
