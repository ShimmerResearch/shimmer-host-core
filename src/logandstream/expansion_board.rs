//! A Shimmer3 or Shimmer3R's board identity, its SR number, and programming it.
//!
//! The identity is page 0 of the board's CAT24C16 EEPROM, absolute bytes 0-15, which the firmware
//! caches at boot and reads its hardware from: the board's SR number (its ID), revision and special
//! revision, in the first three bytes (`Boards/shimmer_boards.c`, `exp_brd_id`, `exp_brd_major`,
//! `exp_brd_minor`; nothing past them). A Shimmer3R has no separate expansion board, so its page
//! names the main board itself, from the same SR table.
//!
//! The firmware keys hardware behaviour on the ID: ExG support needs SR37 or SR47, and its revision
//! gates match the ID first (log-and-stream-common `docs/SHIMMER3_BOARD_REVISIONS.md`). So a page
//! written wrongly changes how the firmware drives the board, not only its label. Programming it is
//! what Consensys's factory build does with "Program Exp. Board ID", over the dock
//! (`DockManager.writeExpansionBoardId`); `LogAndStreamProtocol::write_expansion_board` does it over
//! Bluetooth and `DockProtocol::write_expansion_board` over the dock, each with the page built here.

/// The identity page's length: one EEPROM page (`CAT24C16_PAGE_SIZE`).
pub const ID_PAGE_SIZE: usize = 16;

/// The boards' names (ShimmerVerDetails.mMapOfShimmerHardware), for the Shimmer3 family's SR
/// numbers only. ShimmerGQ, Shimmer4, ECGmd and the Verisense family are left out: a Shimmer3 or
/// Shimmer3R that reported one of theirs would be misprogrammed, and its bare code says more.
pub const SR_BOARD_NAMES: [(u8, &str); 15] = [
    (8, "Bridge Amplifier+"),
    (9, "Span"),
    (14, "GSR+"),
    (31, "IMU"),
    (36, "PROTO3 Mini"),
    (37, "ECG/EMG"),
    (38, "PROTO3 Deluxe"),
    (41, "Base15U"),
    (42, "Base6U"),
    (44, "200g Accel"),
    (46, "GPS"),
    (47, "ECG/EMG/Resp"),
    (48, "GSR+"),
    (49, "Bridge Amplifier+"),
    (55, "High-g Accel"),
];

/// The SR numbers a Shimmer3R is built on: the five fourth-generation boards
/// (`docs/SHIMMER3_BOARD_REVISIONS.md`, "Shimmer3R revision quick reference").
pub const SHIMMER3R_BOARDS: [u8; 5] = [31, 38, 47, 48, 49];

/// The SR numbers a Shimmer3 can carry: every board in `SR_BOARD_NAMES` that is fitted to a
/// sensor. The docks (SR41 Base15U, SR42 Base6U) and the Span (SR9) are left out: they are products
/// of their own, and a sensor that claimed to be one would be misprogrammed.
pub const SHIMMER3_BOARDS: [u8; 12] = [8, 14, 31, 36, 37, 38, 44, 46, 47, 48, 49, 55];

/// One board a host offers when it programs a sensor's SR number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardChoice {
    pub id: u8,
    /// "ECG/EMG/Resp".
    pub name: &'static str,
    /// "ECG/EMG/Resp (SR47)", as Consensys lists them (PnlExpBrdIdSelection.createListOfExpBrds).
    pub label: String,
}

/// The board's name, or None for an SR number `SR_BOARD_NAMES` does not have.
pub fn board_name(id: u8) -> Option<&'static str> {
    SR_BOARD_NAMES
        .iter()
        .find(|(code, _)| *code == id)
        .map(|(_, name)| *name)
}

/// "ECG/EMG/Resp (SR47)" for a named SR number, "SR232" for one without a name.
pub fn board_label(id: u8) -> String {
    match board_name(id) {
        Some(name) => format!("{} (SR{})", name, id),
        None => format!("SR{}", id),
    }
}

/// "SR47-8-1": the ID, revision and special revision, as Shimmer's boards and labels print them.
pub fn sr_code(board: [u8; 3]) -> String {
    format!("SR{}-{}-{}", board[0], board[1], board[2])
}

/// The boards a host should offer when it programs a sensor's SR number, in SR order, each with
/// its name. Hardware version 10, a Shimmer3R, gets `SHIMMER3R_BOARDS`; anything else, a Shimmer3
/// or a sensor that has not said, gets `SHIMMER3_BOARDS`, which holds the Shimmer3R's five too.
/// GSR+ and Bridge Amplifier+ each appear twice for a Shimmer3, as the separate-board and the
/// unified-board SR number: the label's number tells them apart.
pub fn boards_for(hardware_version: Option<u8>) -> Vec<BoardChoice> {
    let ids: &[u8] = if hardware_version == Some(crate::logandstream::model::SHIMMER_3R) {
        &SHIMMER3R_BOARDS
    } else {
        &SHIMMER3_BOARDS
    };
    ids.iter()
        .map(|&id| BoardChoice {
            id,
            name: board_name(id).unwrap_or(""),
            label: board_label(id),
        })
        .collect()
}

/// The 16-byte identity page that programs a board: `[id, revision, special revision, 0xFF × 13]`,
/// as the Java driver's ExpansionBoardDetails.generateExpBrdIdArray builds it, which is what
/// Consensys writes. The whole page, so that bytes left from an earlier programming do not survive:
/// bytes 3-4 are reserved, and 5-10 hold a MAC on a ShimmerGQ 802.15.4 board only, so a Shimmer3 or
/// Shimmer3R leaves them erased.
///
/// The ID must be 1 to 254: 0x00 and 0xFF are the "no board" patterns, which the firmware takes as
/// unset (ShimBrd_isDaughterCardIdSet), so writing either leaves the sensor with no board at all.
/// The revision and special revision are a byte each. An SR number `SR_BOARD_NAMES` does not have
/// is taken, so that a board newer than the table can still be programmed. The error says which
/// value is out of range.
pub fn id_page(
    id: i64,
    revision: i64,
    special_revision: i64,
) -> Result<[u8; ID_PAGE_SIZE], String> {
    if !(1..=254).contains(&id) {
        return Err(format!(
            "SR board id must be an integer 1..254 (got {}); 0 and 255 mean \"no board\".",
            id
        ));
    }
    if !(0..=255).contains(&revision) {
        return Err(format!(
            "SR board revision must be an integer 0..255 (got {}).",
            revision
        ));
    }
    if !(0..=255).contains(&special_revision) {
        return Err(format!(
            "SR special revision must be an integer 0..255 (got {}).",
            special_revision
        ));
    }
    let mut page = [0xFF; ID_PAGE_SIZE];
    page[0] = id as u8;
    page[1] = revision as u8;
    page[2] = special_revision as u8;
    Ok(page)
}

/// `id_page` for a board as the model holds one, `[id, revision, special revision]`.
pub fn id_page_of(board: [u8; 3]) -> Result<[u8; ID_PAGE_SIZE], String> {
    id_page(
        i64::from(board[0]),
        i64::from(board[1]),
        i64::from(board[2]),
    )
}

/// What a write's read-back says when it is not the board written: the firmware acknowledges an
/// out-of-range Bluetooth write without writing anything, and an EEPROM write can fail, so the
/// read-back is the only proof the write landed. A blank page (all 0x00 or all 0xFF) is named as
/// one.
pub fn read_back_mismatch(written: [u8; 3], read: [u8; 3]) -> Option<String> {
    if read == written {
        return None;
    }
    let got = if read == [0x00; 3] || read == [0xFF; 3] {
        "a blank page".to_string()
    } else {
        sr_code(read)
    };
    Some(format!(
        "did not read back: wrote {}, read {}",
        sr_code(written),
        got
    ))
}
