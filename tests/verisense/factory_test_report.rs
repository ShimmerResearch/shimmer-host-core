//! The Verisense factory test report read line by line (DEV-1381): each test's number, which test
//! it is, its verdict, values and text; the MCU's and the Shimmer model's information; the Overall
//! Result line and its mask, each failed bit named; and whether a board carries the MAX86xxx the
//! PPG LED test needs.
//!
//! The firmware is the reference (verisense-firmware: Includes/ASM_common_source/Test/
//! hal_factoryTest.c and .h, Test/shimmer_test.c, docs/VERISENSE_FACTORY_TEST_REPORT.md). The
//! reports are ones the firmware printed: the SR68-9-0 bench report of that doc's §2 (its
//! annotations removed, the LF crystal's WARNING in its earlier, longer wording, and without its
//! bootloader line), the SR61-5-0 report captured in docs/VERISENSE_COMMUNICATION_PROTOCOL.md 7.9,
//! a capture whose WARNING ran into the next line, and a report in the numbering of firmware
//! before v2.00.012; and deliberately malformed ones (lines glued together, reports cut short, a
//! test and a line no firmware prints, the degree sign decoded three ways). Where a test builds a
//! report from the firmware's source instead, its lines are those hal_factoryTest.c prints, with
//! values such a unit prints. Each report's whole reading is asserted, field by field.
//!
//! The last test writes the factory report traces every binding replays (conformance/README.md):
//! the doc's reports, the old numbering, a report cut short, read as the C ABI gives them.

use crate::common;

use common::trace::TracedFactoryReports;
use shimmer_host_core::common::factory_test::FactoryTestVerdict;
use shimmer_host_core::common::record::{Record, Value};
use shimmer_host_core::verisense::factory_test_report::*;
use shimmer_host_core::verisense::{FirmwareVersion, HardwareVersion};

/// Lines joined with CRLF, as the firmware ends them.
fn crlf(lines: &[&str]) -> String {
    lines.join("\r\n") + "\r\n"
}

/// The SR68-9-0 bench report: no cell fitted (WS_TEST_0007) and the MAX86176 absent
/// (WS_TEST_0012), the doc's mask 0x00000840.
fn sr68_report() -> String {
    crlf(&[
        "//*************************** TEST START ***********************************//",
        "Firmware version: v2.00.024",
        "INFO: Temperature pass range set to 10-40° C",
        "",
        "MCU:",
        " - MAC ID: D3E73E4795BC",
        "   Device ID: 0x736FE67FC7AC4A35",
        "   Part: 00052840, Variant: AAD0",
        "   Last reset: 0x00 (power-on/brownout), boot count = 57",
        " - WS_TEST_0001 - PASS: VCore = 1819mV (1750-1850mV)",
        " - WS_TEST_0002 - PASS: Temperature = 25° C",
        " - WS_TEST_0003 - WARNING: LF crystal error = +42.1 ppm (+3.6 s/day) - expected for this hardware revision (undersized crystal load caps), not a fault (warn limit +/-100.0 ppm, LFCLK src=Xtal)",
        "I/O status:",
        " - WS_TEST_0004 - USB power good: Yes",
        "",
        "TWIM1 (part 1):",
        " - WS_TEST_0005 - PASS: CAT24M01 EEPROM",
        "",
        "Shimmer model:",
        " - WS_TEST_0006 - PASS",
        "      Name: Verisense Pulse+ (SR68-9-0)",
        "      Manufacturing Order|MAC: 25112101|95BC",
        "      Advertising Prefix: Verisense",
        "      Passkey ID: 00 (No Passkey)",
        "",
        "Battery:",
        " - WS_TEST_0007 - FAIL: VBatt = 483mV (3700-4400mV)",
        " - WS_TEST_0008 - Charger status: Charging complete",
        "",
        "TWIM1 (part2):",
        " - WS_TEST_0009 - PASS: VD6283TX Light sensor (350.0 Lux, CCT: 3933 K) (Flicker: 100.0 Hz, 12% mod)",
        " - WS_TEST_0010 - PASS: MLX90640 Thermal sensor (Ambient = 26° C, Object = 26° C)",
        "TWIM0:",
        " - WS_TEST_0011 - PASS: MAX32674C Algorithm hub detected (v50.4.4)",
        " - WS_TEST_0012 - FAIL: MAX86176 Pulse oximeter - Chip not detected",
        " - WS_TEST_0013 - PASS: LIS2DW12 Accelerometer (25° C)",
        "",
        "SPIM2:",
        " - WS_TEST_0014 - PASS: LSM6DSV (25° C)",
        "",
        "Overall Result = FAIL (0x00000840)",
        "//**************************** TEST END *********************************//",
    ])
}

/// The SR61-5-0 report: every test passed. It has no firmware version line, which older firmware
/// does not print.
fn sr61_report() -> String {
    crlf(&[
        "//**************************** TEST START ************************************//",
        "INFO: Temperature pass range set to 10-40° C",
        "",
        "MCU:",
        " - MAC ID: CC8B6F80DE63",
        "   Device ID: 0x48EEEE365C9ABEEB",
        "   Part: 00052840, Variant: AAD0",
        "   Last reset: 0x00 (power-on/brownout), boot count = 57",
        " - WS_TEST_0001 - PASS: VCore = 1801mV (1750-1850mV)",
        " - WS_TEST_0002 - PASS: Temperature = 25° C",
        " - WS_TEST_0003 - PASS: LF crystal error = +3.1 ppm (limit +/-25.0 ppm, LFCLK src=Xtal)",
        "I/O status:",
        " - WS_TEST_0004 - USB power good: Yes",
        "",
        "TWIM1 (part 1):",
        " - WS_TEST_0005 - PASS: CAT24M01 EEPROM",
        "",
        "Shimmer model:",
        " - WS_TEST_0006 - PASS",
        "      Name: Verisense IMU (SR61-5-0)",
        "      Manufacturing Order|MAC: 26011401|DE63",
        "      Advertising Prefix: Verisense",
        "      Passkey ID: 00 (No Passkey)",
        "      Passkey: 0xFFFFFFFFFFFF",
        "",
        "Battery:",
        " - WS_TEST_0007 - PASS: VBatt = 4115mV (3700-4400mV)",
        " - WS_TEST_0009 - PASS: VD6283TX Light sensor (70.0 Lux, CCT: 2964 K)",
        " - WS_TEST_0010 - MLX90640 Thermal sensor test not applicable for this model",
        "TWIM0:",
        " - WS_TEST_0011 - MAX32674C Algorithm hub not applicable for this model",
        " - WS_TEST_0012 - MAX86176 Pulse oximeter not applicable for this model",
        " - WS_TEST_0013 - LIS2DW12 Accelerometer not applicable for this model",
        "",
        "SPIM2:",
        " - WS_TEST_0014 - PASS: LSM6DSV (25° C)",
        " - WS_TEST_0015 - PASS: LIS2MDL (24° C)",
        "SPIM3:",
        " - WS_TEST_0016 - PASS: Main flash test",
        "      Manufacturer = TOSHIBA",
        "      Model = TC58CYG2S0HRAIJ",
        "      Size = 512 MB",
        " - WS_TEST_0017 - STF1 Flash test not applicable for this model",
        " - WS_TEST_0018 - STF2 Flash test not applicable for this model",
        "",
        "Overall Result = PASS",
        "//***************************** TEST END *************************************//",
    ])
}

/// Before v2.00.012 the USB test was 0003, the EEPROM 0004 and the battery 0006.
fn legacy_numbering_report() -> String {
    crlf(&[
        "//*** TEST START ***//",
        "Firmware version: v2.00.009",
        "MCU:",
        " - WS_TEST_0001 - PASS: VCore = 1801mV (1750-1850mV)",
        " - WS_TEST_0002 - PASS: Temperature = 25° C",
        "I/O status:",
        " - WS_TEST_0003 - USB power good: Yes",
        "TWIM1 (part 1):",
        " - WS_TEST_0004 - PASS: CAT24M01 EEPROM",
        "Battery:",
        " - WS_TEST_0006 - FAIL: VBatt = 483mV (3700-4400mV)",
        "Overall Result = FAIL (0x00000020)",
        "//*** TEST END ***//",
    ])
}

/// A report of one line, between the banners.
fn framed_line(line: &str) -> String {
    crlf(&["//*** TEST START ***//", line, "//*** TEST END ***//"])
}

/// The LF crystal's WARNING as the firmware words it now, short enough for its 128-byte buffer.
const SHORTENED_LF_WARNING: &str = " - WS_TEST_0003 - WARNING: LF crystal error = +49.3 ppm (+4.2 s/day) - expected for this HW rev (warn limit +/-100.0 ppm, LFCLK src=Xtal)";

/// A capture from firmware whose WARNING overran the buffer, which lost its CRLF, so the next
/// section's heading ran on.
const GLUED_WARNING: &str = " - WS_TEST_0003 - WARNING: LF crystal error = +49.3 ppm (+4.2 s/day) - expected for this hardware revision (undersized crystal load caps), not a I/O status:";

const GLUED_TEST_LINES: &str =
    " - WS_TEST_0017 - PASS: STF1 Flash test - WS_TEST_0018 - PASS: STF2 Flash test";

const NAND_HEALTH_SKIPPED: &str = " - WS_TEST_0021 - WARNING: NAND health test skipped - needs fully erased flash (erase all logged data first)";

fn some(s: &str) -> Option<String> {
    Some(s.to_string())
}

fn n(key: &'static str, value: f64) -> (&'static str, Value) {
    (key, Value::Number(value))
}

fn s(key: &'static str, value: &str) -> (&'static str, Value) {
    (key, Value::Text(value.to_string()))
}

fn result(id: u8, test: Test, verdict: Verdict, values: Record, detail: &[&str]) -> TestResult {
    TestResult {
        id: Some(id),
        test: Some(test),
        verdict,
        values,
        detail: detail.iter().map(|d| d.to_string()).collect(),
    }
}

/// A report whose banners came, and nothing else.
fn framed() -> FactoryTestReport {
    FactoryTestReport {
        started: true,
        complete: true,
        firmware: None,
        temperature_range_c: None,
        mcu: Mcu::default(),
        model: None,
        tests: Vec::new(),
        verdict: FactoryTestVerdict::None,
        failure_mask: 0,
        unread: Vec::new(),
        split: Vec::new(),
    }
}

fn version(major: u8, minor: u8, internal: u16) -> Option<FirmwareVersion> {
    Some(FirmwareVersion {
        major,
        minor,
        internal,
    })
}

fn hardware(major: u8, minor: u8) -> HardwareVersion {
    HardwareVersion { major, minor }
}

fn vcore(mv: f64) -> TestResult {
    result(
        1,
        Test::Vcore,
        Verdict::Pass,
        vec![
            n("vcore_mv", mv),
            n("limit_low_mv", 1750.0),
            n("limit_high_mv", 1850.0),
        ],
        &[&format!("PASS: VCore = {}mV (1750-1850mV)", mv)],
    )
}

fn mcu_temperature(c: f64) -> TestResult {
    result(
        2,
        Test::McuTemperature,
        Verdict::Pass,
        vec![n("temperature_c", c)],
        &[&format!("PASS: Temperature = {}° C", c)],
    )
}

fn usb_power_good(id: u8) -> TestResult {
    result(
        id,
        Test::UsbPowerGood,
        Verdict::Info,
        vec![n("usb_power_good", 1.0)],
        &["USB power good: Yes"],
    )
}

fn not_applicable(id: u8, test: Test, line: &str) -> TestResult {
    result(id, test, Verdict::NotApplicable, vec![], &[line])
}

/// The one test a line's report holds.
fn one(line: &str) -> TestResult {
    let report = FactoryTestReport::parse(&framed_line(line));
    assert_eq!(report.tests.len(), 1, "{}", line);
    assert!(report.unread.is_empty(), "{}: {:?}", line, report.unread);
    report.tests[0].clone()
}

#[test]
fn the_sr68_bench_report_is_read_test_by_test_as_the_firmware_printed_it() {
    let report = FactoryTestReport::parse(&sr68_report());
    let expected = FactoryTestReport {
        firmware: version(2, 0, 24),
        temperature_range_c: Some((10.0, 40.0)),
        mcu: Mcu {
            mac_id: some("D3E73E4795BC"),
            device_id: some("0x736FE67FC7AC4A35"),
            part: some("00052840"),
            variant: some("AAD0"),
            last_reset: Some(0),
            last_reset_reasons: some("power-on/brownout"),
            boot_count: Some(57),
        },
        model: Some(Model {
            name: some("Verisense Pulse+"),
            hardware: Some(hardware(68, 9)),
            hardware_internal: Some(0),
            manufacturing_order_number: some("25112101"),
            mac_id_short: some("95BC"),
            advertising_prefix: some("Verisense"),
            passkey_id: some("00"),
            passkey_kind: some("No Passkey"),
        }),
        tests: vec![
            vcore(1819.0),
            mcu_temperature(25.0),
            result(
                3,
                Test::LfCrystal,
                Verdict::Warning,
                vec![
                    n("error_ppm", 42.1),
                    n("drift_s_per_day", 3.6),
                    n("limit_ppm", 100.0),
                    s("lfclk_source", "Xtal"),
                ],
                &["WARNING: LF crystal error = +42.1 ppm (+3.6 s/day) - expected for this hardware revision (undersized crystal load caps), not a fault (warn limit +/-100.0 ppm, LFCLK src=Xtal)"],
            ),
            usb_power_good(4),
            result(5, Test::Eeprom, Verdict::Pass, vec![], &["PASS: CAT24M01 EEPROM"]),
            result(
                6,
                Test::ShimmerModel,
                Verdict::Pass,
                vec![],
                &[
                    "PASS",
                    "Name: Verisense Pulse+ (SR68-9-0)",
                    "Manufacturing Order|MAC: 25112101|95BC",
                    "Advertising Prefix: Verisense",
                    "Passkey ID: 00 (No Passkey)",
                ],
            ),
            // No charge printed: it is printed only while not charging, and no cell is fitted.
            result(
                7,
                Test::BatteryVoltage,
                Verdict::Fail,
                vec![
                    n("vbatt_mv", 483.0),
                    n("limit_low_mv", 3700.0),
                    n("limit_high_mv", 4400.0),
                ],
                &["FAIL: VBatt = 483mV (3700-4400mV)"],
            ),
            result(
                8,
                Test::BatteryCharger,
                Verdict::Info,
                vec![s("charger_status", "Charging complete")],
                &["Charger status: Charging complete"],
            ),
            result(
                9,
                Test::LightSensor,
                Verdict::Pass,
                vec![
                    n("lux", 350.0),
                    n("cct_k", 3933.0),
                    s("flicker", "detected"),
                    n("flicker_hz", 100.0),
                    n("flicker_modulation_pct", 12.0),
                ],
                &["PASS: VD6283TX Light sensor (350.0 Lux, CCT: 3933 K) (Flicker: 100.0 Hz, 12% mod)"],
            ),
            result(
                10,
                Test::ThermalSensor,
                Verdict::Pass,
                vec![n("ambient_c", 26.0), n("object_c", 26.0)],
                &["PASS: MLX90640 Thermal sensor (Ambient = 26° C, Object = 26° C)"],
            ),
            result(
                11,
                Test::AlgorithmHub,
                Verdict::Pass,
                vec![s("hub_firmware", "50.4.4")],
                &["PASS: MAX32674C Algorithm hub detected (v50.4.4)"],
            ),
            result(
                12,
                Test::PulseOximeter,
                Verdict::Fail,
                vec![s("fail_reason", "Chip not detected")],
                &["FAIL: MAX86176 Pulse oximeter - Chip not detected"],
            ),
            result(
                13,
                Test::Accelerometer,
                Verdict::Pass,
                vec![n("temperature_c", 25.0)],
                &["PASS: LIS2DW12 Accelerometer (25° C)"],
            ),
            result(
                14,
                Test::Imu,
                Verdict::Pass,
                vec![n("temperature_c", 25.0)],
                &["PASS: LSM6DSV (25° C)"],
            ),
        ],
        verdict: FactoryTestVerdict::Fail,
        failure_mask: 0x0000_0840,
        ..framed()
    };
    assert_eq!(report, expected);
    assert_eq!(report.numbering(), Some(Numbering::Current));
}

#[test]
fn the_sr68_bench_reports_mask_names_the_battery_and_the_pulse_oximeter() {
    let report = FactoryTestReport::parse(&sr68_report());
    assert!(report.started && report.complete);
    assert_eq!(report.verdict, FactoryTestVerdict::Fail);
    assert_eq!(report.failure_mask, 0x0000_0840);
    // Bits 6 and 11: WS_TEST_0007 and WS_TEST_0012 (the doc's §2).
    assert_eq!(
        report.failed(),
        vec![
            (7, Some(Test::BatteryVoltage)),
            (12, Some(Test::PulseOximeter))
        ]
    );
    assert_eq!(report.numbering(), Some(Numbering::Current));
    assert!(report.unread.is_empty());
    assert_eq!(
        report.test(Test::BatteryVoltage).map(|t| t.verdict),
        Some(Verdict::Fail)
    );
}

#[test]
fn the_sr61_report_passes_with_the_tests_its_board_lacks_not_applicable() {
    let report = FactoryTestReport::parse(&sr61_report());
    let expected = FactoryTestReport {
        temperature_range_c: Some((10.0, 40.0)),
        mcu: Mcu {
            mac_id: some("CC8B6F80DE63"),
            device_id: some("0x48EEEE365C9ABEEB"),
            part: some("00052840"),
            variant: some("AAD0"),
            last_reset: Some(0),
            last_reset_reasons: some("power-on/brownout"),
            boot_count: Some(57),
        },
        model: Some(Model {
            name: some("Verisense IMU"),
            hardware: Some(hardware(61, 5)),
            hardware_internal: Some(0),
            manufacturing_order_number: some("26011401"),
            mac_id_short: some("DE63"),
            advertising_prefix: some("Verisense"),
            passkey_id: some("00"),
            passkey_kind: some("No Passkey"),
        }),
        tests: vec![
            vcore(1801.0),
            mcu_temperature(25.0),
            result(
                3,
                Test::LfCrystal,
                Verdict::Pass,
                vec![
                    n("error_ppm", 3.1),
                    n("limit_ppm", 25.0),
                    s("lfclk_source", "Xtal"),
                ],
                &["PASS: LF crystal error = +3.1 ppm (limit +/-25.0 ppm, LFCLK src=Xtal)"],
            ),
            usb_power_good(4),
            result(
                5,
                Test::Eeprom,
                Verdict::Pass,
                vec![],
                &["PASS: CAT24M01 EEPROM"],
            ),
            // The passkey's line leaves nothing.
            result(
                6,
                Test::ShimmerModel,
                Verdict::Pass,
                vec![],
                &[
                    "PASS",
                    "Name: Verisense IMU (SR61-5-0)",
                    "Manufacturing Order|MAC: 26011401|DE63",
                    "Advertising Prefix: Verisense",
                    "Passkey ID: 00 (No Passkey)",
                ],
            ),
            result(
                7,
                Test::BatteryVoltage,
                Verdict::Pass,
                vec![
                    n("vbatt_mv", 4115.0),
                    n("limit_low_mv", 3700.0),
                    n("limit_high_mv", 4400.0),
                ],
                &["PASS: VBatt = 4115mV (3700-4400mV)"],
            ),
            result(
                9,
                Test::LightSensor,
                Verdict::Pass,
                vec![n("lux", 70.0), n("cct_k", 2964.0)],
                &["PASS: VD6283TX Light sensor (70.0 Lux, CCT: 2964 K)"],
            ),
            not_applicable(
                10,
                Test::ThermalSensor,
                "MLX90640 Thermal sensor test not applicable for this model",
            ),
            not_applicable(
                11,
                Test::AlgorithmHub,
                "MAX32674C Algorithm hub not applicable for this model",
            ),
            not_applicable(
                12,
                Test::PulseOximeter,
                "MAX86176 Pulse oximeter not applicable for this model",
            ),
            not_applicable(
                13,
                Test::Accelerometer,
                "LIS2DW12 Accelerometer not applicable for this model",
            ),
            result(
                14,
                Test::Imu,
                Verdict::Pass,
                vec![n("temperature_c", 25.0)],
                &["PASS: LSM6DSV (25° C)"],
            ),
            result(
                15,
                Test::Magnetometer,
                Verdict::Pass,
                vec![n("temperature_c", 24.0)],
                &["PASS: LIS2MDL (24° C)"],
            ),
            result(
                16,
                Test::LongTermFlash,
                Verdict::Pass,
                vec![
                    s("manufacturer", "TOSHIBA"),
                    s("model", "TC58CYG2S0HRAIJ"),
                    n("size_mb", 512.0),
                ],
                &[
                    "PASS: Main flash test",
                    "Manufacturer = TOSHIBA",
                    "Model = TC58CYG2S0HRAIJ",
                    "Size = 512 MB",
                ],
            ),
            not_applicable(
                17,
                Test::ShortTermFlash1,
                "STF1 Flash test not applicable for this model",
            ),
            not_applicable(
                18,
                Test::ShortTermFlash2,
                "STF2 Flash test not applicable for this model",
            ),
        ],
        verdict: FactoryTestVerdict::Pass,
        ..framed()
    };
    assert_eq!(report, expected);
    assert_eq!(report.numbering(), None);
    assert!(report.failed().is_empty());
}

#[test]
fn the_passkey_printed_under_the_model_is_kept_nowhere() {
    let report = FactoryTestReport::parse(&sr61_report());
    assert!(!format!("{:?}", report).contains("0xFFFFFFFFFFFF"));
    // A passkey that is set prints as its six characters.
    let set = sr61_report().replace("0xFFFFFFFFFFFF", "482913");
    let report = FactoryTestReport::parse(&set);
    assert!(!format!("{:?}", report).contains("482913"));
    assert!(report.unread.is_empty());
}

#[test]
fn a_report_from_before_v2_00_010_reads_by_its_words_and_its_mask_by_its_own_numbers() {
    let report = FactoryTestReport::parse(&legacy_numbering_report());
    let expected = FactoryTestReport {
        firmware: version(2, 0, 9),
        tests: vec![
            vcore(1801.0),
            mcu_temperature(25.0),
            // 0003 is the USB test here, not the LF crystal.
            usb_power_good(3),
            result(
                4,
                Test::Eeprom,
                Verdict::Pass,
                vec![],
                &["PASS: CAT24M01 EEPROM"],
            ),
            result(
                6,
                Test::BatteryVoltage,
                Verdict::Fail,
                vec![
                    n("vbatt_mv", 483.0),
                    n("limit_low_mv", 3700.0),
                    n("limit_high_mv", 4400.0),
                ],
                &["FAIL: VBatt = 483mV (3700-4400mV)"],
            ),
        ],
        verdict: FactoryTestVerdict::Fail,
        failure_mask: 0x0000_0020,
        ..framed()
    };
    assert_eq!(report, expected);
    assert_eq!(report.numbering(), Some(Numbering::Legacy));
    // Bit 5 is number 6, the battery in this report: the Shimmer model now.
    assert_eq!(report.failed(), vec![(6, Some(Test::BatteryVoltage))]);
}

#[test]
fn the_lf_crystals_shortened_warning_is_read_with_its_drift_and_limit() {
    let report = FactoryTestReport::parse(&framed_line(SHORTENED_LF_WARNING));
    let expected = FactoryTestReport {
        tests: vec![result(
            3,
            Test::LfCrystal,
            Verdict::Warning,
            vec![
                n("error_ppm", 49.3),
                n("drift_s_per_day", 4.2),
                n("limit_ppm", 100.0),
                s("lfclk_source", "Xtal"),
            ],
            &["WARNING: LF crystal error = +49.3 ppm (+4.2 s/day) - expected for this HW rev (warn limit +/-100.0 ppm, LFCLK src=Xtal)"],
        )],
        ..framed()
    };
    assert_eq!(report, expected);
}

#[test]
fn a_warning_that_overran_the_firmwares_buffer_is_split_from_the_heading_run_on_to_it() {
    let text = crlf(&[
        "//*** TEST START ***//",
        " - WS_TEST_0001 - PASS: VCore = 1819mV (1750-1850mV)",
        " - WS_TEST_0002 - PASS: Temperature = 29° C",
        GLUED_WARNING,
        " - WS_TEST_0004 - USB power good: Yes",
        "//*** TEST END ***//",
    ]);
    let report = FactoryTestReport::parse(&text);
    let expected = FactoryTestReport {
        tests: vec![
            vcore(1819.0),
            mcu_temperature(29.0),
            // Its limit and source were lost with the end of the line.
            result(
                3,
                Test::LfCrystal,
                Verdict::Warning,
                vec![n("error_ppm", 49.3), n("drift_s_per_day", 4.2)],
                &["WARNING: LF crystal error = +49.3 ppm (+4.2 s/day) - expected for this hardware revision (undersized crystal load caps), not a"],
            ),
            usb_power_good(4),
        ],
        split: vec![GLUED_WARNING.to_string()],
        ..framed()
    };
    assert_eq!(report, expected);
    assert_eq!(GLUED_WARNING.find("I/O status:"), Some(145));
}

#[test]
fn two_test_lines_glued_into_one_are_read_as_two() {
    let report = FactoryTestReport::parse(&framed_line(GLUED_TEST_LINES));
    let expected = FactoryTestReport {
        tests: vec![
            result(
                17,
                Test::ShortTermFlash1,
                Verdict::Pass,
                vec![],
                &["PASS: STF1 Flash test"],
            ),
            result(
                18,
                Test::ShortTermFlash2,
                Verdict::Pass,
                vec![],
                &["PASS: STF2 Flash test"],
            ),
        ],
        split: vec![GLUED_TEST_LINES.to_string()],
        ..framed()
    };
    assert_eq!(report, expected);
    assert_eq!(GLUED_TEST_LINES.find(" - WS_TEST_0018"), Some(39));
}

#[test]
fn the_nand_health_tests_progress_dots_are_dropped_and_its_counters_read() {
    let text = crlf(&[
        "//*** TEST START ***//",
        "SPIM3:",
        " - WS_TEST_0016 - PASS: Main flash test",
        "      Manufacturer = TOSHIBA",
        "      Model = TC58CYG2S0HRAIJ",
        "      Size = 512 MB",
        "      NAND health: testing........................",
        "..........",
        " - WS_TEST_0021 - PASS: NAND health test",
        "      Bad-block census = 3 of 2048 (limit 40)",
        "      Stress = 16 blocks / 1024 page checks (0 sampled blocks skipped bad)",
        "      Corrupt pages = 0, unstable pages = 0, erase/write fails = 0/0",
        "//*** TEST END ***//",
    ]);
    let report = FactoryTestReport::parse(&text);
    let expected = FactoryTestReport {
        tests: vec![
            result(
                16,
                Test::LongTermFlash,
                Verdict::Pass,
                vec![
                    s("manufacturer", "TOSHIBA"),
                    s("model", "TC58CYG2S0HRAIJ"),
                    n("size_mb", 512.0),
                ],
                &[
                    "PASS: Main flash test",
                    "Manufacturer = TOSHIBA",
                    "Model = TC58CYG2S0HRAIJ",
                    "Size = 512 MB",
                ],
            ),
            result(
                21,
                Test::NandHealth,
                Verdict::Pass,
                vec![
                    n("bad_blocks", 3.0),
                    n("total_blocks", 2048.0),
                    n("bad_block_limit", 40.0),
                    n("stress_blocks", 16.0),
                    n("page_checks", 1024.0),
                    n("blocks_skipped_bad", 0.0),
                    n("corrupt_pages", 0.0),
                    n("unstable_pages", 0.0),
                    n("erase_fails", 0.0),
                    n("write_fails", 0.0),
                ],
                &[
                    "PASS: NAND health test",
                    "Bad-block census = 3 of 2048 (limit 40)",
                    "Stress = 16 blocks / 1024 page checks (0 sampled blocks skipped bad)",
                    "Corrupt pages = 0, unstable pages = 0, erase/write fails = 0/0",
                ],
            ),
        ],
        ..framed()
    };
    assert_eq!(report, expected);
}

#[test]
fn the_nand_health_tests_read_timing_is_read_where_the_firmware_prints_it() {
    let text = crlf(&[
        "//*** TEST START ***//",
        " - WS_TEST_0021 - FAIL: NAND health test",
        "      Bad-block census = 6 of 4096 (limit 81)",
        "      Stress = 16 blocks / 1024 page checks (1 sampled blocks skipped bad)",
        "      Corrupt pages = 0, unstable pages = 3, erase/write fails = 0/1",
        "      Read timing = 32 MHz, RXDELAY 1",
        "//*** TEST END ***//",
    ]);
    let report = FactoryTestReport::parse(&text);
    let health = report.test(Test::NandHealth).unwrap();
    assert_eq!(health.verdict, Verdict::Fail);
    assert_eq!(
        health.values,
        vec![
            n("bad_blocks", 6.0),
            n("total_blocks", 4096.0),
            n("bad_block_limit", 81.0),
            n("stress_blocks", 16.0),
            n("page_checks", 1024.0),
            n("blocks_skipped_bad", 1.0),
            n("corrupt_pages", 0.0),
            n("unstable_pages", 3.0),
            n("erase_fails", 0.0),
            n("write_fails", 1.0),
            n("read_timing_mhz", 32.0),
            n("rx_delay", 1.0),
        ]
    );
    assert!(report.unread.is_empty());
}

#[test]
fn an_led_tests_walk_is_its_text_and_gives_no_values() {
    let text = crlf(&[
        "//*** TEST START ***//",
        "LED test (WS_TEST_0019):",
        " - All LEDs off",
        " - Left Red LED on",
        " - Left Green LED on",
        "LED test (WS_TEST_0020):",
        " - Right Red LED on",
        " - All LEDs off",
        " - WS_TEST_0001 - PASS: VCore = 1819mV (1750-1850mV)",
        "Overall Result = PASS",
        "//*** TEST END ***//",
    ]);
    let report = FactoryTestReport::parse(&text);
    let expected = FactoryTestReport {
        tests: vec![
            result(
                19,
                Test::StatusLed,
                Verdict::Info,
                vec![],
                &["All LEDs off", "Left Red LED on", "Left Green LED on"],
            ),
            result(
                20,
                Test::BatteryLed,
                Verdict::Info,
                vec![],
                &["Right Red LED on", "All LEDs off"],
            ),
            vcore(1819.0),
        ],
        verdict: FactoryTestVerdict::Pass,
        ..framed()
    };
    assert_eq!(report, expected);
}

#[test]
fn an_led_test_on_its_own_line_not_applicable_is_the_status_leds() {
    let line = " - WS_TEST_0019 - RGB LED test not applicable for this model";
    let report = FactoryTestReport::parse(&framed_line(line));
    let expected = FactoryTestReport {
        tests: vec![not_applicable(
            19,
            Test::StatusLed,
            "RGB LED test not applicable for this model",
        )],
        ..framed()
    };
    assert_eq!(report, expected);
}

#[test]
fn the_nand_health_test_skipped_on_flash_not_erased_is_a_warning() {
    let report = FactoryTestReport::parse(&framed_line(NAND_HEALTH_SKIPPED));
    let expected = FactoryTestReport {
        tests: vec![result(
            21,
            Test::NandHealth,
            Verdict::Warning,
            vec![],
            &["WARNING: NAND health test skipped - needs fully erased flash (erase all logged data first)"],
        )],
        ..framed()
    };
    assert_eq!(report, expected);
}

#[test]
fn a_report_cut_short_after_the_model_test_has_no_overall_result() {
    // The firmware goes on after a blank board's model test to its Overall Result and TEST END
    // lines (ShimFactoryTest_run); this report was cut short before them.
    let text = crlf(&[
        "//*** TEST START ***//",
        "Firmware version: v2.00.024",
        "Shimmer model:",
        " - WS_TEST_0006 - FAIL: production config not set",
    ]);
    let report = FactoryTestReport::parse(&text);
    let expected = FactoryTestReport {
        complete: false,
        firmware: version(2, 0, 24),
        tests: vec![result(
            6,
            Test::ShimmerModel,
            Verdict::Fail,
            vec![],
            &["FAIL: production config not set"],
        )],
        ..framed()
    };
    assert_eq!(report, expected);
    assert_eq!(report.numbering(), Some(Numbering::Current));
    assert!(report.failed().is_empty());
}

#[test]
fn a_blank_boards_report_ends_at_the_model_test_with_its_bit_set() {
    // As the firmware prints it: the model test fails before its heading, and the report goes on
    // to its Overall Result; the MCU's ID and part lines end in a line feed alone
    // (FactoryTest_printMcuDetails).
    let text = [
        "//**************************** TEST START ************************************//\r\n",
        "Firmware version: v2.01.003\r\n",
        "INFO: Temperature pass range set to 10-40° C\r\n",
        "\r\n",
        "MCU:\r\n",
        " - MAC ID: E1C2A3B4C5D6\r\n",
        "   Device ID: 0x1A2B3C4D5E6F7081\n",
        "   Part: 00052840, Variant: AAD0\n",
        "   Last reset: 0x05 RESETPIN SREQ, boot count = 3\r\n",
        " - WS_TEST_0001 - PASS: VCore = 1801mV (1750-1850mV)\r\n",
        " - WS_TEST_0002 - PASS: Temperature = 24° C\r\n",
        " - WS_TEST_0003 - PASS: LF crystal error = -1.4 ppm (limit +/-25.0 ppm, LFCLK src=Xtal)\r\n",
        "I/O status:\r\n",
        " - WS_TEST_0004 - USB power good: No\r\n",
        "\r\n",
        "TWIM1 (part 1):\r\n",
        " - WS_TEST_0005 - PASS: CAT24M01 EEPROM\r\n",
        "\r\n",
        " - WS_TEST_0006 - FAIL: production config not set\r\n",
        "\r\n",
        "Overall Result = FAIL (0x00000020)\r\n",
        "//***************************** TEST END *************************************//\r\n",
    ]
    .concat();
    let report = FactoryTestReport::parse(&text);
    assert!(report.started && report.complete);
    assert_eq!(report.firmware, version(2, 1, 3));
    assert_eq!(
        report.mcu,
        Mcu {
            mac_id: some("E1C2A3B4C5D6"),
            device_id: some("0x1A2B3C4D5E6F7081"),
            part: some("00052840"),
            variant: some("AAD0"),
            last_reset: Some(0x05),
            last_reset_reasons: some("RESETPIN SREQ"),
            boot_count: Some(3),
        }
    );
    assert_eq!(report.model, None);
    assert_eq!(
        report.test(Test::LfCrystal).unwrap().values,
        vec![
            n("error_ppm", -1.4),
            n("limit_ppm", 25.0),
            s("lfclk_source", "Xtal")
        ]
    );
    assert_eq!(
        report.test(Test::UsbPowerGood).unwrap().values,
        vec![n("usb_power_good", 0.0)]
    );
    assert_eq!(
        report.test(Test::ShimmerModel).unwrap().verdict,
        Verdict::Fail
    );
    assert_eq!(report.tests.len(), 6);
    assert_eq!(report.verdict, FactoryTestVerdict::Fail);
    assert_eq!(report.failed(), vec![(6, Some(Test::ShimmerModel))]);
    assert!(report.unread.is_empty() && report.split.is_empty());
}

#[test]
fn a_test_the_reader_does_not_know_is_kept_with_its_number_verdict_and_text() {
    let report = FactoryTestReport::parse(&framed_line(
        " - WS_TEST_0027 - PASS: Widget check (Foo = 12 bar)",
    ));
    let expected = FactoryTestReport {
        tests: vec![TestResult {
            id: Some(27),
            test: None,
            verdict: Verdict::Pass,
            values: vec![],
            detail: vec!["PASS: Widget check (Foo = 12 bar)".to_string()],
        }],
        ..framed()
    };
    assert_eq!(report, expected);
}

#[test]
fn a_line_the_reader_does_not_know_is_kept_as_it_came() {
    let report = FactoryTestReport::parse(&framed_line("Some brand new section nobody has seen"));
    let expected = FactoryTestReport {
        unread: vec!["Some brand new section nobody has seen".to_string()],
        ..framed()
    };
    assert_eq!(report, expected);
}

#[test]
fn the_degree_sign_is_read_however_it_reached_the_host() {
    // UTF-8, UTF-8 read as Latin-1, the replacement character: each read as the sign.
    for sign in ["°", "Â°", "\u{FFFD}"] {
        let line = format!(" - WS_TEST_0002 - PASS: Temperature = 25{} C", sign);
        let report = FactoryTestReport::parse(&framed_line(&line));
        let expected = FactoryTestReport {
            tests: vec![mcu_temperature(25.0)],
            ..framed()
        };
        assert_eq!(report, expected, "{:?}", sign);
    }
    // Dropped, as a host keeping ASCII alone drops the firmware's byte 0xB0: the values stay.
    assert_eq!(
        one(" - WS_TEST_0002 - PASS: Temperature = 25 C").values,
        vec![n("temperature_c", 25.0)]
    );
    assert_eq!(
        one(" - WS_TEST_0014 - PASS: LSM6DSV (31 C)").values,
        vec![n("temperature_c", 31.0)]
    );
    assert_eq!(
        one(" - WS_TEST_0010 - PASS: MLX90640 Thermal sensor (Ambient = 27Â° C, Object = 33 C)")
            .values,
        vec![n("ambient_c", 27.0), n("object_c", 33.0)]
    );
}

#[test]
fn text_that_is_no_report_reads_as_a_report_not_started() {
    for text in ["", "   ", "not a report at all", " binary"] {
        let report = FactoryTestReport::parse(text);
        assert!(!report.started && !report.complete, "{:?}", text);
        assert_eq!(report.verdict, FactoryTestVerdict::None);
        assert!(report.tests.is_empty() && report.model.is_none());
        let unread: Vec<String> = Some(text.trim_end())
            .filter(|t| !t.is_empty())
            .map(str::to_string)
            .into_iter()
            .collect();
        assert_eq!(report.unread, unread, "{:?}", text);
    }
    assert_eq!(
        FactoryTestReport::parse(""),
        FactoryTestReport {
            started: false,
            complete: false,
            ..framed()
        }
    );
}

#[test]
fn a_second_generation_boards_leds_take_their_verdicts_after_both_walks() {
    // FactoryTest_testLeds on a second-generation board: each step narrated, then what the colour
    // sensor read, and once both LEDs are walked, each LED's verdict on its own test line.
    let walks = [
        "LED test (WS_TEST_0019):",
        " - All LEDs off",
        " - All LEDs off - colour sensor R=9100 G=12000 B=8800",
        " - Left Red LED on",
        " - Left Red LED - colour sensor R=310000 G=15000 B=9900",
        " - Left Green LED on",
        " - Left Green LED - colour sensor R=12000 G=402000 B=30000",
        " - Left Blue LED on",
        " - Left Blue LED - colour sensor R=9800 G=26000 B=355000",
        "LED test (WS_TEST_0020):",
        " - Right Red LED on",
        " - Right Red LED - colour sensor R=298000 G=14000 B=9500",
        " - Right Green LED on",
        " - Right Green LED - colour sensor R=11800 G=13100 B=9000",
        " - Right Blue LED on",
        " - Right Blue LED - colour sensor R=9700 G=25000 B=349000",
        " - All LEDs off",
        " - All LEDs off - colour sensor R=9050 G=12100 B=8700",
        " - All LEDs on",
        " - All LEDs on - colour sensor R=600000 G=700000 B=650000",
        " - All LEDs off - colour sensor R=9000 G=12000 B=8750",
    ];
    let mut lines = vec!["//*** TEST START ***//"];
    lines.extend(walks);
    lines.extend([
        " - WS_TEST_0019 - PASS: left LED red, green and blue lit (colour sensor)",
        " - WS_TEST_0020 - FAIL: right LED green dim (rose 1100)",
        "",
        "Overall Result = FAIL (0x00080000)",
        "//*** TEST END ***//",
    ]);
    let report = FactoryTestReport::parse(&crlf(&lines));
    let walked = |from: usize, to: usize, verdict_line: &str| -> Vec<String> {
        walks[from..to]
            .iter()
            .map(|l| l.trim().trim_start_matches("- ").to_string())
            .chain([verdict_line.to_string()])
            .collect()
    };
    assert_eq!(report.tests.len(), 2);
    assert_eq!(report.tests[0].id, Some(19));
    assert_eq!(report.tests[0].test, Some(Test::StatusLed));
    assert_eq!(report.tests[0].verdict, Verdict::Pass);
    assert!(report.tests[0].values.is_empty());
    assert_eq!(
        report.tests[0].detail,
        walked(
            1,
            9,
            "PASS: left LED red, green and blue lit (colour sensor)"
        )
    );
    assert_eq!(report.tests[1].id, Some(20));
    assert_eq!(report.tests[1].test, Some(Test::BatteryLed));
    assert_eq!(report.tests[1].verdict, Verdict::Fail);
    assert_eq!(
        report.tests[1].detail,
        walked(10, walks.len(), "FAIL: right LED green dim (rose 1100)")
    );
    assert_eq!(report.failed(), vec![(20, Some(Test::BatteryLed))]);
    assert!(report.unread.is_empty());

    // Uncovered, the sensor cannot judge: the cover hint, then a WARNING each, the bits clear.
    let mut lines = vec!["//*** TEST START ***//"];
    lines.extend(walks);
    lines.extend([
        " - All LEDs: cover the unit, or lay it face down on a white surface, for the colour sensor to judge them",
        " - WS_TEST_0019 - WARNING - not judged: no LED light reached the colour sensor; judge the left LED by eye",
        " - WS_TEST_0020 - WARNING - not judged: no LED light reached the colour sensor; judge the right LED by eye",
        "Overall Result = PASS",
        "//*** TEST END ***//",
    ]);
    let report = FactoryTestReport::parse(&crlf(&lines));
    let verdicts: Vec<_> = report.tests.iter().map(|t| (t.test, t.verdict)).collect();
    assert_eq!(
        verdicts,
        vec![
            (Some(Test::StatusLed), Verdict::Warning),
            (Some(Test::BatteryLed), Verdict::Warning)
        ]
    );
    assert!(report.unread.is_empty());
}

#[test]
fn led_tests_a_board_has_not_are_read_from_their_headings() {
    // FactoryTest_testLeds on a board without the LEDs, then on a first-generation board, which
    // walks one LED for the operator to judge.
    let report = FactoryTestReport::parse(&crlf(&[
        "//*** TEST START ***//",
        "LED test (WS_TEST_0019): Not applicable for this model",
        "LED test (WS_TEST_0020): Not applicable for this model",
        "//*** TEST END ***//",
    ]));
    let heading_not_applicable = |id: u8, test: Test| {
        result(
            id,
            test,
            Verdict::NotApplicable,
            vec![],
            &["Not applicable for this model"],
        )
    };
    assert_eq!(
        report.tests,
        vec![
            heading_not_applicable(19, Test::StatusLed),
            heading_not_applicable(20, Test::BatteryLed)
        ]
    );

    let report = FactoryTestReport::parse(&crlf(&[
        "//*** TEST START ***//",
        "LED test (WS_TEST_0019):",
        " - All LEDs off",
        " - Red LED on",
        " - Green LED on",
        " - Blue LED on",
        " - All LEDs on",
        "LED test (WS_TEST_0020): Not applicable for this model",
        "//*** TEST END ***//",
    ]));
    assert_eq!(
        report.tests,
        vec![
            result(
                19,
                Test::StatusLed,
                Verdict::Info,
                vec![],
                &[
                    "All LEDs off",
                    "Red LED on",
                    "Green LED on",
                    "Blue LED on",
                    "All LEDs on"
                ],
            ),
            heading_not_applicable(20, Test::BatteryLed),
        ]
    );
    assert!(report.unread.is_empty());
}

#[test]
fn each_line_the_firmware_prints_is_read_with_its_verdict_and_values() {
    use Test::*;
    use Verdict::*;
    let cases: Vec<(&str, Test, Verdict, Record)> = vec![
        (
            " - WS_TEST_0003 - FAIL: LF crystal error = +812.4 ppm (limit +/-100.0 ppm, LFCLK src=Xtal)",
            LfCrystal,
            Fail,
            vec![n("error_ppm", 812.4), n("limit_ppm", 100.0), s("lfclk_source", "Xtal")],
        ),
        (
            " - WS_TEST_0003 - FAIL: LF crystal error not measurable (gate timeout, LFCLK src=RC)",
            LfCrystal,
            Fail,
            vec![s("lfclk_source", "RC"), s("not_measurable", "gate timeout")],
        ),
        (
            " - WS_TEST_0004 - USB not applicable for this model",
            UsbPowerGood,
            NotApplicable,
            vec![],
        ),
        (
            " - WS_TEST_0007 - PASS: VBatt = 4012mV (3700-4400mV), 85%",
            BatteryVoltage,
            Pass,
            vec![
                n("vbatt_mv", 4012.0),
                n("limit_low_mv", 3700.0),
                n("limit_high_mv", 4400.0),
                n("percentage", 85.0),
            ],
        ),
        (
            " - WS_TEST_0008 - Battery charger test not applicable for this model",
            BatteryCharger,
            NotApplicable,
            vec![],
        ),
        (
            " - WS_TEST_0009 - FAIL: VD6283TX Light sensor - Chip not detected",
            LightSensor,
            Fail,
            vec![s("fail_reason", "Chip not detected")],
        ),
        (
            " - WS_TEST_0009 - FAIL: VD6283TX Light sensor (0.0 Lux, CCT: 0 K) - R, G and B read 0",
            LightSensor,
            Fail,
            vec![n("lux", 0.0), n("cct_k", 0.0), s("fail_reason", "R, G and B read 0")],
        ),
        (
            " - WS_TEST_0009 - PASS: VD6283TX Light sensor (120.3 Lux, CCT: 3200 K) (Flicker: link OK, none detected)",
            LightSensor,
            Pass,
            vec![n("lux", 120.3), n("cct_k", 3200.0), s("flicker", "none detected")],
        ),
        (
            " - WS_TEST_0009 - FAIL: VD6283TX Light sensor (412.5 Lux, CCT: 4100 K) (Flicker: FAIL - no signal, check wiring)",
            LightSensor,
            Fail,
            vec![n("lux", 412.5), n("cct_k", 4100.0), s("flicker", "no signal")],
        ),
        (
            " - WS_TEST_0011 - FAIL: MAX32674C Algorithm hub responding but Incorrect FW (v50.3.0)",
            AlgorithmHub,
            Fail,
            vec![s("hub_firmware", "50.3.0")],
        ),
        (
            " - WS_TEST_0011 - FAIL: MAX32674C Algorithm hub detected but in bootloader mode (firmware not loaded)",
            AlgorithmHub,
            Fail,
            vec![],
        ),
        (
            " - WS_TEST_0012 - FAIL: MAX86176 Pulse oximeter (resolve WS_TEST_0011)",
            PulseOximeter,
            Fail,
            vec![],
        ),
        (
            " - WS_TEST_0012 - PASS: MAX86xxx Pulse oximeter detection",
            PulseOximeter,
            Pass,
            vec![],
        ),
        (
            " - WS_TEST_0013 - FAIL: LIS2DW12 Accelerometer - Signal issue (24° C)",
            Accelerometer,
            Fail,
            vec![s("fail_reason", "Signal issue"), n("temperature_c", 24.0)],
        ),
        (
            " - WS_TEST_0014 - FAIL: LSM6DSV - Temperature issue (45° C)",
            Imu,
            Fail,
            vec![s("fail_reason", "Temperature issue"), n("temperature_c", 45.0)],
        ),
        (
            " - WS_TEST_0014 - PASS: LSM6DS3 IMU detection",
            Imu,
            Pass,
            vec![],
        ),
        (
            " - WS_TEST_0015 - FAIL: LIS2MDL - DRDY/INT issue (-3° C)",
            Magnetometer,
            Fail,
            vec![s("fail_reason", "DRDY/INT issue"), n("temperature_c", -3.0)],
        ),
        (
            " - WS_TEST_0016 - FAIL: Failed to read flash device ID or parameter page",
            LongTermFlash,
            Fail,
            vec![],
        ),
        (
            " - WS_TEST_0021 - FAIL: NAND health test not run (main flash test failed)",
            NandHealth,
            Fail,
            vec![],
        ),
        (
            " - WS_TEST_0022 - PASS: Bootloader v3 (0x000F0000, settings v3)",
            Bootloader,
            Pass,
            vec![
                s("bootloader", "v3"),
                n("address", 983040.0),
                s("settings", "v3"),
                n("settings_mismatch", 0.0),
            ],
        ),
        (
            " - WS_TEST_0022 - FAIL: Bootloader v1/v2 (0x000F8000, settings v3) - settings mismatch - 2nd-gen HW requires v3",
            Bootloader,
            Fail,
            vec![
                s("bootloader", "v1/v2"),
                n("address", 1015808.0),
                s("settings", "v3"),
                n("settings_mismatch", 1.0),
            ],
        ),
    ];
    for (line, test, verdict, values) in cases {
        let read = one(line);
        assert_eq!(read.test, Some(test), "{}", line);
        assert_eq!(read.verdict, verdict, "{}", line);
        assert_eq!(read.values, values, "{}", line);
        let id = line[11..15].parse::<u8>().unwrap();
        assert_eq!(read.id, Some(id), "{}", line);
        assert_eq!(read.detail, vec![line[18..].to_string()], "{}", line);
    }
}

#[test]
fn a_line_cut_before_its_words_is_named_by_its_number_its_verdict_missing() {
    // The doc's §6: a report that stops after ` - WS_TEST_0009 - `.
    let report = FactoryTestReport::parse(&crlf(&[
        "//*** TEST START ***//",
        "Firmware version: v2.00.024",
        " - WS_TEST_0007 - PASS: VBatt = 4115mV (3700-4400mV)",
        " - WS_TEST_0009 - ",
    ]));
    assert!(report.started && !report.complete);
    let cut = &report.tests[1];
    assert_eq!(
        (cut.id, cut.test, cut.verdict),
        (Some(9), Some(Test::LightSensor), Verdict::Missing)
    );
    assert!(cut.values.is_empty() && cut.detail.is_empty());
    // Before v2.00.012, 0009 was the thermal sensor.
    let legacy = FactoryTestReport::parse("Firmware version: v2.00.009\r\n - WS_TEST_0009 - ");
    assert_eq!(legacy.tests[0].test, Some(Test::ThermalSensor));
}

#[test]
fn a_mask_bit_the_report_printed_no_test_for_is_named_by_its_numbering() {
    // The doc's appendix A.2: 0x00000024 is two failures, WS_TEST_0003 and WS_TEST_0006.
    let mask_alone = |firmware: &str, mask: u32| {
        FactoryTestReport::parse(&format!(
            "Firmware version: {}\r\nOverall Result = FAIL (0x{:08X})\r\n",
            firmware, mask
        ))
    };
    assert_eq!(
        mask_alone("v2.00.024", 0x0000_0024).failed(),
        vec![(3, Some(Test::LfCrystal)), (6, Some(Test::ShimmerModel))]
    );
    // Before v2.00.012 the same bits were the USB and battery tests; a bit past the tests names
    // none.
    assert_eq!(
        mask_alone("v2.00.009", 0x0100_0024).failed(),
        vec![
            (3, Some(Test::UsbPowerGood)),
            (6, Some(Test::BatteryVoltage)),
            (25, None)
        ]
    );
    // v2.00.011 is the last release with the old numbers, v2.00.012 the first with the new.
    assert_eq!(
        mask_alone("v2.00.011", 0x0000_0024).failed(),
        vec![
            (3, Some(Test::UsbPowerGood)),
            (6, Some(Test::BatteryVoltage))
        ]
    );
    assert_eq!(
        mask_alone("v2.00.012", 0x0000_0024).failed(),
        vec![(3, Some(Test::LfCrystal)), (6, Some(Test::ShimmerModel))]
    );
    // Without a firmware version, the numbering now.
    let report = FactoryTestReport::parse("Overall Result = FAIL (0x00300000)\r\n");
    assert_eq!(
        report.failed(),
        vec![(21, Some(Test::NandHealth)), (22, Some(Test::Bootloader))]
    );
}

#[test]
fn the_tests_are_numbered_as_hal_factory_test_h_numbers_them() {
    let ids: Vec<u8> = Test::ALL.iter().map(|t| t.id()).collect();
    assert_eq!(ids, (1..=22).collect::<Vec<u8>>());
    assert_eq!(Test::LfCrystal.id(), 3);
    assert_eq!(Test::Bootloader.id(), 22);
    // Before v2.00.012: the first two as now, the rest one lower, the newer three not at all.
    let legacy: Vec<(Test, u8)> = Test::ALL
        .iter()
        .filter_map(|&t| t.legacy_id().map(|id| (t, id)))
        .collect();
    assert_eq!(legacy.len(), 19);
    assert_eq!(legacy[2], (Test::UsbPowerGood, 3));
    assert_eq!(legacy[18], (Test::BatteryLed, 19));
    for id in 1..=19 {
        assert_eq!(
            Test::numbered(id, Numbering::Legacy).and_then(Test::legacy_id),
            Some(id)
        );
    }
    assert_eq!(Test::numbered(22, Numbering::Legacy), None);
    assert_eq!(Test::numbered(23, Numbering::Current), None);
}

#[test]
fn the_ppg_and_dev_boards_and_the_pulse_plus_carry_a_max86xxx() {
    // ShimBrd_isMax86xxxSupportedForHwVersion: SR63, SR64 and SR68, every revision.
    for (major, minor) in [
        (63, 0),
        (63, 1),
        (64, 0),
        (64, 1),
        (68, 1),
        (68, 9),
        (68, 10),
    ] {
        assert_eq!(
            max86xxx_present(hardware(major, minor), Some(0)),
            Some(true),
            "SR{}-{}",
            major,
            minor
        );
        assert_eq!(max86xxx_present(hardware(major, minor), None), Some(true));
    }
}

#[test]
fn the_imu_and_the_gsr_plus_carry_no_max86xxx() {
    // The GSR+'s PPG is analog: the firmware refuses the MAX86xxx LED test there.
    for (major, minor) in [
        (61, 1),
        (61, 4),
        (61, 5),
        (61, 6),
        (62, 1),
        (62, 2),
        (69, 0),
    ] {
        assert_eq!(
            max86xxx_present(hardware(major, minor), Some(0)),
            Some(false),
            "SR{}-{}",
            major,
            minor
        );
    }
}

#[test]
fn an_sr68_8_carries_one_unless_its_internal_version_says_it_is_not_placed() {
    let sr68_8 = hardware(68, 8);
    assert_eq!(max86xxx_present(sr68_8, Some(0x0000)), Some(true));
    // Bit 0 is the flash's size, not the MAX86xxx.
    assert_eq!(max86xxx_present(sr68_8, Some(0x0001)), Some(true));
    assert_eq!(max86xxx_present(sr68_8, Some(0x0002)), Some(false));
    assert_eq!(max86xxx_present(sr68_8, Some(0x0003)), Some(false));
    assert_eq!(max86xxx_present(sr68_8, None), None);
}

#[test]
fn an_erased_or_blank_production_configuration_leaves_it_unknown() {
    assert_eq!(max86xxx_present(hardware(0xFF, 0xFF), Some(0xFFFF)), None);
    assert_eq!(max86xxx_present(hardware(0xFF, 0xFF), None), None);
    assert_eq!(max86xxx_present(hardware(0, 0), Some(0)), None);
}

// --- The traces every binding replays ----------------------------------------------------------

/// The doc's SR68-9-0 and SR61-5-0 reports, a report in the old numbering, and reports cut short
/// (after the model test, and inside a test line before its words), read through the records the C
/// ABI gives; and the WARNING that ran into the next line, read as the lines it holds.
#[test]
fn the_docs_reports_the_old_numbering_and_a_report_cut_short_are_traced() {
    let mut t = TracedFactoryReports::new("factory_report_verisense_sr68_9_0");
    let report = t.parse_verisense(&sr68_report());
    assert_eq!(report.failure_mask, 0x0000_0840);
    let mut t = TracedFactoryReports::new("factory_report_verisense_sr61_5_0");
    let report = t.parse_verisense(&sr61_report());
    assert_eq!(report.verdict, FactoryTestVerdict::Pass);
    let report = t.parse_verisense(&crlf(&[
        "//*** TEST START ***//",
        GLUED_WARNING,
        "//*** TEST END ***//",
    ]));
    assert_eq!(report.split.len(), 1);
    let mut t = TracedFactoryReports::new("factory_report_verisense_old_numbering");
    let report = t.parse_verisense(&legacy_numbering_report());
    assert_eq!(report.numbering(), Some(Numbering::Legacy));
    let mut t = TracedFactoryReports::new("factory_report_verisense_cut_short");
    let report = t.parse_verisense(&crlf(&[
        "//*** TEST START ***//",
        "Firmware version: v2.00.024",
        "Shimmer model:",
        " - WS_TEST_0006 - FAIL: production config not set",
    ]));
    assert!(!report.complete);
    let report = t.parse_verisense(
        "//*** TEST START ***//\r\nFirmware version: v2.00.009\r\nMCU:\r\n - WS_TEST_0003 - ",
    );
    assert_eq!(report.tests[0].verdict, Verdict::Missing);
    let report = t.parse_verisense("hello");
    assert!(!report.started);
}
