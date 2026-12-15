//! The Verisense factory test report read line by line: the text the firmware prints for its
//! hardware test report in; each test's number, which test it is, its verdict, values and text,
//! the MCU's and the Shimmer model's information, and the overall result with its `testResult`
//! mask out.
//!
//! The firmware is the reference: verisense-firmware `Includes/ASM_common_source/Test/`
//! (`hal_factoryTest.c`, what each test prints; `hal_factoryTest.h`, the WS_TEST_ numbers;
//! `shimmer_test.c`, ShimFactoryTest_run's banners, firmware version and Overall Result line) and
//! docs/VERISENSE_FACTORY_TEST_REPORT.md (the format, the tests by section, WS_TEST_0009's detail,
//! the `testResult` bit map and how to decode a mask). A host asks for the report with test mode
//! 0xFE (VERISENSE_COMMUNICATION_PROTOCOL.md 7.9), and the firmware prints it as plain text, a
//! line at a time, each built in a 128-byte buffer: a `TEST START` banner, the firmware version,
//! sections (`MCU:`, `Battery:`, ...) of test lines (` - WS_TEST_0007 - FAIL: VBatt = 483mV
//! (3700-4400mV)`) and the lines under them, then the `Overall Result` line and a `TEST END`
//! banner. Taking the text from the link is the session's; this reads it once the host has it,
//! whole or cut short.
//!
//! Where the firmware leaves the host a choice, the reader makes one for every host:
//! - A test is known by its words, not its number. Firmware before v2.00.012 numbered the tests
//!   from the USB test on one lower, before the LF crystal test took 0003, and the words did not
//!   change. The number printed is kept, and the mask is read through the numbers the report
//!   printed (`FactoryTestReport::failed`). Only a line cut before its words is known by its
//!   number, in the numbering of the firmware the report names.
//! - A line longer than the firmware's buffer loses its CRLF, and the next line runs on (the doc's
//!   §3, on the LF crystal's WARNING): a line is split wherever another line's start appears in
//!   it, and kept whole in `split`.
//! - The degree sign: the firmware prints byte 0xB0 alone, which reaches a host as `°`, as `Â°` or
//!   U+FFFD, or not at all, by how it decoded the bytes. The first three are read as `°`, and
//!   values are read past any of them.
//! - Nothing is refused: a line no rule reads is kept in `unread`, and a test whose words the
//!   reader does not know is kept with its number, verdict and text.
//! - The passkey printed under the Shimmer model is the device's secret: its line is read, and
//!   nothing of it kept.

use super::payloads::correct_hw_version;
use super::{
    FirmwareVersion, HardwareVersion, VERISENSE_DEV_BRD, VERISENSE_PPG, VERISENSE_PULSE_PLUS,
};
use crate::common::factory_test::{overall_result, FactoryTestVerdict};
use crate::common::record::{Record, Value};

/// The first firmware that numbers the tests as `hal_factoryTest.h` does now: the LF crystal test
/// took WS_TEST_0003 after v2.00.011 was released, so v2.00.011 is the last with the old numbers.
pub const CURRENT_NUMBERING: FirmwareVersion = FirmwareVersion {
    major: 2,
    minor: 0,
    internal: 12,
};

/// How a report numbers its tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Numbering {
    /// Before v2.00.012: the first two as now, then WS_TEST_0003 the USB test through
    /// WS_TEST_0019 the battery LED, and no LF crystal, NAND health or bootloader test.
    Legacy,
    /// From v2.00.012: `hal_factoryTest.h`'s.
    Current,
}

/// The tests, in WS_TEST_ order (`hal_factoryTest.h`; the doc's appendix A).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Test {
    /// The MCU's core voltage.
    Vcore,
    McuTemperature,
    /// The 32.768 kHz LF crystal's frequency error, against the 32 MHz HFXO.
    LfCrystal,
    UsbPowerGood,
    /// The CAT24M01 EEPROM.
    Eeprom,
    /// The Shimmer model: the production configuration is set.
    ShimmerModel,
    BatteryVoltage,
    BatteryCharger,
    /// The VD6283TX ambient light sensor, and its flicker link in builds that have one.
    LightSensor,
    /// The skin temperature sensor, an MLX90632 the firmware prints as MLX90640.
    ThermalSensor,
    /// The MAX32674C algorithm hub.
    AlgorithmHub,
    /// The PPG front end: the MAX86176 behind the hub, or on a first-generation board its
    /// MAX86xxx.
    PulseOximeter,
    /// The LIS2DW12.
    Accelerometer,
    /// The LSM6DSV, or on a first-generation board the LSM6DS3.
    Imu,
    /// The LIS2MDL.
    Magnetometer,
    /// The long-term (NAND) flash.
    LongTermFlash,
    /// The short-term flashes (MX25R).
    ShortTermFlash1,
    ShortTermFlash2,
    /// The operational status LED, on the left.
    StatusLed,
    /// The battery status LED, on the right.
    BatteryLed,
    /// The long-term flash's health: a census of its bad blocks, and a stress of blocks sampled
    /// across it.
    NandHealth,
    /// The bootloader the unit carries: v3 on second-generation hardware.
    Bootloader,
}

impl Test {
    pub const ALL: [Test; 22] = [
        Test::Vcore,
        Test::McuTemperature,
        Test::LfCrystal,
        Test::UsbPowerGood,
        Test::Eeprom,
        Test::ShimmerModel,
        Test::BatteryVoltage,
        Test::BatteryCharger,
        Test::LightSensor,
        Test::ThermalSensor,
        Test::AlgorithmHub,
        Test::PulseOximeter,
        Test::Accelerometer,
        Test::Imu,
        Test::Magnetometer,
        Test::LongTermFlash,
        Test::ShortTermFlash1,
        Test::ShortTermFlash2,
        Test::StatusLed,
        Test::BatteryLed,
        Test::NandHealth,
        Test::Bootloader,
    ];

    /// Its number, WS_TEST_000n: bit n - 1 of the mask.
    pub fn id(self) -> u8 {
        Test::ALL
            .iter()
            .position(|&t| t == self)
            .map_or(0, |i| i as u8 + 1)
    }

    /// Its number before v2.00.012, None for the tests added since.
    pub fn legacy_id(self) -> Option<u8> {
        match self {
            Test::Vcore | Test::McuTemperature => Some(self.id()),
            Test::LfCrystal | Test::NandHealth | Test::Bootloader => None,
            _ => Some(self.id() - 1),
        }
    }

    /// The test a number names in a numbering.
    pub fn numbered(id: u8, numbering: Numbering) -> Option<Test> {
        Test::ALL.into_iter().find(|t| match numbering {
            Numbering::Current => t.id() == id,
            Numbering::Legacy => t.legacy_id() == Some(id),
        })
    }
}

/// A test line's verdict: the word after its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    /// The test's bit is set in the mask.
    Fail,
    /// Neither, its bit clear: the LF crystal fast on a board before the load-capacitor fix, the
    /// NAND health test skipped on flash not erased, an LED not judged on a unit left uncovered.
    Warning,
    /// `not applicable for this model`: the board has no such part.
    NotApplicable,
    /// A line that reports and does not judge: USB power good, the charger's status, an LED
    /// walked through its colours for the operator to judge.
    Info,
    /// The line ends before its verdict, as a report cut short there does (the doc's §6).
    Missing,
}

/// One test as the report printed it.
#[derive(Debug, Clone, PartialEq)]
pub struct TestResult {
    /// The number printed; None for WS_TEST_UNKNOWN.
    pub id: Option<u8>,
    /// The test, known by its words, or by its number in the report's numbering where the line
    /// was cut before them; None for one the reader does not know.
    pub test: Option<Test>,
    pub verdict: Verdict,
    /// What its lines give, as named numbers and text, `fields`' shape (a flag is 1 or 0); a value
    /// the line does not print is left out.
    pub values: Record,
    /// Its text: the line after its number, then each line printed under it, trimmed.
    pub detail: Vec<String>,
}

impl TestResult {
    /// The value named `name`, where the lines gave it.
    pub fn value(&self, name: &str) -> Option<&Value> {
        self.values.iter().find(|(k, _)| *k == name).map(|(_, v)| v)
    }
}

/// The MCU's lines above its tests (FactoryTest_printMcuDetails).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mcu {
    /// The BLE MAC address, 12 hex digits.
    pub mac_id: Option<String>,
    /// The nRF52840's FICR device ID, `0x` and 16 hex digits.
    pub device_id: Option<String>,
    pub part: Option<String>,
    pub variant: Option<String>,
    /// Why the device last booted, the reset reason it latched (RESETREAS): 0 power-on or
    /// brownout, 0xFF once a payload has been packaged since (the doc's §1).
    pub last_reset: Option<u8>,
    /// The reasons as printed: `power-on/brownout`, or the flags' names (`RESETPIN SREQ`).
    pub last_reset_reasons: Option<String>,
    /// The boots counted, which the report's EEPROM test resets to 0 for the next.
    pub boot_count: Option<u32>,
}

/// The production configuration the Shimmer model test prints (FactoryTest_printShimmerModel).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Model {
    /// The board's name, as `Verisense Pulse+`.
    pub name: Option<String>,
    /// From `(SR68-9-0)`, after `payloads::correct_hw_version`.
    pub hardware: Option<HardwareVersion>,
    pub hardware_internal: Option<u16>,
    /// The ID's first eight hex digits, as `payloads::ProductionConfig` names them.
    pub manufacturing_order_number: Option<String>,
    /// Its last four, from the MAC address.
    pub mac_id_short: Option<String>,
    pub advertising_prefix: Option<String>,
    /// As printed: two characters (`00`), or `0x` and four hex digits when not set.
    pub passkey_id: Option<String>,
    /// `No Passkey`, `Basic Passkey`, `Clinical Trial Passkey` or `Unknown Passkey ID`.
    pub passkey_kind: Option<String>,
}

/// A report, read.
#[derive(Debug, Clone, PartialEq)]
pub struct FactoryTestReport {
    /// The `TEST START` banner came.
    pub started: bool,
    /// The `TEST END` banner came: the report is whole.
    pub complete: bool,
    /// The firmware that printed it, from its `Firmware version: v2.01.003` line, which older
    /// firmware does not print.
    pub firmware: Option<FirmwareVersion>,
    /// The temperatures the chips must read, from `Temperature pass range set to 10-40° C`.
    pub temperature_range_c: Option<(f64, f64)>,
    pub mcu: Mcu,
    /// None until the Shimmer model test prints the production configuration: a blank board's
    /// does not.
    pub model: Option<Model>,
    /// In the order printed. An LED test is one result: the firmware prints its heading, walks the
    /// LEDs, then on a second-generation board prints its verdict after both LEDs' walks.
    pub tests: Vec<TestResult>,
    /// The `Overall Result` line's verdict and mask, read as the Shimmer's report's
    /// (`factory_test::overall_result`): None and 0 without the line, as a report cut short has
    /// none; 0 on a PASS.
    pub verdict: FactoryTestVerdict,
    pub failure_mask: u32,
    /// The lines no rule reads, as they came.
    pub unread: Vec<String>,
    /// The lines the firmware ran together, as they came, each read as the lines it holds.
    pub split: Vec<String>,
}

impl FactoryTestReport {
    /// Reads a report, or as much of one as the text holds; nothing is refused.
    pub fn parse(text: &str) -> FactoryTestReport {
        let text = text.replace("Â°", "°").replace('\u{FFFD}', "°");
        let mut reader = Reader {
            report: FactoryTestReport {
                started: false,
                complete: false,
                firmware: None,
                temperature_range_c: None,
                mcu: Mcu::default(),
                model: None,
                tests: Vec::new(),
                verdict: FactoryTestVerdict::None,
                failure_mask: 0,
                unread: Vec::new(),
                split: Vec::new(),
            },
            open: None,
            leds: 0,
        };
        for line in text.split(['\r', '\n']) {
            reader.physical_line(line);
        }
        reader.report
    }

    /// The numbering the report's tests use, by its firmware; None where it printed none.
    pub fn numbering(&self) -> Option<Numbering> {
        self.firmware.map(|f| {
            if f >= CURRENT_NUMBERING {
                Numbering::Current
            } else {
                Numbering::Legacy
            }
        })
    }

    /// The mask's failed tests, bit by bit (the doc's appendix A.2: the firmware's own
    /// ws_test_mask_to_str names one bit alone): bit n - 1 as number n, and the test the report
    /// printed as WS_TEST_000n; where it printed none, the test n names in the report's numbering
    /// (the current one where that is not known). None for a number that names no test.
    pub fn failed(&self) -> Vec<(u8, Option<Test>)> {
        let numbering = self.numbering().unwrap_or(Numbering::Current);
        (0..32u8)
            .filter(|bit| self.failure_mask & (1 << bit) != 0)
            .map(|bit| {
                let id = bit + 1;
                let test = match self.tests.iter().find(|t| t.id == Some(id)) {
                    Some(printed) => printed.test,
                    None => Test::numbered(id, numbering),
                };
                (id, test)
            })
            .collect()
    }

    /// The result of `test`, where the report printed it.
    pub fn test(&self, test: Test) -> Option<&TestResult> {
        self.tests.iter().find(|t| t.test == Some(test))
    }
}

// --- As named fields, for the C ABI -------------------------------------------------------------
//
// The C ABI gives a report as records of named fields, as it gives the Shimmer's report
// (`crate::logandstream::factory_test_report`) and a payload (`fields`): a number or text each, an enum as text,
// its name in capitals, and a value the report did not print left out. The names are the same in
// every binding, and the same as the Shimmer report's where they are the same thing.

impl Test {
    /// As the C ABI names it: `VCORE`, `MCU_TEMPERATURE`, ... `BOOTLOADER`.
    pub fn name(self) -> &'static str {
        match self {
            Test::Vcore => "VCORE",
            Test::McuTemperature => "MCU_TEMPERATURE",
            Test::LfCrystal => "LF_CRYSTAL",
            Test::UsbPowerGood => "USB_POWER_GOOD",
            Test::Eeprom => "EEPROM",
            Test::ShimmerModel => "SHIMMER_MODEL",
            Test::BatteryVoltage => "BATTERY_VOLTAGE",
            Test::BatteryCharger => "BATTERY_CHARGER",
            Test::LightSensor => "LIGHT_SENSOR",
            Test::ThermalSensor => "THERMAL_SENSOR",
            Test::AlgorithmHub => "ALGORITHM_HUB",
            Test::PulseOximeter => "PULSE_OXIMETER",
            Test::Accelerometer => "ACCELEROMETER",
            Test::Imu => "IMU",
            Test::Magnetometer => "MAGNETOMETER",
            Test::LongTermFlash => "LONG_TERM_FLASH",
            Test::ShortTermFlash1 => "SHORT_TERM_FLASH_1",
            Test::ShortTermFlash2 => "SHORT_TERM_FLASH_2",
            Test::StatusLed => "STATUS_LED",
            Test::BatteryLed => "BATTERY_LED",
            Test::NandHealth => "NAND_HEALTH",
            Test::Bootloader => "BOOTLOADER",
        }
    }
}

impl Verdict {
    /// As the C ABI names it, as the Shimmer report's verdicts: `PASS`, `FAIL`, `WARNING`,
    /// `NOT_APPLICABLE`, `INFO`, `MISSING`.
    pub fn name(self) -> &'static str {
        match self {
            Verdict::Pass => "PASS",
            Verdict::Fail => "FAIL",
            Verdict::Warning => "WARNING",
            Verdict::NotApplicable => "NOT_APPLICABLE",
            Verdict::Info => "INFO",
            Verdict::Missing => "MISSING",
        }
    }
}

impl TestResult {
    /// The test as the C ABI gives it, as the Shimmer report's tests: `number` (where printed),
    /// `test` (where known), `verdict`, `detail` (its lines, an LF between each two), then its
    /// values.
    pub fn fields(&self) -> Vec<(String, Value)> {
        let mut fields = Vec::new();
        if let Some(id) = self.id {
            fields.push(("number".to_string(), Value::Number(f64::from(id))));
        }
        if let Some(test) = self.test {
            fields.push(("test".to_string(), Value::Text(test.name().into())));
        }
        fields.push((
            "verdict".to_string(),
            Value::Text(self.verdict.name().into()),
        ));
        fields.push(("detail".to_string(), Value::Text(self.detail.join("\n"))));
        fields.extend(self.values.iter().map(|(k, v)| (k.to_string(), v.clone())));
        fields
    }
}

impl FactoryTestReport {
    /// The report as the C ABI gives it, in this order, each left out where the report did not
    /// print it: `started` and `complete` (1 or 0), `board` (`VERISENSE`, as the Shimmer report
    /// names it); `firmware_major`, `firmware_minor` and `firmware_internal`, and `numbering`
    /// (`CURRENT` or `LEGACY`, by the firmware); `temperature_low_c` and `temperature_high_c`; the
    /// MCU's lines, `mac_id`, `device_id`, `part`, `variant`, `last_reset`, `last_reset_reasons` and
    /// `boot_count`; the model, `model_name`, `hardware_major`, `hardware_minor`,
    /// `hardware_internal`, `manufacturing_order_number`, `mac_id_short`, `advertising_prefix`,
    /// `passkey_id` and `passkey_kind`; the Overall Result line's `verdict` (`PASS` or `FAIL`), then
    /// always `failure_mask`; then `unread` and `split`, the lines no rule read and the lines the
    /// firmware ran together, an LF between each two, where there are any.
    pub fn fields(&self) -> Vec<(String, Value)> {
        let mut fields: Vec<(String, Value)> = Vec::new();
        let number = |fields: &mut Vec<(String, Value)>, key: &str, v: Option<f64>| {
            if let Some(v) = v {
                fields.push((key.to_string(), Value::Number(v)));
            }
        };
        let text = |fields: &mut Vec<(String, Value)>, key: &str, v: Option<&str>| {
            if let Some(v) = v {
                fields.push((key.to_string(), Value::Text(v.to_string())));
            }
        };
        let flag = |b: bool| if b { 1.0 } else { 0.0 };
        number(&mut fields, "started", Some(flag(self.started)));
        number(&mut fields, "complete", Some(flag(self.complete)));
        text(&mut fields, "board", Some("VERISENSE"));
        let firmware = self.firmware;
        number(
            &mut fields,
            "firmware_major",
            firmware.map(|f| f64::from(f.major)),
        );
        number(
            &mut fields,
            "firmware_minor",
            firmware.map(|f| f64::from(f.minor)),
        );
        number(
            &mut fields,
            "firmware_internal",
            firmware.map(|f| f64::from(f.internal)),
        );
        let numbering = self.numbering().map(|n| match n {
            Numbering::Current => "CURRENT",
            Numbering::Legacy => "LEGACY",
        });
        text(&mut fields, "numbering", numbering);
        number(
            &mut fields,
            "temperature_low_c",
            self.temperature_range_c.map(|r| r.0),
        );
        number(
            &mut fields,
            "temperature_high_c",
            self.temperature_range_c.map(|r| r.1),
        );
        let mcu = &self.mcu;
        text(&mut fields, "mac_id", mcu.mac_id.as_deref());
        text(&mut fields, "device_id", mcu.device_id.as_deref());
        text(&mut fields, "part", mcu.part.as_deref());
        text(&mut fields, "variant", mcu.variant.as_deref());
        number(&mut fields, "last_reset", mcu.last_reset.map(f64::from));
        text(
            &mut fields,
            "last_reset_reasons",
            mcu.last_reset_reasons.as_deref(),
        );
        number(&mut fields, "boot_count", mcu.boot_count.map(f64::from));
        if let Some(m) = &self.model {
            text(&mut fields, "model_name", m.name.as_deref());
            number(
                &mut fields,
                "hardware_major",
                m.hardware.map(|h| f64::from(h.major)),
            );
            number(
                &mut fields,
                "hardware_minor",
                m.hardware.map(|h| f64::from(h.minor)),
            );
            number(
                &mut fields,
                "hardware_internal",
                m.hardware_internal.map(f64::from),
            );
            text(
                &mut fields,
                "manufacturing_order_number",
                m.manufacturing_order_number.as_deref(),
            );
            text(&mut fields, "mac_id_short", m.mac_id_short.as_deref());
            text(
                &mut fields,
                "advertising_prefix",
                m.advertising_prefix.as_deref(),
            );
            text(&mut fields, "passkey_id", m.passkey_id.as_deref());
            text(&mut fields, "passkey_kind", m.passkey_kind.as_deref());
        }
        let verdict = match self.verdict {
            FactoryTestVerdict::None => None,
            FactoryTestVerdict::Pass => Some("PASS"),
            FactoryTestVerdict::Fail => Some("FAIL"),
        };
        text(&mut fields, "verdict", verdict);
        number(
            &mut fields,
            "failure_mask",
            Some(f64::from(self.failure_mask)),
        );
        let lines = |l: &[String]| (!l.is_empty()).then(|| l.join("\n"));
        text(&mut fields, "unread", lines(&self.unread).as_deref());
        text(&mut fields, "split", lines(&self.split).as_deref());
        fields
    }
}

/// Whether a board carries a MAX86xxx PPG front end, as the firmware decides it (shimmer_boards.c,
/// ShimBrd_isMax86xxxSupportedForHwVersion): the PPG and dev boards and the Pulse+, but an SR68-8
/// whose production configuration's internal version has bit 1 set (HW_INTERNAL_VER_FLAG_MAX86XXX,
/// the chip not placed). The GSR+'s PPG is analog (docs/VERISENSE_MODEL_IC_MATRIX.md).
///
/// The firmware runs the MAX86xxx LED test (`message::debug_mode::MAX86XXX_LED_TEST`) only on such
/// a board (asm_payload_parse.c, doesHwSupportPpg), and refuses it elsewhere with the
/// NACK_GENERIC it also sends when the test fails, so the board says which a NACK is: the PPG's
/// fault, or a board without one. On a first-generation board, the report's pulse oximeter test
/// tests the same chip.
///
/// `hardware_internal` is the production configuration's (`ProductionConfigExtension`), None where
/// it holds none (13 bytes). None where the answer is not known: a production configuration
/// erased (major 0xFF) or blank (0), which the firmware takes for a board without the chip, and
/// so refuses the test whatever is fitted; or an SR68-8 without its internal version.
pub fn max86xxx_present(hardware: HardwareVersion, hardware_internal: Option<u16>) -> Option<bool> {
    let (id, rev) = (hardware.major, hardware.minor);
    if id == 0xFF || id == 0 {
        return None;
    }
    if !matches!(id, VERISENSE_DEV_BRD | VERISENSE_PPG | VERISENSE_PULSE_PLUS) {
        return Some(false);
    }
    if id == VERISENSE_PULSE_PLUS && rev == 8 {
        return hardware_internal.map(|internal| internal & 0x02 == 0);
    }
    Some(true)
}

/// The section headings (`MCU:`, ...), which carry nothing and end the lines under a test.
const SECTIONS: [&str; 9] = [
    "MCU:",
    "I/O status:",
    "TWIM1 (part 1):",
    "Shimmer model:",
    "Battery:",
    "TWIM1 (part2):",
    "TWIM0:",
    "SPIM2:",
    "SPIM3:",
];

/// The annotations a chip's FAIL carries (shimmer_test.h, SELF_TEST_STR_*).
const CHIP_FAILURES: [&str; 5] = [
    "Chip not detected",
    "Signal issue",
    "Temperature issue",
    "DRDY/INT issue",
    "Unknown",
];

/// The step WS_TEST_0009 failed at (the doc's §4).
const LIGHT_SENSOR_FAILURES: [&str; 4] = [
    "Chip not detected",
    "No reading",
    "R, G and B read 0",
    "DeInit failed",
];

struct Reader {
    report: FactoryTestReport,
    /// The test the lines under it are added to.
    open: Option<usize>,
    /// The LED tests so far: the firmware prints the status LED's first.
    leds: usize,
}

impl Reader {
    /// A line as it came, split where the firmware ran lines together.
    fn physical_line(&mut self, line: &str) {
        let mut rest = line;
        let mut lines = Vec::new();
        while let Some(at) = next_line_start(rest) {
            lines.push(&rest[..at]);
            rest = &rest[at..];
        }
        if !lines.is_empty() {
            self.report.split.push(line.to_string());
        }
        lines.push(rest);
        for l in lines {
            self.line(l);
        }
    }

    fn line(&mut self, line: &str) {
        let t = line.trim();
        // The NAND health test's progress dots, which keep the host from taking the report for
        // ended (FactoryTest_nandHealthProgress), and blank lines.
        if t.is_empty() || t.starts_with("NAND health:") || t.chars().all(|c| c == '.') {
            return;
        }
        let read = if let Some((id, rest)) = led_heading(t) {
            self.add_led_heading(id, rest);
            true
        } else if let Some((id, body)) = test_line(t) {
            self.add_test(id, body);
            true
        } else {
            self.envelope_line(t) || self.mcu_line(t) || self.line_under_test(t)
        };
        if !read {
            self.report.unread.push(line.trim_end().to_string());
        }
    }

    /// The banners, the firmware version, the temperatures the chips must read, the Overall
    /// Result line and the sections' headings.
    fn envelope_line(&mut self, t: &str) -> bool {
        if t.contains("TEST START") {
            self.report.started = true;
        } else if t.contains("TEST END") {
            self.report.complete = true;
        } else if let Some(v) = t.strip_prefix("Firmware version:") {
            self.report.firmware = firmware_version(v);
            return self.report.firmware.is_some();
        } else if let Some(v) = after(t, "Temperature pass range set to") {
            self.report.temperature_range_c = range(v);
            return true;
        } else if t.starts_with("Overall Result") {
            let (verdict, mask) = overall_result(t);
            if verdict == FactoryTestVerdict::None {
                return false;
            }
            self.report.verdict = verdict;
            self.report.failure_mask = mask;
        } else if !SECTIONS.contains(&t) {
            return false;
        }
        self.open = None;
        true
    }

    fn mcu_line(&mut self, t: &str) -> bool {
        let mcu = &mut self.report.mcu;
        let t = t.strip_prefix('-').map_or(t, str::trim_start);
        if let Some(v) = t.strip_prefix("MAC ID:") {
            mcu.mac_id = text(v).map(|m| m.to_ascii_uppercase());
        } else if let Some(v) = t.strip_prefix("Device ID:") {
            mcu.device_id = text(v);
        } else if let Some(v) = t.strip_prefix("Part:") {
            let (part, variant) = v.split_once(", Variant:").unwrap_or((v, ""));
            mcu.part = text(part);
            mcu.variant = text(variant);
        } else if let Some(v) = t.strip_prefix("Last reset:") {
            // `0x00 (power-on/brownout), boot count = 57`, or `0x05 RESETPIN SREQ, boot ...`.
            let (reset, count) = v.split_once(", boot count").unwrap_or((v, ""));
            let reset = reset.trim();
            let hex = reset.strip_prefix("0x").and_then(|r| r.get(..2));
            mcu.last_reset = hex.and_then(|h| u8::from_str_radix(h, 16).ok());
            let reasons = reset.get(4..).unwrap_or("").trim();
            mcu.last_reset_reasons = text(reasons.trim_start_matches('(').trim_end_matches(')'));
            mcu.boot_count = number(count.trim_start_matches([' ', '='])).map(|(n, _)| n as u32);
        } else {
            return false;
        }
        true
    }

    /// `LED test (WS_TEST_0019):`, which opens an LED test the lines after it walk through, or
    /// `LED test (WS_TEST_0020): Not applicable for this model`.
    fn add_led_heading(&mut self, id: u8, rest: &str) {
        let test = self.next_led();
        let (verdict, detail) = if rest.is_empty() {
            (Verdict::Info, Vec::new())
        } else {
            (verdict(rest), vec![rest.to_string()])
        };
        self.push(TestResult {
            id: Some(id),
            test: Some(test),
            verdict,
            values: Record::new(),
            detail,
        });
    }

    /// The first LED test is the status LED's; any after it, the battery LED's.
    fn next_led(&mut self) -> Test {
        self.leds += 1;
        if self.leds == 1 {
            Test::StatusLed
        } else {
            Test::BatteryLed
        }
    }

    fn add_test(&mut self, id: Option<u8>, body: &str) {
        let verdict = verdict(body);
        let test = match test_of(body) {
            Some(Words::Test(t)) => Some(t),
            Some(Words::Led) => Some(self.next_led()),
            Some(Words::SideLed(led)) => {
                // An LED's verdict after the walks completes the result its heading opened.
                let opened = self
                    .report
                    .tests
                    .iter()
                    .rposition(|r| r.test == Some(led) && r.verdict == Verdict::Info);
                if let Some(i) = opened {
                    let r = &mut self.report.tests[i];
                    r.verdict = verdict;
                    r.id = r.id.or(id);
                    r.detail.push(body.to_string());
                    self.open = Some(i);
                    return;
                }
                self.leds += 1;
                Some(led)
            }
            // A line cut before its words (the doc's §6) has only its number to go by.
            None if body.is_empty() => {
                let numbering = self.report.numbering().unwrap_or(Numbering::Current);
                id.and_then(|id| Test::numbered(id, numbering))
            }
            None => None,
        };
        self.push(TestResult {
            id,
            test,
            verdict,
            values: test.map_or_else(Record::new, |t| values(t, body)),
            detail: if body.is_empty() {
                Vec::new()
            } else {
                vec![body.to_string()]
            },
        });
    }

    fn push(&mut self, result: TestResult) {
        self.report.tests.push(result);
        self.open = Some(self.report.tests.len() - 1);
    }

    /// A line under a test: the production configuration under the Shimmer model, the flash's
    /// geometry, the NAND health test's counters, an LED's walk.
    fn line_under_test(&mut self, t: &str) -> bool {
        if self.model_line(t) {
            if let Some(i) = self.open {
                // The passkey's own line leaves nothing, even here.
                if !t.starts_with("Passkey:") {
                    self.report.tests[i].detail.push(t.to_string());
                }
            }
            return true;
        }
        let Some(open) = self.open.map(|i| &mut self.report.tests[i]) else {
            return false;
        };
        let mut v = Values::default();
        if let Some(x) = t.strip_prefix("Manufacturer =") {
            v.text("manufacturer", Some(x));
        } else if let Some(x) = t.strip_prefix("Model =") {
            v.text("model", Some(x));
        } else if t.starts_with("Size =") {
            v.number("size_mb", reading(t, "Size").map(|r| r.0));
        } else if let Some(x) = t.strip_prefix("Bad-block census =") {
            // `3 of 2048 (limit 40)`.
            v.number("bad_blocks", number(x).map(|r| r.0));
            v.number("total_blocks", after(x, "of").and_then(number).map(|r| r.0));
            v.number(
                "bad_block_limit",
                after(x, "limit").and_then(number).map(|r| r.0),
            );
        } else if let Some(x) = t.strip_prefix("Stress =") {
            // `16 blocks / 1024 page checks (0 sampled blocks skipped bad)`.
            v.number("stress_blocks", number(x).map(|r| r.0));
            v.number("page_checks", after(x, "/").and_then(number).map(|r| r.0));
            v.number(
                "blocks_skipped_bad",
                after(x, "(").and_then(number).map(|r| r.0),
            );
        } else if t.starts_with("Corrupt pages =") {
            // `Corrupt pages = 0, unstable pages = 0, erase/write fails = 0/0`.
            v.number("corrupt_pages", reading(t, "Corrupt pages").map(|r| r.0));
            v.number("unstable_pages", reading(t, "unstable pages").map(|r| r.0));
            let fails = reading(t, "erase/write fails");
            v.number("erase_fails", fails.map(|r| r.0));
            let write = fails.and_then(|(_, rest)| number(rest.strip_prefix('/')?));
            v.number("write_fails", write.map(|r| r.0));
        } else if t.starts_with("Read timing =") {
            // `Read timing = 32 MHz, RXDELAY 1`: the MISO sample delay the NAND was read with.
            v.number("read_timing_mhz", reading(t, "Read timing").map(|r| r.0));
            v.number(
                "rx_delay",
                after(t, "RXDELAY").and_then(number).map(|r| r.0),
            );
        } else if let Some(step) = t.strip_prefix('-').filter(|s| s.contains("LED")) {
            if !matches!(open.test, Some(Test::StatusLed | Test::BatteryLed)) {
                return false;
            }
            open.detail.push(step.trim().to_string());
            return true;
        } else {
            return false;
        }
        open.values.extend(v.0);
        open.detail.push(t.to_string());
        true
    }

    /// The production configuration's lines, into `model`.
    fn model_line(&mut self, t: &str) -> bool {
        let model = Model::default;
        if let Some(v) = t.strip_prefix("Name:") {
            let m = self.report.model.get_or_insert_with(model);
            // `Verisense Pulse+ (SR68-9-0)`.
            let v = v.trim();
            let sr = v
                .rsplit_once(" (SR")
                .and_then(|(name, sr)| Some((name, sr_number(sr.strip_suffix(')')?)?)));
            match sr {
                Some((name, (major, minor, internal))) => {
                    m.name = text(name);
                    m.hardware = Some(HardwareVersion {
                        major: correct_hw_version(major),
                        minor,
                    });
                    m.hardware_internal = Some(internal);
                }
                None => m.name = text(v),
            }
        } else if let Some(v) = t.strip_prefix("Manufacturing Order|MAC:") {
            let m = self.report.model.get_or_insert_with(model);
            let (order, mac) = v.split_once('|').unwrap_or((v, ""));
            m.manufacturing_order_number = text(order).map(|o| o.to_ascii_uppercase());
            m.mac_id_short = text(mac).map(|m| m.to_ascii_uppercase());
        } else if let Some(v) = t.strip_prefix("Advertising Prefix:") {
            self.report
                .model
                .get_or_insert_with(model)
                .advertising_prefix = text(v);
        } else if let Some(v) = t.strip_prefix("Passkey ID:") {
            let m = self.report.model.get_or_insert_with(model);
            // `00 (No Passkey)`, `0xFFFF (Clinical Trial Passkey)`.
            let (id, kind) = v.split_once('(').unwrap_or((v, ""));
            m.passkey_id = text(id);
            m.passkey_kind = text(kind.trim().trim_end_matches(')'));
        } else if !t.starts_with("Passkey:") {
            return false;
        }
        true
    }
}

/// What a test line's words name.
enum Words {
    Test(Test),
    /// An LED's test with no side named: the next in the firmware's order.
    Led,
    /// The left or right LED's verdict.
    SideLed(Test),
}

/// The test a line names, by the words the firmware prints for it.
fn test_of(body: &str) -> Option<Words> {
    let has = |words: &[&str]| words.iter().any(|w| body.contains(w));
    let test = if has(&["VCore"]) {
        Test::Vcore
    } else if has(&["Temperature ="]) {
        Test::McuTemperature
    } else if has(&["LF crystal"]) {
        Test::LfCrystal
    } else if has(&["USB"]) {
        Test::UsbPowerGood
    } else if has(&["EEPROM"]) {
        Test::Eeprom
    } else if has(&["production config"]) || body == "PASS" || body == "FAIL" {
        // The model test's PASS carries no other words.
        Test::ShimmerModel
    } else if has(&["VBatt"]) {
        Test::BatteryVoltage
    } else if has(&["Charger", "charger"]) {
        Test::BatteryCharger
    } else if has(&["VD6283", "Light sensor"]) {
        Test::LightSensor
    } else if has(&["MLX906", "Thermal sensor"]) {
        Test::ThermalSensor
    } else if has(&["MAX32674", "Algorithm hub"]) {
        Test::AlgorithmHub
    } else if has(&["MAX86", "Pulse oximeter"]) {
        Test::PulseOximeter
    } else if has(&["LIS2DW12"]) {
        Test::Accelerometer
    } else if has(&["LSM6DS"]) {
        Test::Imu
    } else if has(&["LIS2MDL"]) {
        Test::Magnetometer
    } else if has(&["NAND health"]) {
        Test::NandHealth
    } else if has(&["Main flash test", "flash device ID"]) {
        Test::LongTermFlash
    } else if has(&["STF1"]) {
        Test::ShortTermFlash1
    } else if has(&["STF2"]) {
        Test::ShortTermFlash2
    } else if has(&["Bootloader"]) {
        Test::Bootloader
    } else if has(&["left LED"]) {
        return Some(Words::SideLed(Test::StatusLed));
    } else if has(&["right LED"]) {
        return Some(Words::SideLed(Test::BatteryLed));
    } else if has(&["LED"]) {
        return Some(Words::Led);
    } else {
        return None;
    };
    Some(Words::Test(test))
}

/// The verdict a line's text starts with.
fn verdict(body: &str) -> Verdict {
    let word = |w: &str| {
        body.strip_prefix(w)
            .is_some_and(|r| !r.starts_with(|c: char| c.is_ascii_alphanumeric()))
    };
    if word("PASS") {
        Verdict::Pass
    } else if word("FAIL") {
        Verdict::Fail
    } else if word("WARNING") {
        Verdict::Warning
    } else if body.contains("not applicable") || body.contains("Not applicable") {
        Verdict::NotApplicable
    } else if body.is_empty() {
        Verdict::Missing
    } else {
        Verdict::Info
    }
}

/// What a test's line gives, as hal_factoryTest.c prints each.
fn values(test: Test, body: &str) -> Record {
    let mut v = Values::default();
    match test {
        Test::Vcore => {
            // `VCore = 1819mV (1750-1850mV)`.
            if let Some((mv, rest)) = reading(body, "VCore") {
                v.number("vcore_mv", Some(mv));
                v.limits_mv(rest);
            }
        }
        Test::McuTemperature => {
            v.number("temperature_c", reading(body, "Temperature").map(|r| r.0))
        }
        Test::LfCrystal => {
            // `LF crystal error = +42.1 ppm (+3.6 s/day) - expected for this HW rev (warn limit
            // +/-100.0 ppm, LFCLK src=Xtal)`, or `LF crystal error not measurable (RTC off, ...)`.
            if let Some((ppm, rest)) = reading(body, "crystal error") {
                v.number("error_ppm", Some(ppm));
                let drift = after(rest, "(").and_then(number);
                let drift = drift.filter(|(_, unit)| unit.trim_start().starts_with("s/day"));
                v.number("drift_s_per_day", drift.map(|r| r.0));
            }
            v.number(
                "limit_ppm",
                after(body, "+/-").and_then(number).map(|r| r.0),
            );
            v.text(
                "lfclk_source",
                after(body, "LFCLK src=").map(|r| until(r, &[')', ','])),
            );
            v.text(
                "not_measurable",
                after(body, "not measurable (").map(|r| until(r, &[','])),
            );
        }
        Test::UsbPowerGood => {
            let good = after(body, "USB power good:").map(str::trim_start);
            v.flag("usb_power_good", good.and_then(yes_no));
        }
        Test::BatteryVoltage => {
            // `VBatt = 4115mV (3700-4400mV), 85%`, the charge printed unless it is charging.
            if let Some((mv, rest)) = reading(body, "VBatt") {
                v.number("vbatt_mv", Some(mv));
                v.limits_mv(rest);
                v.number(
                    "percentage",
                    after(rest, ")").and_then(|r| number_before(r, "%")),
                );
            }
        }
        Test::BatteryCharger => v.text("charger_status", after(body, "Charger status:")),
        Test::LightSensor => {
            // `VD6283TX Light sensor (350.0 Lux, CCT: 3933 K) (Flicker: 100.0 Hz, 12% mod)`, or a
            // step failed: ` - No reading`; the flicker link's part in builds that have it.
            v.number("lux", number_before(body, " Lux"));
            v.number("cct_k", reading(body, "CCT").map(|r| r.0));
            v.text("fail_reason", annotation(body, &LIGHT_SENSOR_FAILURES));
            if let Some(f) = after(body, "(Flicker:").map(str::trim_start) {
                let hz = number(f).filter(|(_, unit)| unit.trim_start().starts_with("Hz"));
                if let Some((hz, rest)) = hz {
                    v.text("flicker", Some("detected"));
                    v.number("flicker_hz", Some(hz));
                    v.number("flicker_modulation_pct", number_before(rest, "% mod"));
                } else if f.starts_with("link OK") {
                    v.text("flicker", Some("none detected"));
                } else if f.contains("no signal") {
                    v.text("flicker", Some("no signal"));
                } else if f.contains("no capture") {
                    v.text("flicker", Some("no capture"));
                }
            }
        }
        Test::ThermalSensor => {
            // `MLX90640 Thermal sensor (Ambient = 26° C, Object = 26° C)`.
            v.number("ambient_c", reading(body, "Ambient").map(|r| r.0));
            v.number("object_c", reading(body, "Object").map(|r| r.0));
        }
        Test::AlgorithmHub => {
            // `MAX32674C Algorithm hub detected (v50.4.4)`.
            v.text("hub_firmware", after(body, "(v").map(|r| until(r, &[')'])));
        }
        Test::PulseOximeter | Test::Accelerometer | Test::Imu | Test::Magnetometer => {
            // `LSM6DSV (25° C)`, `LSM6DSV - Temperature issue (45° C)`, `LIS2DW12 Accelerometer -
            // Chip not detected` (FactoryTest_printChipTestResult).
            v.text("fail_reason", annotation(body, &CHIP_FAILURES));
            v.number("temperature_c", temperature(body));
        }
        Test::Bootloader => {
            // `Bootloader v3 (0x000F0000, settings v3)`, and ` - settings mismatch` where the
            // settings page disagrees with the bootloader fitted.
            if let Some(b) = after(body, "Bootloader ") {
                v.text("bootloader", Some(until(b, &[' '])));
                let address = after(b, "(0x").map(|r| until(r, &[',', ')']));
                let address = address.and_then(|a| u32::from_str_radix(a, 16).ok());
                v.number("address", address.map(f64::from));
                v.text("settings", after(b, "settings ").map(|r| until(r, &[')'])));
                v.flag("settings_mismatch", Some(b.contains("settings mismatch")));
            }
        }
        Test::Eeprom
        | Test::ShimmerModel
        | Test::LongTermFlash
        | Test::ShortTermFlash1
        | Test::ShortTermFlash2
        | Test::StatusLed
        | Test::BatteryLed
        | Test::NandHealth => {}
    }
    v.0
}

/// A record as it is built.
#[derive(Default)]
struct Values(Record);

impl Values {
    fn number(&mut self, key: &'static str, value: Option<f64>) {
        if let Some(v) = value {
            self.0.push((key, Value::Number(v)));
        }
    }

    fn flag(&mut self, key: &'static str, value: Option<bool>) {
        self.number(key, value.map(|v| if v { 1.0 } else { 0.0 }));
    }

    fn text(&mut self, key: &'static str, value: Option<&str>) {
        if let Some(v) = value.and_then(text) {
            self.0.push((key, Value::Text(v)));
        }
    }

    /// The limits in brackets after a reading in mV: `(1750-1850mV)`.
    fn limits_mv(&mut self, rest: &str) {
        let limits = after(rest, "(").and_then(range);
        self.number("limit_low_mv", limits.map(|l| l.0));
        self.number("limit_high_mv", limits.map(|l| l.1));
    }
}

/// Text trimmed, None where nothing is left.
fn text(s: &str) -> Option<String> {
    Some(s.trim()).filter(|s| !s.is_empty()).map(str::to_string)
}

/// What follows the first `key` in `s`.
fn after<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    s.find(key).map(|i| &s[i + key.len()..])
}

/// `s` up to the first of `ends`.
fn until<'a>(s: &'a str, ends: &[char]) -> &'a str {
    &s[..s.find(|c| ends.contains(&c)).unwrap_or(s.len())]
}

/// A number at the start of `s`, past its spaces: a sign, digits and a fraction; and what follows.
fn number(s: &str) -> Option<(f64, &str)> {
    let s = s.trim_start();
    let b = s.as_bytes();
    let mut end = usize::from(matches!(b.first(), Some(b'+' | b'-')));
    let digits = end;
    while b.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    if end == digits {
        return None;
    }
    if b.get(end) == Some(&b'.') && b.get(end + 1).is_some_and(u8::is_ascii_digit) {
        end += 1;
        while b.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
    }
    Some((s[..end].parse().ok()?, &s[end..]))
}

/// The number after `key` and the `=` or `:` between them, as `VCore = 1819mV` and `CCT: 3933 K`
/// print one; and what follows it.
fn reading<'a>(s: &'a str, key: &str) -> Option<(f64, &'a str)> {
    number(after(s, key)?.trim_start_matches([' ', '=', ':']))
}

/// The number just before `unit`: `350.0 Lux`, `12% mod`.
fn number_before(s: &str, unit: &str) -> Option<f64> {
    let head = s[..s.find(unit)?].trim_end();
    let start = head
        .char_indices()
        .rev()
        .take_while(|&(_, c)| c.is_ascii_digit() || c == '.')
        .last()?
        .0;
    head[start..].parse().ok()
}

/// `low-high`, as `1750-1850mV` and `10-40° C` print a range.
fn range(s: &str) -> Option<(f64, f64)> {
    let (low, rest) = number(s)?;
    let (high, _) = number(rest.trim_start().strip_prefix('-')?)?;
    Some((low, high))
}

/// The temperature in brackets a chip's line ends with, `(25° C)`, its degree sign as it came or
/// gone.
fn temperature(body: &str) -> Option<f64> {
    body.match_indices('(').find_map(|(i, _)| {
        let inner = &body[i + 1..];
        let (t, unit) = number(&inner[..inner.find(')')?])?;
        let sign = unit.trim().strip_suffix('C')?;
        sign.chars()
            .all(|c| c.is_whitespace() || !c.is_ascii())
            .then_some(t)
    })
}

/// Which of `reasons` follows a ` - ` in the line.
fn annotation(body: &str, reasons: &[&'static str]) -> Option<&'static str> {
    body.match_indices(" - ")
        .find_map(|(i, _)| reasons.iter().find(|r| body[i + 3..].starts_with(**r)))
        .copied()
}

fn yes_no(s: &str) -> Option<bool> {
    if s.starts_with("Yes") {
        Some(true)
    } else if s.starts_with("No") {
        Some(false)
    } else {
        None
    }
}

/// Four digits, a test's number.
fn four_digits(s: &str) -> Option<u8> {
    let d = s.get(..4)?;
    if d.bytes().all(|b| b.is_ascii_digit()) {
        d.parse().ok()
    } else {
        None
    }
}

/// A test line, `- WS_TEST_0007 - FAIL: VBatt = ...` (FactoryTest_printTestId, then the test's
/// own): its number and the text after it.
fn test_line(t: &str) -> Option<(Option<u8>, &str)> {
    let rest = t.strip_prefix('-').unwrap_or(t).trim_start();
    let rest = rest.strip_prefix("WS_TEST_")?;
    let (id, rest) = match rest.strip_prefix("UNKNOWN") {
        Some(rest) => (None, rest),
        None => (Some(four_digits(rest)?), &rest[4..]),
    };
    let rest = rest.trim_start();
    Some((id, rest.strip_prefix('-').unwrap_or(rest).trim()))
}

/// An LED test's heading, `LED test (WS_TEST_0019):`: its number and the text after it.
fn led_heading(t: &str) -> Option<(u8, &str)> {
    let rest = t.strip_prefix("LED test (WS_TEST_")?;
    let id = four_digits(rest)?;
    Some((id, rest[4..].strip_prefix("):")?.trim()))
}

/// Whether a line starts here: a test line, an LED test's heading, a section's heading, the
/// Overall Result line or a banner.
fn starts_line(s: &str) -> bool {
    let test = s
        .strip_prefix(" - WS_TEST_")
        .filter(|r| four_digits(r).is_some())
        .is_some_and(|r| r[4..].starts_with(" -"));
    test || led_heading(s).is_some()
        || SECTIONS.iter().any(|h| s.starts_with(h))
        || s.starts_with("Overall Result")
        || s.starts_with("//*")
}

/// Where another line starts inside this one, after text of its own.
fn next_line_start(line: &str) -> Option<usize> {
    line.char_indices()
        .skip(1)
        .map(|(i, _)| i)
        .find(|&i| !line[..i].trim().is_empty() && starts_line(&line[i..]))
}

/// `v2.01.003`.
fn firmware_version(s: &str) -> Option<FirmwareVersion> {
    let s = s.trim();
    let mut parts = s.strip_prefix('v').unwrap_or(s).split('.');
    let version = FirmwareVersion {
        major: parts.next()?.parse().ok()?,
        minor: parts.next()?.parse().ok()?,
        internal: parts.next()?.parse().ok()?,
    };
    parts.next().is_none().then_some(version)
}

/// `68-9-0`: the board's SR number, revision and internal revision.
fn sr_number(s: &str) -> Option<(u8, u8, u16)> {
    let mut parts = s.split('-');
    let sr = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    parts.next().is_none().then_some(sr)
}
