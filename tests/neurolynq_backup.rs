//! A node's sessions planned into NeuroLynQ's Backup tree (`neurolynq::backup`), and each
//! downloaded file checked before it is published there.

#[path = "common/node_file.rs"]
mod node_file;

use std::fs;

use node_file::NodeFile;
use shimmer_host_core::neurolynq::backup::{
    listing_problems, mac_folder_name, parse_session_folder, parse_trial_folder, plan_node_backup,
    storage_state_refusal, ListedSession, NodeStorageError,
};
use shimmer_host_core::neurolynq::gq_file::check_gq_file;
use shimmer_host_core::neurolynq::storage::{
    StorageFileEntry, StorageSession, FLAG_ORPHANED, FLAG_STORAGE_FULL, STATE_CHECKING,
    STATE_FORMATTING, STATE_LOGGING, STATE_NAND_ERROR, STATE_READY, STATE_STOCK_DATA,
    STATE_UNFORMATTED,
};

const STAMP: &str = "2026-09-25_09.30.00";

fn session(handle: u16, db_session: u16, trial: &str, folder: &str) -> StorageSession {
    StorageSession {
        total: 1,
        index: 0,
        handle,
        state: 2,
        flags: 0,
        db_session,
        folder: 3,
        file_count: 0,
        total_bytes: 0,
        trial_folder: trial.into(),
        session_folder: folder.into(),
    }
}

fn listed(trial: &str, folder: &str, files: &[(u16, u32)]) -> ListedSession {
    ListedSession {
        session: session(3, 5, trial, folder),
        files: files
            .iter()
            .map(|&(file, size)| StorageFileEntry { file, size })
            .collect(),
    }
}

#[test]
fn a_plan_lays_each_file_out_as_neurolynq_imports_it() {
    let plan = plan_node_backup(
        "000666ABCDEF",
        &[listed(
            "trial1_1727000000",
            "Shimmer_ABCD-003",
            &[(0, 509), (1, 100)],
        )],
        STAMP,
    )
    .unwrap();
    assert_eq!(plan.mac, "000666abcdef");
    assert_eq!(plan.stamp, STAMP);
    assert_eq!(plan.bytes, 609);
    assert_eq!(plan.sessions.len(), 1);
    let paths: Vec<String> = plan.files.iter().map(|f| f.path()).collect();
    assert_eq!(
        paths,
        [
            "2026-09-25_09.30.00/000666abcdef/data/trial1_1727000000/Shimmer_ABCD-003/000",
            "2026-09-25_09.30.00/000666abcdef/data/trial1_1727000000/Shimmer_ABCD-003/001",
        ]
    );
    assert_eq!(
        (
            plan.files[1].session,
            plan.files[1].handle,
            plan.files[1].file,
            plan.files[1].size
        ),
        (0, 3, 1, 100)
    );
}

#[test]
fn a_plan_keeps_an_empty_session_to_erase_it_but_plans_no_file_for_it() {
    let plan = plan_node_backup(
        "00:06:66:ab:cd:ef",
        &[
            listed("trial1_1727000000", "Shimmer_ABCD-003", &[]),
            listed("trial1_1727000000", "Shimmer_ABCD-004", &[(0, 509)]),
        ],
        STAMP,
    )
    .unwrap();
    assert_eq!(plan.mac, "000666abcdef");
    assert_eq!(plan.sessions.len(), 2);
    assert_eq!(plan.files.len(), 1);
    assert_eq!(plan.files[0].session, 1);
}

#[test]
fn a_plan_refuses_a_folder_name_that_could_climb_out_of_the_backup_tree_or_is_not_a_gqs() {
    for (trial, folder) in [
        ("..", "Shimmer_ABCD-003"),
        ("trial1_1727000000", "../../Windows-000"),
        ("trial1_1727000000", "a\\b-001"),
        ("C:_1", "Shimmer_ABCD-003"),
        ("trial1", "Shimmer_ABCD-003"),
        ("trial1_1727000000", "Shimmer_ABCD"),
    ] {
        let why = plan_node_backup("000666abcdef", &[listed(trial, folder, &[(0, 1)])], STAMP);
        assert!(why.is_err(), "{} / {}", trial, folder);
    }
    assert_eq!(
        plan_node_backup("000666abcdef", &[listed("..", "S-003", &[])], STAMP)
            .unwrap_err()
            .to_string(),
        "the node named a trial folder \"..\", not a folder name"
    );
    assert_eq!(
        plan_node_backup(
            "000666abcdef",
            &[listed("trial1_1727000000", "a\\b-001", &[])],
            STAMP
        )
        .unwrap_err()
        .to_string(),
        "the node named a session folder \"a\\\\b-001\", not a folder name"
    );
    assert_eq!(
        plan_node_backup("000666abcdef", &[listed("trial1", "S-003", &[])], STAMP)
            .unwrap_err()
            .to_string(),
        "\"trial1\" is not a valid trial folder name (expected <TrialName>_<ConfigTime>)."
    );
}

/// Two files the plan would write to one path: the second would overwrite the first. A file
/// number listed twice, a session listed twice, and folders that differ only in case, which are
/// one folder on Windows and macOS, wherever the plan is made.
#[test]
fn a_plan_refuses_two_files_with_one_path() {
    let trial = "trial1_1727000000";
    let mut twice = listed(trial, "Shimmer_ABCD-003", &[(0, 1)]);
    twice.session.handle = 4;
    for (what, sessions) in [
        (
            "a file twice",
            vec![listed(trial, "Shimmer_ABCD-003", &[(0, 1), (0, 2)])],
        ),
        (
            "a session twice",
            vec![listed(trial, "Shimmer_ABCD-003", &[(0, 1)]), twice],
        ),
        (
            "folders alike but for case",
            vec![
                listed(trial, "Shimmer_ABCD-003", &[(0, 1)]),
                listed(trial, "shimmer_abcd-003", &[(0, 1)]),
            ],
        ),
    ] {
        let why = plan_node_backup("000666abcdef", &sessions, STAMP).unwrap_err();
        assert!(
            why.to_string().contains("two files would be written to "),
            "{}: {}",
            what,
            why
        );
    }
    // Apart, they are planned.
    plan_node_backup(
        "000666abcdef",
        &[
            listed(trial, "Shimmer_ABCD-003", &[(0, 1)]),
            listed(trial, "Shimmer_ABCD-004", &[(0, 1)]),
        ],
        STAMP,
    )
    .unwrap();
}

/// The stamp is a folder too: one that is not a folder's name, or that names more than one, is
/// refused, as is a folder name longer than a node gives (`storage::NAME_MAX`).
#[test]
fn a_plan_refuses_a_stamp_that_is_not_one_folder_and_a_name_too_long() {
    let one = [listed("trial1_1727000000", "Shimmer_ABCD-003", &[(0, 1)])];
    for stamp in ["", "..", "a/b", "a\\b", "C:", "x."] {
        let why = plan_node_backup("000666abcdef", &one, stamp).unwrap_err();
        assert!(
            why.to_string().starts_with("the import stamp "),
            "{:?}: {}",
            stamp,
            why
        );
    }
    let long = listed("trial1_1727000000", "Shimmer_ABCDEFGHIJKLMN-003", &[(0, 1)]);
    let why = plan_node_backup("000666abcdef", &[long], STAMP).unwrap_err();
    assert_eq!(
        why.to_string(),
        "the node named a session folder \"Shimmer_ABCDEFGHIJKLMN-003\" of 26 bytes; a node's \
         are 24 at most"
    );
}

#[test]
fn a_plan_refuses_a_mac_no_folder_can_be_named_by() {
    let why = plan_node_backup("0006", &[], STAMP).unwrap_err();
    assert_eq!(why, NodeStorageError::NotAMac("0006".into()));
    assert_eq!(
        why.to_string(),
        "\"0006\" is not a MAC a Backup folder can be named by"
    );
    assert_eq!(
        mac_folder_name("00:06:66:AB:CD:EF").unwrap(),
        "000666abcdef"
    );
    assert_eq!(mac_folder_name("000666abcdef0"), None);
}

#[test]
fn folder_names_split_where_neurolynq_splits_them() {
    assert_eq!(
        parse_trial_folder("my_trial_1727000000").unwrap(),
        ("my_trial", "1727000000")
    );
    assert_eq!(
        parse_session_folder("Shimmer-A-012").unwrap(),
        ("Shimmer-A", "012")
    );
    for bad in ["_1", "trial_", "trial"] {
        assert_eq!(
            parse_trial_folder(bad).unwrap_err(),
            format!(
                "\"{}\" is not a valid trial folder name (expected <TrialName>_<ConfigTime>).",
                bad
            )
        );
    }
    for bad in ["-1", "Shimmer-", "Shimmer"] {
        assert_eq!(
            parse_session_folder(bad).unwrap_err(),
            format!(
                "\"{}\" is not a valid session folder name (expected <ShimmerName>-<SessionNumber>).",
                bad
            )
        );
    }
    assert_eq!(
        parse_session_folder("Shimmer-01a").unwrap_err(),
        "\"Shimmer-01a\" has a non-numeric session number (\"01a\")."
    );
}

#[test]
fn a_download_runs_only_on_storage_that_is_ready_or_holds_nothing() {
    assert_eq!(storage_state_refusal(STATE_READY, FLAG_STORAGE_FULL), None);
    assert_eq!(storage_state_refusal(STATE_UNFORMATTED, 0), None);
    let text = |state: u8, flags: u8| storage_state_refusal(state, flags).unwrap().to_string();
    assert_eq!(
        text(STATE_UNFORMATTED, FLAG_ORPHANED),
        "the node has lost its session directory over data it wrote: nothing can be listed \
         until it is formatted, which destroys that data"
    );
    assert_eq!(
        text(STATE_READY, FLAG_ORPHANED),
        text(STATE_UNFORMATTED, FLAG_ORPHANED)
    );
    assert_eq!(
        text(STATE_STOCK_DATA, 0),
        "the node holds stock Verisense data no host has fetched; formatting it destroys that \
         data"
    );
    assert_eq!(text(STATE_LOGGING, 1), "the node is logging");
    assert_eq!(
        text(STATE_FORMATTING, 0),
        "the node is busy: try again when INFO says READY"
    );
    assert_eq!(text(STATE_CHECKING, 0), text(STATE_FORMATTING, 0));
    assert_eq!(
        text(STATE_NAND_ERROR, 0),
        "the node's storage is in state 5"
    );
    assert_eq!(text(9, 0), "the node's storage is in state 9");
}

// --- Verifying what was downloaded --------------------------------------------------------------

fn plan_for(
    folder: &str,
    db_session: u16,
    size: usize,
) -> shimmer_host_core::neurolynq::backup::NodeBackupPlan {
    let mut l = listed("trial1_1727000000", folder, &[(0, size as u32)]);
    l.session.db_session = db_session;
    plan_node_backup("000666ABCDEF", &[l], STAMP).unwrap()
}

#[test]
fn a_file_that_is_the_nodes_and_where_it_was_listed_is_published() {
    let file = NodeFile::new(68, 3).sync(true).build();
    let plan = plan_for("Shimmer_ABCD-004", 5, file.len());
    let check = plan.verify(0, &file, "00:06:66:AB:CD:EF").unwrap();
    assert_eq!(check.records, 3 * 55);
}

#[test]
fn a_file_from_another_device_is_refused_with_its_path() {
    let real = fs::read(format!(
        "{}/tests/data/neurolynq/gq_sr56_test003_000.bin",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    // A node's header from the real GQ's MAC.
    let file = NodeFile::new(68, 1).mac("aabbccdd0196").build();
    let plan = plan_for("Shimmer_ABCD-004", 5, file.len());
    let why = plan.verify(0, &file, "000666ABCDEF").unwrap_err();
    assert_eq!(
        why.to_string(),
        "data/trial1_1727000000/Shimmer_ABCD-004/000: the header's MAC is AABBCCDD0196, the \
         device's 000666ABCDEF"
    );
    // A GQ's own file gives no record size: refused, never guessed.
    let why = plan
        .verify(0, &real, "AABBCCDD0196")
        .unwrap_err()
        .to_string();
    assert!(why.contains("no record size for hardware 57"), "{}", why);
}

#[test]
fn a_file_whose_header_disagrees_with_its_listing_is_refused() {
    let file = NodeFile::new(68, 1).config_time(1_727_000_001).build();
    let plan = plan_for("Shimmer_ABCD-004", 5, file.len());
    let why = plan
        .verify(0, &file, "000666abcdef")
        .unwrap_err()
        .to_string();
    assert!(
        why.ends_with("the header's config time is 1727000001, the folder's 1727000000"),
        "{}",
        why
    );

    let file = NodeFile::new(68, 1).session_number(6).build();
    let why = plan
        .verify(0, &file, "000666abcdef")
        .unwrap_err()
        .to_string();
    assert!(
        why.ends_with("the header's session number is 6, the listing's 5"),
        "{}",
        why
    );

    let check = check_gq_file(&file, None, None).unwrap();
    assert_eq!(
        listing_problems(&plan.sessions[0], &check),
        ["the header's session number is 6, the listing's 5"]
    );
}

#[test]
fn a_file_cut_short_or_not_in_the_plan_is_refused() {
    let file = NodeFile::new(61, 2).build();
    let plan = plan_for("Shimmer_ABCD-004", 5, file.len());
    let why = plan
        .verify(0, &file[..file.len() - 1], "000666abcdef")
        .unwrap_err();
    assert_eq!(
        why,
        NodeStorageError::FileRefused {
            path: "data/trial1_1727000000/Shimmer_ABCD-004/000".into(),
            problems: vec!["509 bytes past the last whole block of 510".into()],
        }
    );
    let why = plan.verify(0, &file[..100], "000666abcdef").unwrap_err();
    assert_eq!(
        why.to_string(),
        "data/trial1_1727000000/Shimmer_ABCD-004/000: GQ file: 100 bytes, shorter than its header"
    );
    assert_eq!(
        plan.verify(1, &file, "000666abcdef").unwrap_err(),
        NodeStorageError::NoSuchFile(1)
    );
}
