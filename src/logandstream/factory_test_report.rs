//! The Shimmer3 and Shimmer3R factory test report read line by line: the text the firmware prints
//! for its factory self-test in (the report `factory_test` cuts from the link, whole or cut
//! short); which board printed it, each test's number, which test it is, its verdict, values and
//! text, the MCU's and the Shimmer model's information, and the overall result with its mask out.
//!
//! The firmware prints the report as plain text, a write at a time: log-and-stream-common
//! `Test/shimmer_test.c` (ShimFactoryTest_run: the banners, the firmware version, the Overall
//! Result line) and each platform's `hal_FactoryTest.c` (hal_run_factory_test: sections such as
//! `MCU:` and `SPI1:`, their test lines and the lines under them). A Shimmer3R numbers its tests
//! (` - S3R_TEST_0007 - PASS: VRef = 3002mV (2920-3080mV)`) and sets bit n - 1 of the Overall
//! Result line's mask when test n fails (`hal_FactoryTest.h`); a Shimmer3 numbers none (` - PASS:
//! CAT24C16`) and sets no bit, so its overall result is PASS whatever its lines say. The LED states
//! walk (`Test/shimmer_test_leds_states.c`) is the same on both, and has neither numbers nor
//! verdicts.
//!
//! The rules the reader reads by, the same for every host:
//! - Which board printed a report is known by what it printed (`board`): a Shimmer3R by its
//!   numbers, a Shimmer3 by its headings or its LED states walk, which a Shimmer3R prints the same.
//!   A Verisense report is known by its own numbers, for `verisense::factory_test_report`.
//! - A test is known by its words, tried in `Test`'s order, the first a line carries naming it; a
//!   Shimmer3R line without words of its own (the microphone's ` - S3R_TEST_0026 - PASS`) is known
//!   by its number. The model's are tried first: its line names the board, and a board's name can
//!   carry another test's words (` - S3R_TEST_0003 - PASS: Shimmer3 GSR+ (SR48-8-1)`).
//! - The lines of one test are one result, its verdict the worst of theirs: an ExG chip a line,
//!   the LED walk's steps, a Shimmer3's two SD card lines.
//! - A line with no number is a test where its words name one or it starts with its verdict,
//!   unless it is indented by two or more; a line indented under a test is the test's text.
//! - The Overall Result line is read as `factory_test::overall_result` reads it, as the firmware
//!   prints it. The mask is kept as printed, and read for what the firmware meant: a Shimmer3R
//!   whose SD card fails its read and write adds 0x40 to the mask before it sets the SD test's bit
//!   (`sd_card_test`, from LogAndStream v1.00.019), so a bit no test failed is set and the bits
//!   from 0x40 up carry (`failure_mask_meant`). The meant mask's bits are named through the numbers
//!   the report printed; where it printed none, by the order the tests were printed in; and a
//!   number it did not print, by the Shimmer3R's numbering.
//! - A line that ran into the one before it, the firmware's write having lost its CRLF, is split
//!   wherever another line's start appears in it, and kept whole in `split`.
//! - The degree sign is read however the host decoded it (`°`, `Â°` or U+FFFD), and `degC`.
//! - Nothing is refused: a line no rule reads is kept in `unread` as it came, and a test the
//!   reader does not know is kept with its number, verdict and text, and the `name = number` pairs
//!   it prints.

use crate::common::factory_test::{overall_result, FactoryTestVerdict};
use crate::common::record::{Record, Value};

/// Which board printed a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Board {
    /// It numbers its tests, S3R_TEST_00nn.
    Shimmer3R,
    /// It numbers none: known by its headings below its `TEST START` banner, or by the LED states
    /// walk, which a Shimmer3R prints the same.
    Shimmer3,
    /// A Verisense, which numbers its tests WS_TEST_00nn: `verisense::factory_test_report` reads
    /// its report.
    Verisense,
}

/// Which board printed `text`, by what it printed; None for text that is no factory test report.
pub fn board(text: &str) -> Option<Board> {
    let lines = || text.split(['\r', '\n']).map(str::trim);
    if numbered(text, "WS_TEST_") {
        Some(Board::Verisense)
    } else if numbered(text, "S3R_TEST_") {
        Some(Board::Shimmer3R)
    } else if lines().any(|l| strip_prefix_ci(l, LED_STATES).is_some_and(word_ends))
        || (text.contains("TEST START") && lines().any(shimmer3_heading))
    {
        Some(Board::Shimmer3)
    } else {
        None
    }
}

/// The tests of both boards, in the order their words are tried; `number` gives the Shimmer3R's
/// numbers, as `hal_FactoryTest.h` gives them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Test {
    /// The Shimmer model: the daughter card's ID is set. Its line is the board's name, which can
    /// carry another test's words (`Shimmer3 GSR+`), so its words are tried first.
    Model,
    /// The 32.768 kHz LSE crystal's frequency error, against the 16 MHz HSE.
    LseCrystal,
    /// The MCU's reference voltage.
    Vref,
    Vcore,
    /// The battery's voltage at the MCU's pin.
    VbattPin,
    BatteryVoltage,
    McuTemperature,
    /// The battery charger chip's status.
    Charger,
    /// The SD card: detected, then written and read back.
    SdCard,
    /// The Bluetooth module's firmware version.
    Bluetooth,
    Ads7028,
    Lsm6dsv,
    /// The pressure sensor, a BMP390 or, from the boards' .2 revision, a BMP581.
    Bmp390,
    Adxl371,
    Lis3mdl,
    Lis2dw12,
    /// The ExG chips, a line each.
    Ads1292r,
    Lis2mdl,
    /// The Shimmer3's LSM303, found on its bus and not self-tested.
    Lsm303,
    /// The Shimmer3's gyroscope, an MPU9x50 or an ICM20948, found on its bus and not self-tested.
    Mpu9x50,
    /// The Shimmer3's pressure sensor, a BMP180 or a BMP280, found on its bus and not self-tested.
    Bmpx80,
    /// The CAT24C16 EEPROM on I2C1.
    Eeprom,
    /// I2C4: the expansion board's EEPROM, or the GSR test rig.
    I2c4,
    GsrSignal,
    Microphone,
    /// The LED walk, for the operator to judge: S3R_TEST_0027 in its heading, and no bit in the
    /// mask.
    Led,
    /// The LED states walk.
    LedStates,
}

impl Test {
    pub const ALL: [Test; 27] = [
        Test::Model,
        Test::LseCrystal,
        Test::Vref,
        Test::Vcore,
        Test::VbattPin,
        Test::BatteryVoltage,
        Test::McuTemperature,
        Test::Charger,
        Test::SdCard,
        Test::Bluetooth,
        Test::Ads7028,
        Test::Lsm6dsv,
        Test::Bmp390,
        Test::Adxl371,
        Test::Lis3mdl,
        Test::Lis2dw12,
        Test::Ads1292r,
        Test::Lis2mdl,
        Test::Lsm303,
        Test::Mpu9x50,
        Test::Bmpx80,
        Test::Eeprom,
        Test::I2c4,
        Test::GsrSignal,
        Test::Microphone,
        Test::Led,
        Test::LedStates,
    ];

    /// Its number on a Shimmer3R, S3R_TEST_00nn: bit n - 1 of the mask. None for a test with no
    /// bit: the Shimmer3's own, and the LED walks.
    pub fn number(self) -> Option<u16> {
        Some(match self {
            Test::Model => 3,
            Test::Vref => 7,
            Test::Vcore => 8,
            Test::VbattPin => 9,
            Test::McuTemperature => 10,
            Test::BatteryVoltage => 11,
            Test::Charger => 12,
            Test::SdCard => 13,
            Test::Bluetooth => 14,
            Test::Ads7028 => 15,
            Test::Lsm6dsv => 16,
            Test::Bmp390 => 17,
            Test::Adxl371 => 18,
            Test::Lis3mdl => 19,
            Test::Lis2dw12 => 20,
            Test::Ads1292r => 21,
            Test::Lis2mdl => 22,
            Test::Eeprom => 23,
            Test::I2c4 => 24,
            Test::GsrSignal => 25,
            Test::Microphone => 26,
            Test::LseCrystal => 28,
            Test::Lsm303 | Test::Mpu9x50 | Test::Bmpx80 | Test::Led | Test::LedStates => {
                return None
            }
        })
    }

    /// The test a Shimmer3R numbers `number`.
    pub fn numbered(number: u16) -> Option<Test> {
        Test::ALL.into_iter().find(|t| t.number() == Some(number))
    }
}

/// A test line's verdict: the word its text starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Fail,
    /// Neither, its bit clear: no GSR test rig where one was expected, a Shimmer3 without its
    /// LSM303.
    Warning,
    /// `not applicable for this model`: the board has no such part.
    NotApplicable,
    /// A line that reports and does not judge: a chip found and not self-tested, the LED walks.
    Info,
    /// The line ends before its verdict, as a report cut short there does.
    Missing,
}

impl Verdict {
    /// Which of a test's lines gives the test its verdict: the higher.
    fn weight(self) -> u8 {
        match self {
            Verdict::Fail => 5,
            Verdict::Warning => 4,
            Verdict::Pass => 3,
            Verdict::NotApplicable => 2,
            Verdict::Info => 1,
            Verdict::Missing => 0,
        }
    }
}

/// One test as the report printed it.
#[derive(Debug, Clone, PartialEq)]
pub struct TestResult {
    /// The number printed, S3R_TEST_00nn; None where the line printed none, as a Shimmer3's do.
    pub id: Option<u16>,
    /// The test, known by its words, or on a Shimmer3R by its number where its words name none;
    /// None for one the reader does not know.
    pub test: Option<Test>,
    pub verdict: Verdict,
    /// What its lines give, as named numbers and text, `fields`' shape; a value the lines do not
    /// print is left out.
    pub values: Record,
    /// For a test the reader does not know: each `name = number` its lines print, the name in
    /// lower case with `_` for each run of other characters (`Foo = 12` is `foo`, 12).
    pub printed_values: Vec<(String, f64)>,
    /// Its text: the line after its number, then each line printed under it, trimmed.
    pub detail: Vec<String>,
}

impl TestResult {
    /// The value named `name`, where the lines gave it.
    pub fn value(&self, name: &str) -> Option<&Value> {
        value(&self.values, name)
    }
}

/// The MCU's lines, and the Bluetooth module's MAC printed under `BT Module:`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mcu {
    /// 12 hex digits, in capitals.
    pub mac_id: Option<String>,
    /// A Shimmer3R's: its STM32's device and revision IDs, and its 96-bit unique ID in hex.
    pub device_id: Option<String>,
    pub revision_id: Option<String>,
    pub unique_id: Option<String>,
    /// A Shimmer3's: why its MSP430 last reset, in words (`Brownout (BOR) (highest priority)`).
    pub last_reset_reason: Option<String>,
    /// A Shimmer3R's: the LSE drive level its boot settled on (`MEDIUMLOW`), or `NONE`.
    pub lse_drive: Option<String>,
    /// A Shimmer3's, from LogAndStream v1.01.007: the deepest its stack has gone since boot, and
    /// its size, in bytes (`Stack high-water = 312 of 1024 bytes`, ` (FULL)` after it where the
    /// one reached the other).
    pub stack_high_water: Option<u32>,
    pub stack_size: Option<u32>,
    pub io: Io,
}

/// The `I/O status:` lines; a Shimmer3 prints no USB line.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Io {
    pub docked: Option<bool>,
    pub bt_connected: Option<bool>,
    pub button_pressed: Option<bool>,
    pub usb_connected: Option<bool>,
}

/// The daughter card the Shimmer model test names.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    /// As printed (`Shimmer3 IMU`); None where the test failed, `not set`.
    pub name: Option<String>,
    /// As printed: `SR31-6-0`.
    pub sr_revision: Option<String>,
}

/// A report, read.
#[derive(Debug, Clone, PartialEq)]
pub struct FactoryTestReport {
    /// The `TEST START` banner came.
    pub started: bool,
    /// The `TEST END` banner came: the report is whole.
    pub complete: bool,
    pub board: Option<Board>,
    /// From its `Firmware version: v1.01.012` line, without the v.
    pub firmware: Option<String>,
    /// A Shimmer3R's: the date and the UTC time it printed the report, `2026-09-03` and
    /// `14:22:07`.
    pub date: Option<String>,
    pub time_utc: Option<String>,
    /// The temperatures the chips must read, from `INFO: Temperature pass range set to 10-40 degC`.
    pub temperature_range_c: Option<(f64, f64)>,
    pub mcu: Mcu,
    /// None until a Shimmer model test is printed.
    pub model: Option<Model>,
    /// What the lines under a section give outside its tests: the charging status the firmware
    /// determined (`charging_status`), the SD card's manufacturer, size in GB and date
    /// (`sd_manufacturer`, `sd_size_gb`, `sd_manufacture_date`; no manufacturer where the firmware
    /// does not know the card's), the card model the firmware's table matched its CID to
    /// (`sd_model_recognised`, 1 or 0 for `not recognised`, and `sd_model`), its CID
    /// (`sd_cid_available`, 0 where it printed `unavailable`; `sd_mid` and `sd_psn` as numbers,
    /// `sd_oid`, `sd_pnm` and `sd_prv` as printed, and `sd_size_gb`), the Bluetooth module's
    /// version as the module gave it
    /// (`bt_module_version`: a CYW20820's on a Shimmer3R; an RN4678's, RN42's or RN41's on a
    /// Shimmer3, an RN41's or RN42's two lines joined) and a Shimmer3's Bluetooth fault counts (`bt_data_rate_test_blockages`, `bt_disconnects_while_streaming`,
    /// `bt_rts_lockups`, `bt_unsolicited_reboots`). All but the charging status are given to the
    /// test they are printed under too, where one is open.
    pub values: Record,
    /// In the order printed, a test printed again merged into its first.
    pub tests: Vec<TestResult>,
    /// The `Overall Result` line's verdict and mask, read as `factory_test::overall_result` reads
    /// them: None and 0 without the line, as the LED suites and a report cut short have none.
    pub verdict: FactoryTestVerdict,
    pub failure_mask: u32,
    /// The mask the firmware meant, a bit for each test that failed: `failure_mask` with what a
    /// Shimmer3R's SD card test adds to it taken out. Where its read and write failed, the firmware
    /// adds 0x40 to the mask (`testResult += ShimSd_test1() << 6`, ShimSd_test1 giving its 1-bit
    /// sdBadFile), which sets S3R_TEST_0007's bit where it was clear, or carries through the set
    /// bits from 0x40 up (tests 7 to 12) into the first clear one; then it sets S3R_TEST_0013's.
    /// Taken out where the report printed that failure and the mask less 0x40 agrees with the
    /// verdicts it printed for tests 7 to 12, and the report says its firmware adds it: a firmware
    /// version line (from v1.01.006), or verdicts the mask as printed disagrees with (firmware
    /// before v1.00.019 added nothing). Otherwise `failure_mask`.
    pub failure_mask_meant: u32,
    /// The meant mask's bits, each as its number (bit n - 1 is n) and the test it names: the test the
    /// report printed with that number; where the report printed no numbers at all, the nth test
    /// printed; otherwise, on a Shimmer3R, the test it numbers n. None where none is named. A bit
    /// the firmware's own sum sets for another test's failure (`factory_test::FactoryTestReport`'s
    /// `failure_mask`) names its own test all the same.
    pub failed: Vec<(u16, Option<Test>)>,
    /// The mask's bits were read by the order the tests were printed in, the report having printed
    /// no numbers (a Shimmer3's, whose firmware sets no bit).
    pub failed_by_print_order: bool,
    /// The lines no rule reads, as they came.
    pub unread: Vec<String>,
    /// The lines that ran together, as they came, each read as the lines it holds.
    pub split: Vec<String>,
}

impl FactoryTestReport {
    /// Reads a report, or as much of one as the text holds; nothing is refused.
    pub fn parse(text: &str) -> FactoryTestReport {
        let board = board(text);
        let text = text.replace("Â°", "°").replace('\u{FFFD}', "°");
        let mut reader = Reader {
            report: FactoryTestReport {
                started: false,
                complete: false,
                board,
                firmware: None,
                date: None,
                time_utc: None,
                temperature_range_c: None,
                mcu: Mcu::default(),
                model: None,
                values: Record::new(),
                tests: Vec::new(),
                verdict: FactoryTestVerdict::None,
                failure_mask: 0,
                failure_mask_meant: 0,
                failed: Vec::new(),
                failed_by_print_order: false,
                unread: Vec::new(),
                split: Vec::new(),
            },
            open: None,
            numbers: Vec::new(),
            unnumbered: Vec::new(),
            after_version: false,
        };
        for line in text.split(['\r', '\n']) {
            reader.physical_line(line);
        }
        reader.finish()
    }

    /// The result of `test`, where the report printed it.
    pub fn test(&self, test: Test) -> Option<&TestResult> {
        self.tests.iter().find(|t| t.test == Some(test))
    }

    /// The value named `name` of those the lines outside the tests give.
    pub fn value(&self, name: &str) -> Option<&Value> {
        value(&self.values, name)
    }
}

// --- As named fields, for the C ABI -------------------------------------------------------------
//
// The C ABI gives a report as records of named fields, as it gives a Verisense payload
// (`verisense::fields`): a number or text each, an enum as text, its name in capitals, and a value
// the report did not print left out. The names are the same in every binding.

impl Board {
    /// As the C ABI names it: `SHIMMER3R`, `SHIMMER3`, `VERISENSE`.
    pub fn name(self) -> &'static str {
        match self {
            Board::Shimmer3R => "SHIMMER3R",
            Board::Shimmer3 => "SHIMMER3",
            Board::Verisense => "VERISENSE",
        }
    }
}

impl Test {
    /// As the C ABI names it: `MODEL`, `LSE_CRYSTAL`, ... `LED_STATES`.
    pub fn name(self) -> &'static str {
        match self {
            Test::Model => "MODEL",
            Test::LseCrystal => "LSE_CRYSTAL",
            Test::Vref => "VREF",
            Test::Vcore => "VCORE",
            Test::VbattPin => "VBATT_PIN",
            Test::BatteryVoltage => "BATTERY_VOLTAGE",
            Test::McuTemperature => "MCU_TEMPERATURE",
            Test::Charger => "CHARGER",
            Test::SdCard => "SD_CARD",
            Test::Bluetooth => "BLUETOOTH",
            Test::Ads7028 => "ADS7028",
            Test::Lsm6dsv => "LSM6DSV",
            Test::Bmp390 => "BMP390",
            Test::Adxl371 => "ADXL371",
            Test::Lis3mdl => "LIS3MDL",
            Test::Lis2dw12 => "LIS2DW12",
            Test::Ads1292r => "ADS1292R",
            Test::Lis2mdl => "LIS2MDL",
            Test::Lsm303 => "LSM303",
            Test::Mpu9x50 => "MPU9X50",
            Test::Bmpx80 => "BMPX80",
            Test::Eeprom => "EEPROM",
            Test::I2c4 => "I2C4",
            Test::GsrSignal => "GSR_SIGNAL",
            Test::Microphone => "MICROPHONE",
            Test::Led => "LED",
            Test::LedStates => "LED_STATES",
        }
    }
}

impl Verdict {
    /// As the C ABI names it: `PASS`, `FAIL`, `WARNING`, `NOT_APPLICABLE`, `INFO`, `MISSING`.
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
    /// The test as the C ABI gives it, in this order: `number` (where printed), `test` (where
    /// known), `verdict`, `detail` (its lines, an LF between each two), then its values, then for a
    /// test the reader does not know each `name = number` it printed as `printed_<name>`.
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
        fields.extend(
            self.printed_values
                .iter()
                .map(|(k, v)| (format!("printed_{}", k), Value::Number(*v))),
        );
        fields
    }
}

impl FactoryTestReport {
    /// The report as the C ABI gives it, in this order, each left out where the report did not
    /// print it: `started` and `complete` (1 or 0), `board`, `firmware`, `date`, `time_utc`,
    /// `temperature_low_c` and `temperature_high_c`; the model, `model_name` and
    /// `model_sr_revision`; the MCU's lines, `mac_id`, `device_id`, `revision_id`, `unique_id`,
    /// `last_reset_reason`, `lse_drive`, `stack_high_water` and `stack_size`, and its I/O status,
    /// `docked`, `bt_connected`, `button_pressed` and `usb_connected` (1 or 0); the Overall Result
    /// line's `verdict` (`PASS` or `FAIL`), then always `failure_mask`, `failure_mask_meant` and
    /// `failed_by_print_order` (1 or 0); then the report's own `values`.
    pub fn fields(&self) -> Vec<(String, Value)> {
        let mut fields: Vec<(String, Value)> = Vec::new();
        let number = |fields: &mut Vec<(String, Value)>, key: &str, v: Option<f64>| {
            if let Some(v) = v {
                fields.push((key.to_string(), Value::Number(v)));
            }
        };
        let flag = |b: bool| if b { 1.0 } else { 0.0 };
        number(&mut fields, "started", Some(flag(self.started)));
        number(&mut fields, "complete", Some(flag(self.complete)));
        let text = |fields: &mut Vec<(String, Value)>, key: &str, v: Option<&str>| {
            if let Some(v) = v {
                fields.push((key.to_string(), Value::Text(v.to_string())));
            }
        };
        text(&mut fields, "board", self.board.map(Board::name));
        text(&mut fields, "firmware", self.firmware.as_deref());
        text(&mut fields, "date", self.date.as_deref());
        text(&mut fields, "time_utc", self.time_utc.as_deref());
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
        let model = self.model.as_ref();
        text(
            &mut fields,
            "model_name",
            model.and_then(|m| m.name.as_deref()),
        );
        text(
            &mut fields,
            "model_sr_revision",
            model.and_then(|m| m.sr_revision.as_deref()),
        );
        let mcu = &self.mcu;
        text(&mut fields, "mac_id", mcu.mac_id.as_deref());
        text(&mut fields, "device_id", mcu.device_id.as_deref());
        text(&mut fields, "revision_id", mcu.revision_id.as_deref());
        text(&mut fields, "unique_id", mcu.unique_id.as_deref());
        text(
            &mut fields,
            "last_reset_reason",
            mcu.last_reset_reason.as_deref(),
        );
        text(&mut fields, "lse_drive", mcu.lse_drive.as_deref());
        number(
            &mut fields,
            "stack_high_water",
            mcu.stack_high_water.map(f64::from),
        );
        number(&mut fields, "stack_size", mcu.stack_size.map(f64::from));
        number(&mut fields, "docked", mcu.io.docked.map(flag));
        number(&mut fields, "bt_connected", mcu.io.bt_connected.map(flag));
        number(
            &mut fields,
            "button_pressed",
            mcu.io.button_pressed.map(flag),
        );
        number(&mut fields, "usb_connected", mcu.io.usb_connected.map(flag));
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
        number(
            &mut fields,
            "failure_mask_meant",
            Some(f64::from(self.failure_mask_meant)),
        );
        number(
            &mut fields,
            "failed_by_print_order",
            Some(flag(self.failed_by_print_order)),
        );
        fields.extend(self.values.iter().map(|(k, v)| (k.to_string(), v.clone())));
        fields
    }
}

/// The LED states walk's banners start with these words (ShimLeds_testOperationalStates).
const LED_STATES: &str = "Testing Operational LED states";

/// The section headings, which carry nothing and end the lines under a test.
const HEADINGS: [&str; 19] = [
    "Shimmer model",
    "MCU",
    "Battery",
    "SD Card",
    "BT Module",
    "Microphone",
    "I2C1",
    "I2C4",
    "I2C",
    "SPI1",
    "SPI2",
    "SPI3",
    "SPI",
    "I/O status",
    "Counts",
    "BT Disabled",
    "BT Enabled",
    "SD Sync Enabled",
    "Other",
];

/// Where a line starts inside another: the sections' headings and the report's own lines.
const LINE_STARTS: [&str; 18] = [
    "Shimmer model:",
    "MCU:",
    "Battery:",
    "SD Card:",
    "BT Module:",
    "Microphone:",
    "I2C1:",
    "I2C4:",
    "I2C:",
    "SPI1:",
    "SPI2:",
    "SPI3:",
    "SPI:",
    " - LSE drive applied at boot:",
    "Date (yyyy-mm-dd):",
    "Time (hh:mm:ss):",
    "INFO: Temperature pass range",
    LED_STATES,
];

/// The annotations a chip's FAIL carries (shimmer_test.h, SELF_TEST_STR_*).
const CHIP_FAILURES: [&str; 5] = [
    "Chip not detected",
    "Signal issue",
    "Temperature issue",
    "DRDY/INT issue",
    "Unknown",
];

/// A Shimmer3's Bluetooth fault counts, kept in its EEPROM, and their names.
const BT_COUNTS: [(&str, &str); 4] = [
    ("data-rate test blockages", "bt_data_rate_test_blockages"),
    (
        "disconnects while streaming",
        "bt_disconnects_while_streaming",
    ),
    ("RTS Lockups", "bt_rts_lockups"),
    ("unsolicited reboots", "bt_unsolicited_reboots"),
];

/// A sign either way, then digits.
const SIGNED: &str = "+-";

struct Reader {
    report: FactoryTestReport,
    /// The test the lines under it are added to.
    open: Option<usize>,
    /// The test each number printed was last read as.
    numbers: Vec<(u16, usize)>,
    /// The tests printed without a number, in print order.
    unnumbered: Vec<usize>,
    /// The line before was an RN41's or RN42's version, whose second line may follow.
    after_version: bool,
}

impl Reader {
    /// A line as it came: dropped if it is only progress dots, its trailing ellipsis dropped, and
    /// split where lines ran together.
    fn physical_line(&mut self, line: &str) {
        if line.contains('.') && line.chars().all(|c| c == '.' || c.is_whitespace()) {
            return;
        }
        let end = line.trim_end();
        let dots = end.len() - end.trim_end_matches('.').len();
        let mut rest = if dots >= 3 {
            &end[..end.len() - dots]
        } else {
            line
        };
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
            if !l.trim().is_empty() {
                self.line(l);
            }
        }
    }

    fn line(&mut self, line: &str) {
        let t = line.trim();
        if std::mem::take(&mut self.after_version) && t.starts_with("(c)") {
            self.version_continues(t);
            return;
        }
        let read = self.envelope_line(t)
            || self.heading(t)
            || self.header_line(t)
            || self.led_heading(t)
            || self.numbered_line(t)
            || self.line_under_section(t)
            || self.led_step(t)
            || (!indented_twice(line) && self.unnumbered_line(t))
            || self.led_state(t)
            || self.line_under_test(line, t);
        if !read {
            self.report.unread.push(line.to_string());
        }
    }

    /// The banners, the firmware version, the temperatures the chips must read and the Overall
    /// Result line.
    fn envelope_line(&mut self, t: &str) -> bool {
        let report = &mut self.report;
        if t.contains("TEST START") {
            report.started = true;
        } else if t.contains("TEST END") {
            report.complete = true;
        } else if let Some(v) = firmware_version(t) {
            report.firmware = Some(v.to_string());
        } else if let Some(range) = temperature_range(t) {
            report.temperature_range_c = Some(range);
        } else {
            let (verdict, mask) = overall_result(t);
            if verdict == FactoryTestVerdict::None {
                return false;
            }
            report.verdict = verdict;
            report.failure_mask = mask;
        }
        true
    }

    /// A section's heading, which ends the lines under a test.
    fn heading(&mut self, t: &str) -> bool {
        let t = undashed(t);
        let heading = HEADINGS
            .iter()
            .any(|h| strip_prefix_ci(t, h).is_some_and(|r| ws(r) == ":"));
        if heading {
            self.open = None;
        }
        heading
    }

    /// The date and time, the MCU's lines, the MAC and the charging status.
    fn header_line(&mut self, t: &str) -> bool {
        let report = &mut self.report;
        let mcu = &mut report.mcu;
        let token = |v: &str| v.split_whitespace().next().map(str::to_string);
        if let Some(v) = date(t) {
            report.date = Some(v.to_string());
        } else if let Some(v) = time(t) {
            report.time_utc = Some(v.to_string());
        } else if let Some(v) = field(t, "MAC ID", ':', false).filter(|v| is_mac(v)) {
            mcu.mac_id = Some(v.to_ascii_uppercase());
        } else if let Some(v) = field(t, "Device ID", '=', true).and_then(token) {
            mcu.device_id = Some(v);
        } else if let Some(v) = field(t, "Revision ID", '=', true).and_then(token) {
            mcu.revision_id = Some(v);
        } else if let Some(v) = field(t, "Unique ID", '=', true).and_then(token) {
            mcu.unique_id = Some(v);
        } else if let Some(v) = field(t, "Last reset reason", '=', true).filter(|v| !v.is_empty()) {
            mcu.last_reset_reason = Some(v.to_string());
        } else if let Some(v) = field(t, "LSE drive applied at boot", ':', true).and_then(token) {
            mcu.lse_drive = Some(v);
        } else if let Some((high_water, size)) = stack_high_water(t) {
            mcu.stack_high_water = Some(high_water);
            mcu.stack_size = Some(size);
        } else if let Some(v) =
            field(t, "Determined charging status", '=', true).filter(|v| !v.is_empty())
        {
            set(&mut report.values, "charging_status", Value::Text(v.into()));
        } else {
            return false;
        }
        true
    }

    /// `LED test (S3R_TEST_0027):` on a Shimmer3R, `LED test:` on a Shimmer3: the LED walk, whose
    /// steps follow.
    fn led_heading(&mut self, t: &str) -> bool {
        let Some(id) = led_walk_heading(t) else {
            return false;
        };
        self.push(TestResult {
            id,
            test: Some(Test::Led),
            verdict: Verdict::Info,
            values: Record::new(),
            printed_values: Vec::new(),
            detail: Vec::new(),
        });
        true
    }

    /// ` - S3R_TEST_0007 - PASS: VRef = ...` (a Shimmer3R's).
    fn numbered_line(&mut self, t: &str) -> bool {
        let Some((id, body)) = number_and_text(t) else {
            return false;
        };
        let by_number = || match self.report.board {
            Some(Board::Shimmer3R) => Test::numbered(id),
            _ => None,
        };
        let test = test_of(body).or_else(by_number);
        self.add_test(body, Some(id), test);
        true
    }

    /// A line under a section's heading that is no test: the I/O status, a Shimmer3's Bluetooth
    /// fault counts, the SD card's manufacturer and date, its model and CID, an RN module's
    /// version.
    fn line_under_section(&mut self, t: &str) -> bool {
        let u = undashed(t);
        let io = &mut self.report.mcu.io;
        let flags = [
            ("Docked", &mut io.docked),
            ("BT connected", &mut io.bt_connected),
            ("Button pressed", &mut io.button_pressed),
            ("USB connected", &mut io.usb_connected),
        ];
        for (name, flag) in flags {
            let v = strip_prefix_ci(u, name).and_then(|r| ws(r).strip_prefix(':').map(ws));
            if let Some(v) =
                v.filter(|v| v.eq_ignore_ascii_case("yes") || v.eq_ignore_ascii_case("no"))
            {
                *flag = Some(v.eq_ignore_ascii_case("yes"));
                return true;
            }
        }
        // `BT RTS Lockups = 0`.
        let bt = strip_prefix_ci(u, "BT ");
        for (words, key) in BT_COUNTS {
            let count = bt
                .and_then(|r| strip_prefix_ci(r, words))
                .and_then(|r| ws(r).strip_prefix('='))
                .and_then(|r| number(ws(r), "", false));
            if let Some((n, _)) = count {
                self.put(key, Value::Number(n));
                self.add_detail(t);
                return true;
            }
        }
        if let Some((manufacturer, date)) = sd_card(u) {
            let (maker, size) = card_maker_and_size(manufacturer);
            if let Some(maker) = maker {
                self.put("sd_manufacturer", Value::Text(maker.into()));
            }
            if let Some(size) = size {
                self.put("sd_size_gb", Value::Number(size));
            }
            self.put("sd_manufacture_date", Value::Text(date.into()));
            self.add_detail(t);
            return true;
        }
        if let Some(model) = sd_model(u) {
            self.put("sd_model_recognised", flag(model.is_some()));
            if let Some(model) = model {
                self.put("sd_model", Value::Text(model.into()));
            }
            self.add_detail(t);
            return true;
        }
        if let Some(cid) = sd_cid(u) {
            self.put("sd_cid_available", flag(cid.is_some()));
            if let Some(cid) = cid {
                self.put("sd_mid", Value::Number(cid.mid.into()));
                self.put("sd_oid", Value::Text(cid.oid.into()));
                self.put("sd_pnm", Value::Text(cid.pnm.into()));
                self.put("sd_prv", Value::Text(cid.prv.into()));
                self.put("sd_psn", Value::Number(cid.psn.into()));
                self.put("sd_size_gb", Value::Number(cid.size_gb));
            }
            self.add_detail(t);
            return true;
        }
        // The module's version as it answered: ` - CYW20820 app=v01.04.18.18, stack=...` on a
        // Shimmer3R (BT_generateCyw20820FirmwareVersionStr), ` - RN4678 V1.23 06/30/2021
        // (c)Microchip Technology Inc` or ` - Ver 6.15 04/26/2013` on a Shimmer3 (RN4X.h), an RN41's
        // or RN42's `(c) Roving Networks` on the line after.
        let version = t.strip_prefix('-').map(ws).filter(|v| module_version(v));
        if let Some(version) = version {
            self.after_version = strip_prefix_ci(version, "Ver ").is_some();
            self.put("bt_module_version", Value::Text(version.into()));
            self.add_detail(t);
            return true;
        }
        false
    }

    /// An RN41's or RN42's `(c) Roving Networks`, the second line of its version.
    fn version_continues(&mut self, t: &str) {
        let version = match self.report.value("bt_module_version") {
            Some(Value::Text(v)) => format!("{} {}", v, t),
            _ => t.to_string(),
        };
        self.put("bt_module_version", Value::Text(version));
        self.add_detail(t);
    }

    /// An LED walk's step, ` - Lower Red LED on`, under the test open.
    fn led_step(&mut self, t: &str) -> bool {
        let step = t.strip_prefix('-').map(ws).is_some_and(|r| {
            ["All", "Lower", "Upper", "Left", "Right"]
                .iter()
                .any(|w| strip_prefix_ci(r, w).is_some_and(|r| word_ends(r) && names_leds(r)))
        });
        if self.open.is_none() || !step {
            return false;
        }
        self.add_detail(undashed(t));
        true
    }

    /// A line without a number (a Shimmer3's): a test where its words name one or it starts with
    /// its verdict.
    fn unnumbered_line(&mut self, t: &str) -> bool {
        let body = t.strip_prefix('-').map_or("", ws);
        if body.is_empty() {
            return false;
        }
        let test = test_of(body);
        let judged = matches!(
            verdict(body),
            Verdict::Pass | Verdict::Fail | Verdict::Warning | Verdict::NotApplicable
        );
        if test.is_none() && !judged {
            return false;
        }
        self.add_test(body, None, test);
        true
    }

    /// The LED states walk: its banners, and each state it walks through (`\t-> SD Logging...`),
    /// which comes under a heading of its own and so is added to the walk however far it is.
    fn led_state(&mut self, t: &str) -> bool {
        if let Some(r) = strip_prefix_ci(t, LED_STATES).and_then(|r| ws(r).strip_prefix('-')) {
            let r = ws(r);
            if strip_prefix_ci(r, "Start").is_some_and(word_ends) {
                self.push(TestResult {
                    id: None,
                    test: Some(Test::LedStates),
                    verdict: Verdict::Info,
                    values: Record::new(),
                    printed_values: Vec::new(),
                    detail: Vec::new(),
                });
                return true;
            }
            if strip_prefix_ci(r, "End").is_some_and(word_ends) {
                return true;
            }
        }
        let Some(state) = t
            .strip_prefix("->")
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return false;
        };
        let walk = self
            .report
            .tests
            .iter_mut()
            .find(|r| r.test == Some(Test::LedStates));
        let Some(walk) = walk else {
            return false;
        };
        walk.detail.push(state.to_string());
        let walked = match walk.value("states_walked") {
            Some(Value::Number(n)) => n + 1.0,
            _ => 1.0,
        };
        set(&mut walk.values, "states_walked", Value::Number(walked));
        true
    }

    /// An indented line under a test: the test's text (the GSR rig's table, say).
    fn line_under_test(&mut self, line: &str, t: &str) -> bool {
        if self.open.is_none() || !line.starts_with([' ', '\t']) {
            return false;
        }
        self.add_detail(undashed(t));
        true
    }

    fn add_test(&mut self, body: &str, id: Option<u16>, test: Option<Test>) {
        let (values, printed_values) = match test {
            Some(t) => (values(t, body), Vec::new()),
            None => (Record::new(), printed_values(body)),
        };
        self.push(TestResult {
            id,
            test,
            verdict: verdict(body),
            values,
            printed_values,
            detail: Some(body.trim())
                .filter(|b| !b.is_empty())
                .map(str::to_string)
                .into_iter()
                .collect(),
        });
    }

    /// A test, or a line of one already printed (the same test, or a test the reader does not know
    /// printed with the same number), merged into it.
    fn push(&mut self, result: TestResult) {
        let same = self.report.tests.iter().position(|r| match result.test {
            Some(test) => r.test == Some(test),
            None => result.id.is_some() && r.test.is_none() && r.id == result.id,
        });
        let Some(i) = same else {
            let i = self.report.tests.len();
            match result.id {
                Some(id) => self.remember_number(id, i),
                None => self.unnumbered.push(i),
            }
            self.report.tests.push(result);
            self.open = Some(i);
            return;
        };
        let r = &mut self.report.tests[i];
        if result.verdict.weight() > r.verdict.weight() {
            r.verdict = result.verdict;
        }
        r.detail.extend(result.detail);
        for (key, v) in result.values {
            set(&mut r.values, key, v);
        }
        for (name, v) in result.printed_values {
            set_printed(&mut r.printed_values, name, v);
        }
        r.id = r.id.or(result.id);
        if let Some(id) = result.id {
            self.remember_number(id, i);
        }
        self.open = Some(i);
    }

    fn remember_number(&mut self, id: u16, i: usize) {
        match self.numbers.iter_mut().find(|(n, _)| *n == id) {
            Some(entry) => entry.1 = i,
            None => self.numbers.push((id, i)),
        }
    }

    /// A value given by a line outside the tests, and to the test open.
    fn put(&mut self, key: &'static str, v: Value) {
        if let Some(i) = self.open {
            set(&mut self.report.tests[i].values, key, v.clone());
        }
        set(&mut self.report.values, key, v);
    }

    fn add_detail(&mut self, line: &str) {
        let line = line.trim();
        if let (Some(i), false) = (self.open, line.is_empty()) {
            self.report.tests[i].detail.push(line.to_string());
        }
    }

    /// The model, from its test, and the mask's bits named.
    fn finish(mut self) -> FactoryTestReport {
        let report = &mut self.report;
        report.model = report.test(Test::Model).map(|m| {
            let text = |name: &str| match m.value(name) {
                Some(Value::Text(t)) => Some(t.clone()),
                _ => None,
            };
            Model {
                name: text("name"),
                sr_revision: text("sr_revision"),
            }
        });
        report.failure_mask_meant = meant_mask(report);
        let by_print_order = self.numbers.is_empty() && !self.unnumbered.is_empty();
        let mut failed = Vec::new();
        for bit in (0..32u16).filter(|bit| report.failure_mask_meant & (1u32 << bit) != 0) {
            let n = bit + 1;
            let printed = self.numbers.iter().find(|(id, _)| *id == n).map(|e| e.1);
            let nth = self.unnumbered.get(usize::from(bit)).copied();
            let test = match printed.or(nth.filter(|_| by_print_order)) {
                Some(i) => report.tests[i].test,
                None if report.board == Some(Board::Shimmer3R) => Test::numbered(n),
                None => None,
            };
            failed.push((n, test));
        }
        report.failed = failed;
        report.failed_by_print_order = by_print_order && report.failure_mask_meant != 0;
        self.report
    }
}

/// The test a line names, by the words the firmware prints for it.
fn test_of(body: &str) -> Option<Test> {
    let has = |words: &[&str]| words.iter().any(|w| contains_ci(body, w));
    let test = if sr_revision(body).is_some() || not_set(body) {
        Test::Model
    } else if positions_ci(body, "LSE").any(|i| {
        let before = body[..i].bytes().next_back();
        !before.is_some_and(is_word_byte) && word_ends(&body[i + 3..])
    }) {
        Test::LseCrystal
    } else if has(&["VRef"]) {
        Test::Vref
    } else if has(&["VCore"]) {
        Test::Vcore
    } else if has(&["VBatt pin"]) {
        Test::VbattPin
    } else if after_ci(body, "VBatt").any(|r| ws(r).starts_with('=')) {
        Test::BatteryVoltage
    } else if after_ci(body, "Temperature").any(|r| {
        let r = ws(r).strip_prefix('=').map(ws);
        r.is_some_and(|r| number(r, "-", false).is_some())
    }) {
        Test::McuTemperature
    } else if has(&["Charger chip status"]) {
        Test::Charger
    } else if has(&["SD card", "read/write test"]) {
        Test::SdCard
    } else if has(&["BT firmware version", "BT hasn't initialised"]) {
        // A Shimmer3R prints a module not started as `FAIL - BT hasn't initialised`, a dash where
        // its other lines have a colon.
        Test::Bluetooth
    } else if has(&["ADS7028"]) {
        Test::Ads7028
    } else if has(&["LSM6DSV"]) {
        Test::Lsm6dsv
    } else if has(&["BMP390", "BMP581"]) {
        Test::Bmp390
    } else if has(&["ADXL371"]) {
        Test::Adxl371
    } else if has(&["LIS3MDL"]) {
        Test::Lis3mdl
    } else if has(&["LIS2DW12"]) {
        Test::Lis2dw12
    } else if has(&["ADS1292R"]) {
        Test::Ads1292r
    } else if has(&["LIS2MDL"]) {
        Test::Lis2mdl
    } else if has(&["LSM303"]) {
        Test::Lsm303
    } else if has(&["MPU9x50", "ICM20948", "Gyro chip"]) {
        Test::Mpu9x50
    } else if has(&["BMP180", "BMP280", "BMPx80"]) {
        Test::Bmpx80
    } else if has(&["CAT24C16"]) {
        Test::Eeprom
    } else if has(&["I2C4"]) {
        Test::I2c4
    } else if has(&["GSR"]) {
        Test::GsrSignal
    } else if has(&["Microphone"]) {
        Test::Microphone
    } else if has(&["LED test"]) || names_leds(body) {
        Test::Led
    } else {
        return None;
    };
    Some(test)
}

/// The verdict a line's text starts with.
fn verdict(body: &str) -> Verdict {
    let b = ws(body);
    let word = |w: &str| strip_prefix_ci(b, w).is_some_and(word_ends);
    if word("PASS") {
        Verdict::Pass
    } else if word("FAIL") {
        Verdict::Fail
    } else if word("WARNING") {
        Verdict::Warning
    } else if contains_ci(body, "not applicable") {
        Verdict::NotApplicable
    } else if !b.is_empty() {
        Verdict::Info
    } else {
        Verdict::Missing
    }
}

/// What a test's line gives, as hal_FactoryTest.c prints each.
fn values(test: Test, body: &str) -> Record {
    let mut v = Record::new();
    match test {
        Test::LseCrystal => {
            // `32k LSE vs 16M HSE error = +14.2 ppm (limit +/-35.0 ppm, HSE-fixed caps rev)`, or
            // `... error not measurable (LSE not ready, L 0/32769 H 0/62501)`.
            let error = after_ci(body, "error").find_map(|r| {
                let (e, r) = number(ws(ws(r).strip_prefix('=')?), SIGNED, true)?;
                strip_prefix_ci(ws(r), "ppm").map(|_| e)
            });
            put_number(&mut v, "error_ppm", error);
            let limit = after_ci(body, "limit").find_map(|r| {
                let (l, r) = number(ws(ws(r).strip_prefix("+/-")?), "", true)?;
                strip_prefix_ci(ws(r), "ppm").map(|_| l)
            });
            put_number(&mut v, "limit_ppm", limit);
            let caps = body.match_indices(',').find_map(|(i, _)| {
                let r = ws(&body[i + 1..]);
                ["HSE-fixed", "pre-fix"].iter().find_map(|c| {
                    let rest = strip_prefix_ci(r, c)?;
                    strip_prefix_ci(ws(rest), "caps").map(|_| &r[..c.len()])
                })
            });
            put_text(&mut v, "caps", caps);
            let not_measurable = after_ci(body, "not measurable").find_map(|r| {
                let r = ws(r).strip_prefix('(')?;
                Some(&r[..r.find([',', ')']).unwrap_or(r.len())]).filter(|r| !r.is_empty())
            });
            put_text(&mut v, "not_measurable", not_measurable);
        }
        Test::Vref => millivolts(&mut v, body, "vref_mv"),
        Test::Vcore => millivolts(&mut v, body, "vcore_mv"),
        Test::VbattPin => millivolts(&mut v, body, "vbatt_pin_mv"),
        Test::BatteryVoltage => millivolts(&mut v, body, "vbatt_mv"),
        Test::McuTemperature => {
            // `Temperature = 27 degC`.
            let t = after_ci(body, "Temperature")
                .find_map(|r| number(ws(ws(r).strip_prefix('=')?), "-", true).map(|(t, _)| t));
            put_number(&mut v, "temperature_c", t);
        }
        Test::Charger => {
            // `Charger chip status = 'Power-Down, or charging is suspended or interrupted'`, or
            // `Charge is completed` without its quotes.
            let status = after_ci(body, "Charger chip status").find_map(|r| {
                let r = ws(ws(r).strip_prefix('=')?);
                let r = r.strip_prefix('\'').filter(|s| !s.is_empty()).unwrap_or(r);
                let r = r.trim_end();
                Some(r.strip_suffix('\'').filter(|s| !s.is_empty()).unwrap_or(r))
                    .filter(|s| !s.is_empty())
            });
            put_text(&mut v, "charger_chip_status", status);
        }
        Test::Ads7028
        | Test::Lsm6dsv
        | Test::Bmp390
        | Test::Adxl371
        | Test::Lis3mdl
        | Test::Lis2dw12
        | Test::Lis2mdl => {
            // `LSM6DSV (24.37 degC)`, `BMP390 - Chip not detected` (print_chip_test_result).
            put_number(&mut v, "temperature_c", chip_temperature(body));
            put_text(&mut v, "fail_reason", chip_failure(body));
        }
        Test::Model => {
            // `PASS: Shimmer3 IMU (SR31-6-0)`, or `FAIL: not set`, which names no board.
            put_text(&mut v, "name", model_name(body));
            put_text(&mut v, "sr_revision", sr_revision(body));
        }
        Test::SdCard
        | Test::Bluetooth
        | Test::Ads1292r
        | Test::Lsm303
        | Test::Mpu9x50
        | Test::Bmpx80
        | Test::Eeprom
        | Test::I2c4
        | Test::GsrSignal
        | Test::Microphone
        | Test::Led
        | Test::LedStates => {}
    }
    v
}

/// A rail's reading and its limits, `VRef = 3002mV (2920-3080mV)`, as `<key>`, `limit_low_mv` and
/// `limit_high_mv`.
fn millivolts(v: &mut Record, body: &str, key: &'static str) {
    let reading = body.match_indices('=').find_map(|(i, _)| {
        let (mv, r) = number(ws(&body[i + 1..]), "-", false)?;
        let r = strip_prefix_ci(ws(r), "mV")?;
        let limits = (|| {
            let (low, r) = number(ws(ws(r).strip_prefix('(')?), "-", false)?;
            let (high, r) = number(ws(ws(r).strip_prefix('-')?), "-", false)?;
            let r = ws(strip_prefix_ci(ws(r), "mV")?);
            r.starts_with(')').then_some((low, high))
        })();
        Some((mv, limits))
    });
    let Some((mv, limits)) = reading else {
        return;
    };
    put_number(v, key, Some(mv));
    put_number(v, "limit_low_mv", limits.map(|l| l.0));
    put_number(v, "limit_high_mv", limits.map(|l| l.1));
}

/// The temperature in brackets a chip's line ends with: `(24.37 degC)` on a Shimmer3R, `(25° C)`.
fn chip_temperature(body: &str) -> Option<f64> {
    body.match_indices('(').find_map(|(i, _)| {
        let (t, r) = number(ws(&body[i + 1..]), "-", true)?;
        let r = ws(r);
        let unit = r.strip_prefix('°').or_else(|| strip_prefix_ci(r, "deg"))?;
        let r = strip_prefix_ci(ws(unit), "C")?;
        ws(r).starts_with(')').then_some(t)
    })
}

/// Which of the chip failures follows a dash.
fn chip_failure(body: &str) -> Option<&str> {
    body.match_indices('-').find_map(|(i, _)| {
        let r = ws(&body[i + 1..]);
        CHIP_FAILURES
            .iter()
            .find(|f| strip_prefix_ci(r, f).is_some())
            .map(|f| &r[..f.len()])
    })
}

/// The mask the firmware meant (`FactoryTestReport::failure_mask_meant`).
fn meant_mask(report: &FactoryTestReport) -> u32 {
    const ADDED: u32 = 0x40;
    const SD_CARD: u32 = 1 << 12;
    let printed = report.failure_mask;
    let sd = report
        .tests
        .iter()
        .find(|t| t.test == Some(Test::SdCard) && t.id == Some(13));
    let read_write_failed = sd.is_some_and(|t| {
        t.verdict == Verdict::Fail && t.detail.iter().any(|d| contains_ci(d, "read/write test"))
    });
    if report.board != Some(Board::Shimmer3R) || !read_write_failed || printed & SD_CARD == 0 {
        return printed;
    }
    // The sum less the SD test's own bit: tests 7 to 12 and what was added, carried. Where it
    // carried through all six, into the SD test's bit, nothing is left from 0x40 to 0x800.
    let sum = printed & !SD_CARD;
    let before = if sum & 0xFC0 == 0 {
        sum | 0xFC0
    } else {
        sum - ADDED
    };
    let meant = before | SD_CARD;
    // Tests 7 to 12 each failed where the report printed them failed.
    let agrees = |mask: u32| {
        report.tests.iter().all(|t| match t.id {
            Some(id @ 7..=12) if matches!(t.verdict, Verdict::Pass | Verdict::Fail) => {
                (mask & (1 << (id - 1)) != 0) == (t.verdict == Verdict::Fail)
            }
            _ => true,
        })
    };
    if agrees(meant) && (report.firmware.is_some() || !agrees(printed)) {
        meant
    } else {
        printed
    }
}

/// What the firmware prints between `Manufacturer:` and the date: the maker's name (none where it
/// does not know the card's), then the card's size, `%.2lfGB`, straight after it (from LogAndStream
/// v1.00.049) or after `, Size=` (before).
fn card_maker_and_size(s: &str) -> (Option<&str>, Option<f64>) {
    let (maker, size) = match s.rsplit_once(", Size=") {
        Some((maker, size)) => (maker, Some(size.trim())),
        None => {
            let digits = s.strip_suffix("GB").map(|n| {
                n.len()
                    - n.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.')
                        .len()
            });
            match digits {
                Some(d) if d > 0 => (
                    &s[..s.len() - 2 - d],
                    Some(&s[s.len() - 2 - d..s.len() - 2]),
                ),
                _ => (s, None),
            }
        }
    };
    let size = size
        .and_then(|z| z.strip_suffix("GB").or(Some(z)))
        .and_then(|z| z.parse().ok());
    (Some(maker.trim()).filter(|m| !m.is_empty()), size)
}

/// A Bluetooth module's version as the firmware prints it: a CYW20820's, an RN module's (`RN4678
/// V1.23 ...`) or an RN41's or RN42's (`Ver 6.15 ...`).
fn module_version(v: &str) -> bool {
    let rn = strip_prefix_ci(v, "RN").is_some_and(|d| {
        let digits = d.bytes().take_while(u8::is_ascii_digit).count();
        (2..=4).contains(&digits) && word_ends(&d[digits..])
    });
    let ver = v
        .strip_prefix("Ver ")
        .is_some_and(|d| d.starts_with(|c: char| c.is_ascii_digit()));
    rn || ver || v.starts_with("CYW20820 ")
}

/// ` - Stack high-water = 312 of 1024 bytes`: the high-water and the stack's size.
fn stack_high_water(t: &str) -> Option<(u32, u32)> {
    let r = field(t, "Stack high-water", '=', true)?;
    let (high_water, r) = number(r, "", false)?;
    let (size, r) = number(ws(strip_prefix_ci(ws(r), "of")?), "", false)?;
    strip_prefix_ci(ws(r), "bytes")?;
    Some((high_water as u32, size as u32))
}

/// The board's name the model test passes with, up to its SR number in brackets.
fn model_name(body: &str) -> Option<&str> {
    let r = ws(ws(strip_prefix_ci(body, "PASS")?).strip_prefix(':')?).trim_end();
    if let Some(open) = r.rfind('(') {
        let sr = r[open + 1..].strip_suffix(')').map(str::trim);
        let sr = sr.and_then(|s| strip_prefix_ci(s, "SR"));
        let sr =
            sr.is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit() || b == b'-'));
        let name = r[..open].trim_end();
        if sr && !name.is_empty() {
            return Some(name);
        }
    }
    Some(r).filter(|r| !r.is_empty())
}

/// `(SR31-6-0)`: the SR number, revision and internal revision, as printed.
fn sr_revision(body: &str) -> Option<&str> {
    body.match_indices('(').find_map(|(i, _)| {
        let r = ws(&body[i + 1..]);
        let d = strip_prefix_ci(r, "SR")?;
        let mut end = 0;
        for part in 0..3 {
            if part > 0 {
                if !d[end..].starts_with('-') {
                    return None;
                }
                end += 1;
            }
            let digits = d[end..].bytes().take_while(u8::is_ascii_digit).count();
            if digits == 0 {
                return None;
            }
            end += digits;
        }
        ws(&d[end..]).starts_with(')').then(|| &r[..2 + end])
    })
}

/// `FAIL: not set`: the model test on a board whose daughter card's ID is not set.
fn not_set(body: &str) -> bool {
    let b = body.trim_end();
    let n = b.len().saturating_sub(7);
    b.len() >= 7
        && b.as_bytes()[n..].eq_ignore_ascii_case(b"not set")
        && b[..n].trim_end().ends_with(':')
}

/// `Manufacturer: SanDisk, Manufacture Date=2023-04`, the SD card's CID: its manufacturer, as far
/// as the comma before the date, and the date.
fn sd_card(u: &str) -> Option<(&str, &str)> {
    let r = ws(ws(strip_prefix_ci(u, "Manufacturer")?).strip_prefix(':')?);
    r.match_indices(',').find_map(|(i, _)| {
        let date = ws(strip_prefix_ci(ws(&r[i + 1..]), "Manufacture Date")?);
        let date = ws(date.strip_prefix('=')?);
        let one_word = !date.is_empty() && !date.contains(char::is_whitespace);
        (i > 0 && one_word).then(|| (r[..i].trim(), date))
    })
}

/// `Model: matches Integral UltimaPro 16GB INMSDH16G10-90U1`: the card model the firmware's table
/// matched the CID to, or none for `Model: not recognised` (log-and-stream-common
/// `SDCard/shimmer_sd_card_id.c`, ShimSdCardId_reportLine, from DEV-1398 on a Shimmer3R and
/// DEV-1405 on a Shimmer3). "matches" is all it claims: several brands sell other makers' cards, so
/// a generic CID can fit more than one part.
fn sd_model(u: &str) -> Option<Option<&str>> {
    let r = ws(ws(strip_prefix_ci(u, "Model")?).strip_prefix(':')?).trim_end();
    if r.eq_ignore_ascii_case("not recognised") {
        return Some(None);
    }
    let rest = strip_prefix_ci(r, "matches")?;
    let model = ws(rest);
    (model.len() < rest.len() && !model.is_empty()).then_some(Some(model))
}

/// The SD card's CID register as the firmware prints it, from the line after the model's.
struct Cid<'a> {
    mid: u8,
    /// As printed: 2 characters, or `0x` and its 2 bytes in hex where one is not printable.
    oid: &'a str,
    /// As printed: 5 characters, or `0x` and its 5 bytes in hex.
    pnm: &'a str,
    /// As printed: `1.0`.
    prv: &'a str,
    psn: u32,
    size_gb: f64,
}

/// `CID: MID=0x6F, OID=0x0303, PNM=SDABC, PRV=1.0, PSN=0xAA001102, Size=14.56GB`
/// (ShimSdCardId_reportLine), or none for `CID: unavailable (card not initialised)` and a docked
/// Shimmer3's `CID: unavailable (not read since boot, undock to read it)`
/// (ShimSdCardId_unavailableLine). OID and PNM are read by their width, since a PNM can hold a
/// space or a comma (`SPCC `).
fn sd_cid(u: &str) -> Option<Option<Cid<'_>>> {
    let r = ws(ws(strip_prefix_ci(u, "CID")?).strip_prefix(':')?);
    if strip_prefix_ci(r, "unavailable").is_some_and(word_ends) {
        return Some(None);
    }
    let (mid, r) = cid_hex(r, "MID=0x", 2, 2)?;
    let (oid, r) = cid_text(r, "OID=", 2)?;
    let (pnm, r) = cid_text(r, "PNM=", 5)?;
    let (prv, r) = strip_prefix_ci(ws(r), "PRV=")?.split_once(',')?;
    let digits = |d: &str| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit());
    prv.split_once('.')
        .filter(|(a, b)| digits(a) && digits(b))?;
    let (psn, r) = cid_hex(r, "PSN=0x", 1, 8)?;
    let size = strip_prefix_ci(ws(r), "Size=")?.trim_end();
    let n = size.len().checked_sub(2)?;
    if !size.get(n..).is_some_and(|u| u.eq_ignore_ascii_case("GB")) {
        return None;
    }
    let size = &size[..n];
    if size.is_empty() || !size.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    Some(Some(Cid {
        mid: u8::try_from(mid).ok()?,
        oid,
        pnm,
        prv,
        psn,
        size_gb: size.parse().ok()?,
    }))
}

/// `name`, then `least` to `most` hex digits and a comma: their value, and what follows the comma.
fn cid_hex<'a>(s: &'a str, name: &str, least: usize, most: usize) -> Option<(u32, &'a str)> {
    let r = strip_prefix_ci(ws(s), name)?;
    let n = r.bytes().take_while(u8::is_ascii_hexdigit).count();
    if !(least..=most).contains(&n) {
        return None;
    }
    Some((
        u32::from_str_radix(&r[..n], 16).ok()?,
        r[n..].strip_prefix(',')?,
    ))
}

/// `name`, then `width` characters, or `0x` and `width` bytes in hex, and a comma: the field as
/// printed, and what follows the comma.
fn cid_text<'a>(s: &'a str, name: &str, width: usize) -> Option<(&'a str, &'a str)> {
    let r = strip_prefix_ci(ws(s), name)?;
    let hex = 2 + 2 * width;
    let as_hex = r.get(..hex).is_some_and(|h| {
        strip_prefix_ci(h, "0x").is_some_and(|d| d.bytes().all(|b| b.is_ascii_hexdigit()))
    }) && r[hex..].starts_with(',');
    let end = if as_hex {
        hex
    } else {
        r.char_indices().nth(width).map(|(i, _)| i)?
    };
    Some((&r[..end], r[end..].strip_prefix(',')?))
}

/// A yes or no as the values carry it: 1 or 0.
fn flag(yes: bool) -> Value {
    Value::Number(f64::from(u8::from(yes)))
}

/// The `name = number` pairs a line prints: each name a letter then up to 40 letters, digits,
/// spaces, `_` and `-`, as short as reads, the first from the left.
fn printed_values(body: &str) -> Vec<(String, f64)> {
    let b = body.as_bytes();
    let mut found = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match pair_at(body, i) {
            Some((name, v, end)) => {
                set_printed(&mut found, name, v);
                i = end;
            }
            None => i += 1,
        }
    }
    found
}

/// A `name = number` pair that starts at `i`: its name, its number and where it ends.
fn pair_at(s: &str, i: usize) -> Option<(String, f64, usize)> {
    let b = s.as_bytes();
    if !b[i].is_ascii_alphabetic() {
        return None;
    }
    let mut end = i + 1;
    loop {
        let read = ws(&s[end..]).strip_prefix('=').map(ws);
        if let Some((v, rest)) = read.and_then(|r| number(r, SIGNED, true)) {
            return Some((printed_name(&s[i..end]), v, s.len() - rest.len()));
        }
        let more = b
            .get(end)
            .is_some_and(|&c| c.is_ascii_alphanumeric() || matches!(c, b' ' | b'_' | b'-'));
        if end - i > 40 || !more {
            return None;
        }
        end += 1;
    }
}

/// A printed name in lower case, `_` for each run of characters that are no letter or digit.
fn printed_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars().map(|c| c.to_ascii_lowercase()) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    out
}

fn set_printed(found: &mut Vec<(String, f64)>, name: String, v: f64) {
    match found.iter_mut().find(|(n, _)| *n == name) {
        Some(entry) => entry.1 = v,
        None => found.push((name, v)),
    }
}

/// `Firmware version: v1.01.012`: the version without its v.
fn firmware_version(t: &str) -> Option<&str> {
    let r = ws(ws(strip_prefix_ci(t, "Firmware version")?).strip_prefix(':')?);
    let r = strip_prefix_ci(r, "v").unwrap_or(r);
    let end = r
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(r.len());
    Some(&r[..end]).filter(|v| !v.is_empty())
}

/// `Temperature pass range set to 10-40 degC`, whole degrees.
fn temperature_range(t: &str) -> Option<(f64, f64)> {
    after_ci(t, "Temperature pass range set to").find_map(|r| {
        let (low, r) = number(ws(r), "-", false)?;
        let (high, _) = number(ws(ws(r).strip_prefix('-')?), "-", false)?;
        Some((low, high))
    })
}

/// `Date (yyyy-mm-dd): 2026-09-03`.
fn date(t: &str) -> Option<&str> {
    let r = ws(strip_prefix_ci(
        ws(strip_prefix_ci(t, "Date")?),
        "(yyyy-mm-dd)",
    )?);
    shaped(ws(r.strip_prefix(':')?), "dddd-dd-dd")
}

/// `Time (hh:mm:ss): 14:22:07 (UTC)`, the hour of one or two digits.
fn time(t: &str) -> Option<&str> {
    let r = ws(strip_prefix_ci(
        ws(strip_prefix_ci(t, "Time")?),
        "(hh:mm:ss)",
    )?);
    let r = ws(r.strip_prefix(':')?);
    shaped(r, "dd:dd:dd").or_else(|| shaped(r, "d:dd:dd"))
}

/// The start of `s` where it has `shape`'s shape, `d` a digit and anything else itself.
fn shaped<'a>(s: &'a str, shape: &str) -> Option<&'a str> {
    let b = s.as_bytes();
    let fits = b.len() >= shape.len()
        && shape.bytes().zip(b).all(|(p, &c)| {
            if p == b'd' {
                c.is_ascii_digit()
            } else {
                p == c
            }
        });
    fits.then(|| &s[..shape.len()])
}

/// ` - Device ID = 1313`: what follows `name` and `sep` in a line, its dash dropped; `name` matched
/// without regard to case where `any_case`.
fn field<'a>(t: &'a str, name: &str, sep: char, any_case: bool) -> Option<&'a str> {
    let u = undashed(t);
    let r = if any_case {
        strip_prefix_ci(u, name)
    } else {
        u.strip_prefix(name)
    };
    Some(ws(ws(r?).strip_prefix(sep)?))
}

fn is_mac(v: &str) -> bool {
    v.len() == 12 && v.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `LED test (S3R_TEST_0027):` or `LED test:`: Some, and the number where it prints one.
fn led_walk_heading(t: &str) -> Option<Option<u16>> {
    let r = strip_prefix_ci(t, "LED test")?;
    let numbered = (|| {
        let r = ws(ws(r).strip_prefix('(')?);
        let r = strip_prefix_ci(r, "S3R_TEST_")?;
        let id = four_digits(r)?;
        ws(ws(&r[4..]).strip_prefix(')')?)
            .starts_with(':')
            .then_some(id)
    })();
    match numbered {
        Some(id) => Some(Some(id)),
        None => ws(r).starts_with(':').then_some(None),
    }
}

/// ` - S3R_TEST_0007 - PASS: ...`: its number and its text.
fn number_and_text(t: &str) -> Option<(u16, &str)> {
    let r = strip_prefix_ci(undashed(t), "S3R_TEST_")?;
    let id = four_digits(r)?;
    Some((id, ws(ws(&r[4..]).strip_prefix('-')?)))
}

/// Four digits, a test's number.
fn four_digits(s: &str) -> Option<u16> {
    let d = s.as_bytes().get(..4)?;
    d.iter()
        .all(u8::is_ascii_digit)
        .then(|| d.iter().fold(0, |n, &b| n * 10 + u16::from(b - b'0')))
}

/// Whether a line starts here: a Shimmer3R's test line, an LED walk's heading, a section's heading
/// or another of the report's own lines, the Overall Result line or a banner.
fn starts_line(s: &str) -> bool {
    let numbered = s
        .strip_prefix(" - S3R_TEST_")
        .is_some_and(|r| four_digits(r).is_some() && r[4..].starts_with(" - "));
    let led = s.strip_prefix("LED test").is_some_and(|r| {
        r.starts_with(':')
            || ws(r)
                .strip_prefix("(S3R_TEST_")
                .is_some_and(|r| four_digits(r).is_some() && r[4..].starts_with("):"))
    });
    let overall = s
        .strip_prefix("Overall Result")
        .is_some_and(|r| ws(r).starts_with('='));
    numbered
        || led
        || overall
        || s.starts_with("//*")
        || LINE_STARTS.iter().any(|l| s.starts_with(l))
}

/// Where another line starts inside this one.
fn next_line_start(line: &str) -> Option<usize> {
    line.char_indices()
        .skip(1)
        .map(|(i, _)| i)
        .find(|&i| starts_line(&line[i..]))
}

/// A line indented by two spaces or tabs or more: under a test, not a test.
fn indented_twice(line: &str) -> bool {
    line.bytes()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count()
        >= 2
}

/// Whether `text` holds `token` and four digits as a word: `S3R_TEST_0003`.
fn numbered(text: &str, token: &str) -> bool {
    positions_ci(text, token).any(|i| {
        let before = text[..i].bytes().next_back();
        let rest = &text[i + token.len()..];
        !before.is_some_and(is_word_byte) && four_digits(rest).is_some() && word_ends(&rest[4..])
    })
}

/// A Shimmer3's section heading on a line of its own.
fn shimmer3_heading(line: &str) -> bool {
    [
        "Shimmer model",
        "BT Module",
        "SD Card",
        "LED test",
        "I2C",
        "SPI",
    ]
    .iter()
    .any(|h| strip_prefix_ci(line, h).is_some_and(|r| ws(r) == ":"))
}

/// `LED` or `LEDs` as the end of a word.
fn names_leds(s: &str) -> bool {
    after_ci(s, "LED").any(|r| word_ends(r) || strip_prefix_ci(r, "s").is_some_and(word_ends))
}

/// `t` without its leading dash.
fn undashed(t: &str) -> &str {
    t.strip_prefix('-').map_or(t, ws)
}

fn ws(s: &str) -> &str {
    s.trim_start()
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Whether a word ends where `rest` starts.
fn word_ends(rest: &str) -> bool {
    !rest.bytes().next().is_some_and(is_word_byte)
}

/// `s` past `prefix`, matched without regard to case.
fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let n = prefix.len();
    let fits = s.len() >= n && s.as_bytes()[..n].eq_ignore_ascii_case(prefix.as_bytes());
    fits.then(|| &s[n..])
}

/// Where `word` is in `s`, matched without regard to case.
fn positions_ci<'a>(s: &'a str, word: &'a str) -> impl Iterator<Item = usize> + 'a {
    let (s, w) = (s.as_bytes(), word.as_bytes());
    (0..(s.len() + 1).saturating_sub(w.len()))
        .filter(move |&i| s[i..i + w.len()].eq_ignore_ascii_case(w))
}

/// What follows each place `word` is in `s`.
fn after_ci<'a>(s: &'a str, word: &'a str) -> impl Iterator<Item = &'a str> + 'a {
    positions_ci(s, word).map(move |i| &s[i + word.len()..])
}

fn contains_ci(s: &str, word: &str) -> bool {
    positions_ci(s, word).next().is_some()
}

/// A number at the start of `s`: a sign of `signs`, digits, and a fraction where `fraction`; and
/// what follows it.
fn number<'a>(s: &'a str, signs: &str, fraction: bool) -> Option<(f64, &'a str)> {
    let b = s.as_bytes();
    let mut end = usize::from(b.first().is_some_and(|c| signs.as_bytes().contains(c)));
    let digits = end;
    while b.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    if end == digits {
        return None;
    }
    if fraction && b.get(end) == Some(&b'.') && b.get(end + 1).is_some_and(u8::is_ascii_digit) {
        end += 1;
        while b.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
    }
    Some((s[..end].parse().ok()?, &s[end..]))
}

fn value<'a>(record: &'a Record, name: &str) -> Option<&'a Value> {
    record.iter().find(|(k, _)| *k == name).map(|(_, v)| v)
}

/// Sets `key`, where it is, or after the rest.
fn set(record: &mut Record, key: &'static str, v: Value) {
    match record.iter_mut().find(|(k, _)| *k == key) {
        Some(entry) => entry.1 = v,
        None => record.push((key, v)),
    }
}

fn put_number(record: &mut Record, key: &'static str, v: Option<f64>) {
    if let Some(v) = v {
        record.push((key, Value::Number(v)));
    }
}

/// Text trimmed, left out where nothing is left.
fn put_text(record: &mut Record, key: &'static str, v: Option<&str>) {
    if let Some(v) = v.map(str::trim).filter(|v| !v.is_empty()) {
        record.push((key, Value::Text(v.to_string())));
    }
}
