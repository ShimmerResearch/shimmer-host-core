//! The conformance traces' folders (conformance/README.md): each trace in its family's folder of
//! `conformance/traces`, and each name unique across them, since every binding finds a trace by
//! its name alone.

use crate::common;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use common::{all_traces, family_of, FAMILIES};

fn traces_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("conformance/traces")
}

#[test]
fn the_traces_folder_holds_only_the_family_folders() {
    let mut found: Vec<String> = fs::read_dir(traces_root())
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            let name = e.file_name().into_string().unwrap();
            assert!(
                e.path().is_dir(),
                "{name} is in conformance/traces, not in a family's folder"
            );
            name
        })
        .collect();
    found.sort();
    assert_eq!(found, FAMILIES);
}

#[test]
fn each_trace_is_in_its_family_s_folder() {
    let traces = all_traces();
    assert!(traces.len() > 400, "only {} traces", traces.len());
    for path in &traces {
        let name = path.file_stem().unwrap().to_str().unwrap();
        let text = fs::read_to_string(path).unwrap();
        let header = text.lines().next().unwrap_or_default();
        let folder = path
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap();
        assert_eq!(
            folder,
            family_of(header, name),
            "{name}: its kind is {header:?}"
        );
    }
}

#[test]
fn no_two_traces_share_a_name() {
    let mut seen: BTreeMap<String, PathBuf> = BTreeMap::new();
    for family in FAMILIES {
        for entry in fs::read_dir(traces_root().join(family)).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap().to_string();
            if let Some(other) = seen.insert(name.clone(), path.clone()) {
                panic!(
                    "{name} is in two folders: {} and {}",
                    other.display(),
                    path.display()
                );
            }
        }
    }
}
