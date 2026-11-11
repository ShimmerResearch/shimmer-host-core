//! The MAX86xxx PPG LED test's verdict (`message::write_max86xxx_led_test`): an operator looks at
//! the board, so a test that did not run must not be taken for LEDs that are dead.
//!
//! The device ACKs the test once the LEDs are set. Its NACK is the same byte for three causes, as
//! the firmware sends NACK_GENERIC for each (asm_payload_parse.c, CMD_AR_TEST_CMD): the MAX86xxx did
//! not answer (`max86xxx_ledTest` failed: the PPG's bus is wedged or the chip unreachable), the
//! board has no MAX86xxx (`doesHwSupportPpg`), or the firmware does not know the test. Nothing in
//! the reply tells them apart, so the board the production configuration gives decides: a board
//! with the chip that NACKs has a PPG fault, one without it never ran the test. Where the board is
//! not known (a production configuration erased, or not read, or an SR68-8's without its internal
//! version), a NACK is inconclusive: the firmware may have refused it for any of the three, so it
//! is neither taken for a fault nor for "not supported", which would pass a board whose PPG is
//! at fault.

use super::factory_test_report::max86xxx_present;
use super::payloads::ProductionConfig;

/// Why the LED test did not pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PpgLedTestFailure {
    /// The device refused it on a board with a MAX86xxx: the PPG did not answer. Its LEDs are not
    /// known to be dead.
    PpgComms,
    /// The device refused it on a board without a MAX86xxx: the test never ran. Not a fault.
    NotSupported,
    /// No reply in time: the link's problem, no verdict on the PPG.
    NoResponse,
    /// It ended otherwise: the link lost, or refused on a board not known. No verdict on the PPG.
    Unknown,
}

impl PpgLedTestFailure {
    /// Its name, as hosts and traces give it.
    pub fn name(self) -> &'static str {
        match self {
            PpgLedTestFailure::PpgComms => "ppg-comms",
            PpgLedTestFailure::NotSupported => "not-supported",
            PpgLedTestFailure::NoResponse => "no-response",
            PpgLedTestFailure::Unknown => "unknown",
        }
    }
}

/// Whether the board a production configuration gives has a MAX86xxx, as the firmware decides it
/// before it runs the test (`factory_test_report::max86xxx_present`): None where it is not known,
/// the configuration erased, not read, or an SR68-8's without its internal version.
pub fn hardware_ppg_support(production: Option<&ProductionConfig>) -> Option<bool> {
    let p = production?;
    max86xxx_present(
        p.hardware,
        p.extension.as_ref().map(|e| e.hardware_internal),
    )
}

/// What the device's NACK of the test means on a board with this support: `NotSupported` on one
/// known to have no MAX86xxx, `PpgComms` on one known to have one, else `Unknown`.
pub fn classify_refusal(hardware_ppg_support: Option<bool>) -> PpgLedTestFailure {
    match hardware_ppg_support {
        Some(false) => PpgLedTestFailure::NotSupported,
        Some(true) => PpgLedTestFailure::PpgComms,
        None => PpgLedTestFailure::Unknown,
    }
}

/// The failure in words, for an operator: `detail` says what happened where the failure is
/// `NoResponse` or `Unknown`.
pub fn failure_message(failure: PpgLedTestFailure, detail: &str) -> String {
    match failure {
        PpgLedTestFailure::PpgComms => "the PPG LED test failed: the device refused it, so the \
                                        MAX86xxx did not answer (a PPG bus fault); its LEDs are \
                                        not known to be dead, so the board is not to be failed \
                                        for them"
            .to_string(),
        PpgLedTestFailure::NotSupported => "the PPG LED test was refused: this board has no \
                                            MAX86xxx, so the firmware never ran it; not a fault \
                                            of the unit"
            .to_string(),
        PpgLedTestFailure::NoResponse => format!(
            "the PPG LED test is inconclusive: {}; a link problem, not a verdict on the PPG LEDs",
            detail
        ),
        PpgLedTestFailure::Unknown => format!(
            "the PPG LED test is inconclusive: {}; no verdict on the PPG LEDs",
            detail
        ),
    }
}
