//! G20: the client JS lives as readable modules in `src/js/` (one concern
//! per file, numbered in execution order). This script concatenates them in
//! name order into a single asset wrapped in one IIFE, so the page still
//! loads exactly one /assets/ui.js under the same CSP. Function declarations
//! hoist across the whole IIFE, so module order only constrains the
//! top-level statements (theme init first, boot calls last).
use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=src/js");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/js");
    let mut files: Vec<_> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("src/js must exist: {e}"))
        .map(|e| e.map(|e| e.path()).expect("readable entry"))
        .filter(|p| p.extension().is_some_and(|x| x == "js"))
        .collect();
    files.sort();
    let mut out = String::from("(function(){\n");
    for f in &files {
        out.push_str(
            &fs::read_to_string(f).unwrap_or_else(|e| panic!("read {}: {e}", f.display())),
        );
        out.push('\n');
    }
    out.push_str("})();\n");
    let dest = Path::new(&env::var("OUT_DIR").expect("OUT_DIR set by cargo")).join("ui.js");
    fs::write(&dest, out).expect("write concatenated ui.js");
}
