//! The library's families and what each may import (DEV-1737). `common` imports no family. Each
//! family imports only `common`, except that `neurolynq`'s port probe knows a Verisense by its USB
//! IDs and status, and `if820` knows the Shimmer3R it updates. `recorded`, which replays any
//! family's traces, and `ffi`, the C ABI, sit over the families and may import any of them.
//!
//! A family's code names another module by its path from the crate root (`crate::...`), in a
//! `use` or inline; that is what is checked, comments aside.

use std::fs;
use std::path::{Path, PathBuf};

/// The modules at the crate's root: the families, then the two layers over them.
const FAMILIES: [&str; 6] = [
    "common",
    "logandstream",
    "verisense",
    "neurolynq",
    "smartdock",
    "if820",
];
const LAYERS: [&str; 2] = ["recorded", "ffi"];

/// The modules a family may import, beside its own.
fn allowed(family: &str) -> &'static [&'static str] {
    match family {
        "common" => &[],
        "logandstream" | "verisense" | "smartdock" => &["common"],
        "neurolynq" => &["common", "verisense"],
        "if820" => &["common", "logandstream"],
        _ => unreachable!("{family} is not a family"),
    }
}

fn src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The root modules a file's code names through `crate::`, comments left out.
fn root_modules_named(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in text.lines() {
        let code = line.split("//").next().unwrap_or("");
        let mut rest = code;
        while let Some(at) = rest.find("crate::") {
            rest = &rest[at + "crate::".len()..];
            if let Some(group) = rest.strip_prefix('{') {
                // `crate::{a, b::c}`: the first segment of each.
                let inner = group.split('}').next().unwrap_or("");
                for part in inner.split(',') {
                    let name: String = part
                        .trim()
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect();
                    if !name.is_empty() {
                        names.push(name);
                    }
                }
            } else {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                if !name.is_empty() {
                    names.push(name);
                }
            }
        }
    }
    names
}

#[test]
fn each_family_imports_only_common_and_what_it_is_allowed() {
    let mut wrong = Vec::new();
    for family in FAMILIES {
        let mut files = Vec::new();
        rust_files(&src().join(family), &mut files);
        assert!(!files.is_empty(), "src/{family}/ holds no Rust files");
        for file in files {
            let text = fs::read_to_string(&file).unwrap();
            for name in root_modules_named(&text) {
                let other_module =
                    FAMILIES.contains(&name.as_str()) || LAYERS.contains(&name.as_str());
                if other_module && name != family && !allowed(family).contains(&name.as_str()) {
                    wrong.push(format!(
                        "{} imports {name}",
                        file.strip_prefix(src()).unwrap().display()
                    ));
                }
            }
        }
    }
    wrong.sort();
    wrong.dedup();
    assert!(
        wrong.is_empty(),
        "imports across families:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn the_crate_root_holds_only_the_families_and_the_layers_over_them() {
    let lib = fs::read_to_string(src().join("lib.rs")).unwrap();
    let mut modules: Vec<&str> = lib
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            let l = l.strip_prefix("pub ").unwrap_or(l);
            l.strip_prefix("mod ").and_then(|r| r.strip_suffix(';'))
        })
        .collect();
    modules.sort_unstable();
    let mut expected: Vec<&str> = FAMILIES.iter().chain(LAYERS.iter()).copied().collect();
    expected.sort_unstable();
    assert_eq!(
        modules, expected,
        "src/lib.rs declares a module that is neither a family nor a layer"
    );

    let mut stray = Vec::new();
    for entry in fs::read_dir(src()).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        let module = name.strip_suffix(".rs").unwrap_or(&name);
        if module != "lib" && !expected.contains(&module) {
            stray.push(name);
        }
    }
    assert!(
        stray.is_empty(),
        "src/ holds files outside every family: {stray:?}"
    );
}

#[test]
fn the_check_sees_a_path_in_a_group_and_inline() {
    let names = root_modules_named(
        "use crate::{common::crc, logandstream};\nlet x = crate::verisense::dfu::crc32(&b); // crate::ffi\n",
    );
    assert_eq!(names, ["common", "logandstream", "verisense"]);
}
