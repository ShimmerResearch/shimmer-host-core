//! The Shimmer3 and Shimmer3R factory test report read line by line (DEV-1134): which board printed
//! it, each test's number, which test it is, its verdict, values and text; the MCU's lines and the
//! model; the Overall Result line and its mask, each failed bit named.
//!
//! The reports are built from the firmware's source, line by line as it prints them
//! (log-and-stream-common `Test/shimmer_test.c` and `Test/shimmer_test_leds_states.c`, and each
//! platform's `hal_FactoryTest.c`), with values chosen to exercise the reader rather than all ones
//! a unit prints: a Shimmer3R named `Shimmer3R` with an RN4678, a chip passing at -3.50 degC, the
//! LSE's limit at 50 ppm and its recovery counts at their largest. Beside them: a Shimmer3 report
//! with its mask set, which no Shimmer3 firmware prints; two Verisense reports the firmware printed
//! (the SR68-9-0 and SR61-5-0 reports of verisense_factory_test_report.rs); and deliberately
//! malformed ones (lines run together, a report cut short, a test and a section no firmware prints,
//! the degree sign decoded three ways, text that is no report). The last tests read lines as the
//! firmware prints them where the rules read them otherwise.

use crate::common;

use common::trace::TracedFactoryReports;
use shimmer_host_core::common::factory_test::FactoryTestVerdict;
use shimmer_host_core::common::record::{Record, Value};
use shimmer_host_core::logandstream::factory_test_report::*;

/// Lines joined with CRLF, as the firmware ends them.
fn crlf(lines: &[&str]) -> String {
    lines.join("\r\n") + "\r\n"
}

const START: &str =
    "//**************************** TEST START ************************************//";
const END: &str =
    "//***************************** TEST END *************************************//";

/// The most the firmware writes at once, its CRLF included (`Test/shimmer_test.h`,
/// MAX_TEST_REPORT_LENGTH): ShimFactoryTest_sendReport cuts a longer line there, and so loses its
/// CRLF.
const MAX_TEST_REPORT_LENGTH: usize = 128;

/// A line as the firmware writes it: with its CRLF, cut at `MAX_TEST_REPORT_LENGTH`.
fn as_written(line: &str) -> String {
    let mut written = format!("{}\r\n", line);
    written.truncate(MAX_TEST_REPORT_LENGTH);
    written
}

/// The Shimmer3R's LED walk (led_test), in the everything and LEDs suites.
const SHIMMER3R_LED_WALK: [&str; 10] = [
    "LED test (S3R_TEST_0027):",
    " - All LEDs off",
    " - Lower Red LED on",
    " - Lower Green LED on",
    " - Lower Blue LED on",
    " - Upper Red LED on",
    " - Upper Green LED on",
    " - Upper Blue LED on",
    " - All LEDs off",
    " - All LEDs on",
];

/// Everything on a Shimmer3R, three tests failing: the Bluetooth module's firmware version
/// (S3R_TEST_0014), the pressure sensor (0017) and the second ExG chip (0021), bits 13, 16 and 20,
/// 0x00112000. The GSR rig's WARNING sets no bit; the ExG test prints a line per chip; the LED walk
/// prints 0027, which has no bit.
fn shimmer3r_main_report() -> String {
    let mut lines = vec![
        START,
        "Firmware version: v1.01.012",
        "Date (yyyy-mm-dd): 2026-09-03",
        "Time (hh:mm:ss): 14:22:07 (UTC)",
        "",
        "INFO: Temperature pass range set to 10-40 degC",
        "",
        "Shimmer model:",
        " - S3R_TEST_0003 - PASS: Shimmer3R (SR62-0-0)",
        "",
        "MCU:",
        " - Device ID = 1313",
        " - Revision ID = 4096",
        " - Unique ID = 0x0033002A3438510C34333630",
        " - S3R_TEST_0007 - PASS: VRef = 2497mV (2420-2580mV)",
        " - S3R_TEST_0008 - PASS: VCore = 1210mV (1100-1300mV)",
        " - S3R_TEST_0009 - PASS: VBatt pin = 2088mV (1800-2300mV)",
        " - S3R_TEST_0010 - PASS: Temperature = 27 degC",
        " - S3R_TEST_0028 - PASS: 32k LSE vs 16M HSE error = +14.2 ppm (limit +/-50.0 ppm, HSE-fixed caps rev)",
        " - LSE drive applied at boot: MEDIUMLOW",
        " - I/O status:",
        "    - Docked: No",
        "    - BT connected: Yes",
        "    - Button pressed: No",
        "    - USB connected: No",
        "",
        "Battery:",
        " - S3R_TEST_0011 - PASS: VBatt = 4021mV (3300-4200mV)",
        " - S3R_TEST_0012 - PASS: Charger chip status = 'Pre-qualification mode, CC and CV charging, or Top-off mode'",
        " - Determined charging status = Charging",
        "",
        "SD Card:",
        " - Manufacturer: SanDisk, Manufacture Date=2023-05",
        " - S3R_TEST_0013 - PASS: MCU read/write test",
        "",
        "BT Module:",
        " - MAC ID: 0006666E9E42",
        " - RN4678 V1.23.0 5/28/2019 (c) Microchip Technology Inc",
        " - S3R_TEST_0014 - FAIL: Incorrect BT firmware version",
        "",
        "SPI1:",
        " - S3R_TEST_0015 - ADS7028 test not applicable for this model",
        " - S3R_TEST_0016 - PASS: LSM6DSV (24.37 degC)",
        " - S3R_TEST_0017 - FAIL: BMP390 - Chip not detected",
        " - S3R_TEST_0018 - ADXL371 test not applicable for this model",
        "SPI2:",
        " - S3R_TEST_0019 - LIS3MDL test not applicable for this model",
        " - S3R_TEST_0020 - PASS: LIS2DW12 (-3.50 degC)",
        "SPI3:",
        " - S3R_TEST_0021 - PASS: ADS1292R Chip1 detect",
        " - S3R_TEST_0021 - FAIL: ADS1292R Chip2 detect",
        "",
        "I2C1:",
        " - S3R_TEST_0022 - PASS: LIS2MDL (24.51 degC)",
        " - S3R_TEST_0023 - PASS: CAT24C16",
        "I2C4:",
        " - S3R_TEST_0024 - PASS: I2C4",
        " - S3R_TEST_0025 - WARNING: GSR - Correct test rig not detected",
        "",
        "Microphone:",
        " - S3R_TEST_0026 - PASS",
        "",
    ];
    lines.extend(SHIMMER3R_LED_WALK);
    lines.extend(["", "Overall Result = FAIL (0x00112000)", END]);
    crlf(&lines)
}

/// The LSE's line at its longest, both recovery counts at their largest: 130 characters, past
/// `MAX_TEST_REPORT_LENGTH` with its CRLF.
const LSE_LONG_LINE: &str = " - S3R_TEST_0028 - PASS: 32k LSE vs 16M HSE error = +14.2 ppm (limit +/-50.0 ppm, HSE-fixed caps rev, rec L4294967295 H4294967295)";

/// Everything on a Shimmer3R whose model is not set, whose Bluetooth module did not start (`FAIL -
/// BT hasn't initialised`, a dash where the other lines have a colon) and whose microphone failed:
/// bits 2, 13 and 25, 0x02002004. Its LSE line, `LSE_LONG_LINE`, loses its CRLF, and the LSE drive
/// line runs on from it.
fn shimmer3r_faults_report() -> String {
    crlf(&[
        START,
        "Firmware version: v1.01.012",
        "Date (yyyy-mm-dd): 2026-09-03",
        "Time (hh:mm:ss): 09:04:41 (UTC)",
        "",
        "INFO: Temperature pass range set to 10-40 degC",
        "",
        "Shimmer model:",
        " - S3R_TEST_0003 - FAIL: not set",
        "",
        "MCU:",
        " - Device ID = 1313",
        " - Revision ID = 4096",
        " - Unique ID = 0x0033002A3438510C34333630",
        " - S3R_TEST_0007 - PASS: VRef = 2497mV (2420-2580mV)",
        " - S3R_TEST_0008 - PASS: VCore = 1210mV (1100-1300mV)",
        " - S3R_TEST_0009 - PASS: VBatt pin = 2088mV (1800-2300mV)",
        " - S3R_TEST_0010 - PASS: Temperature = 27 degC",
    ]) + &as_written(LSE_LONG_LINE)
        + &crlf(&[
            " - LSE drive applied at boot: NONE",
            " - I/O status:",
            "    - Docked: Yes",
            "    - BT connected: No",
            "    - Button pressed: No",
            "    - USB connected: Yes",
            "",
            "BT Module:",
            " - S3R_TEST_0014 - FAIL - BT hasn't initialised",
            "",
            "SPI3:",
            " - S3R_TEST_0021 - ADS1292R test not applicable for this model",
            "",
            "Microphone:",
            " - S3R_TEST_0026 - FAIL: Test buffer is empty",
            "",
            "Overall Result = FAIL (0x02002004)",
            END,
        ])
}

/// The LEDs suite on a Shimmer3R: the walk alone, and no Overall Result line, which the firmware
/// prints for the everything and chips suites only (ShimFactoryTest_run).
fn shimmer3r_leds_report() -> String {
    let mut lines = vec![START, "Firmware version: v1.01.012"];
    lines.extend(SHIMMER3R_LED_WALK);
    lines.push(END);
    crlf(&lines)
}

/// The LED states suite (ShimLeds_testOperationalStates), the same on both boards: fifteen states,
/// each held 5 s for the operator to watch, with no numbers, verdicts or overall result.
fn led_states_report() -> String {
    crlf(&[
        START,
        "Firmware version: v1.01.012",
        "Testing Operational LED states - Start",
        "BT Disabled:",
        "\t-> Idle...",
        "\t-> SD Logging...",
        "BT Enabled:",
        "\t-> Idle...",
        "\t-> SD Logging...",
        "\t-> BT Streaming...",
        "\t-> BT Streaming and SD Logging...",
        "\t-> BT Connected...",
        "\t-> BT Connected and SD Logging...",
        "SD Sync Enabled:",
        "\t-> Idle...",
        "\t-> SD Logging waiting for initial sync (slave)...",
        "\t-> SD Logging waiting for initial sync (master)...",
        "\t-> SD Logging and BT advertising...",
        "\t-> SD Logging and syncing...",
        "Other:",
        "\t-> Configuring...",
        "\t-> Time not set...",
        "Testing Operational LED states - End",
        END,
    ])
}

/// Everything on a Shimmer3, which prints no numbers and sets no bit, so its overall result is
/// PASS. The Bluetooth module's verdict, ` - PASS`, has no words of its own.
fn shimmer3_pass_report() -> String {
    crlf(&[
        START,
        "Firmware version: v0.16.011",
        "Shimmer model:",
        " - PASS: Shimmer3 (SR31-6-0)",
        "",
        "MCU:",
        " - Last reset reason = Brownout (BOR) (highest priority)",
        " - I/O status:",
        "    - Docked: No",
        "    - BT connected: Yes",
        "    - Button pressed: No",
        "",
        "SD Card:",
        " - PASS: SD card detected",
        " - PASS: SD card read/write test",
        "",
        "BT Module:",
        " - MAC ID: 0006666E9E42",
        " - RN4678 V1.23.0 5/28/2019 (c) Microchip Technology Inc",
        " - PASS",
        " - Counts:",
        "   - BT data-rate test blockages = 0",
        "   - BT disconnects while streaming = 2",
        "   - BT RTS Lockups = 0",
        "   - BT unsolicited reboots = 1",
        "",
        "I2C:",
        " - PASS: CAT24C16",
        " - LSM303AH detected (self-test not implemented yet)",
        " - MPU9x50 detected (self-test not implemented yet)",
        " - BMP280 detected (self-test not implemented yet)",
        "",
        "SPI:",
        " - PASS: ADS1292R Chip1 detect",
        " - PASS: ADS1292R Chip2 detect",
        "",
        "LED test:",
        " - All LEDs off",
        " - Lower Green LED on",
        " - Lower Yellow LED on",
        " - Lower Red LED on",
        " - Upper Green LED on",
        " - Upper Blue LED on",
        " - All LEDs off",
        " - All LEDs on",
        "",
        "Overall Result = PASS",
        END,
    ])
}

/// Everything on a Shimmer3 in its dock, with its model not set, no SD card and nothing answering
/// on I2C: its ExG test does not run over the dock, and that line is printed without its leading
/// space.
fn shimmer3_faults_report() -> String {
    crlf(&[
        START,
        "Firmware version: v0.16.011",
        "Shimmer model:",
        " - FAIL: not set",
        "",
        "MCU:",
        " - Last reset reason = WDT time out (PUC)",
        " - I/O status:",
        "    - Docked: Yes",
        "    - BT connected: No",
        "    - Button pressed: No",
        "",
        "SD Card:",
        " - FAIL: SD Card not detected",
        "",
        "BT Module:",
        " - MAC ID: 0006666E9E42",
        " - RN4678 V1.22.0 5/28/2019 (c) Microchip Technology Inc",
        " - FAIL: incorrect BT firmware version",
        " - Counts:",
        "   - BT data-rate test blockages = 3",
        "   - BT disconnects while streaming = 0",
        "   - BT RTS Lockups = 1",
        "   - BT unsolicited reboots = 0",
        "",
        "I2C:",
        " - FAIL: CAT24C16",
        " - WARNING: No LSM303 chip detected",
        " - FAIL: No Gyro chip detected",
        " - FAIL: No BMPx80 detected",
        "",
        "SPI:",
        "- FAIL: ADS1292R test will not work from dock",
        "",
        "Overall Result = PASS",
        END,
    ])
}

/// A Shimmer3's report with its mask set, which no Shimmer3 firmware prints: with no numbers
/// printed, the bits can only be read by the tests' print order.
fn shimmer3_report_with_a_mask() -> String {
    crlf(&[
        START,
        "Firmware version: v0.16.011",
        "SD Card:",
        " - FAIL: SD Card not detected",
        "I2C:",
        " - PASS: CAT24C16",
        "",
        "Overall Result = FAIL (0x00000001)",
        END,
    ])
}

/// A Shimmer3R's report cut off mid-line, as a lost link leaves one.
fn shimmer3r_report_cut_short() -> String {
    crlf(&[
        START,
        "Firmware version: v1.01.012",
        "Shimmer model:",
        " - S3R_TEST_0003 - PASS: Shimmer3R (SR62-0-0)",
        "MCU:",
        " - S3R_TEST_0007 - PASS: VRef = 2497mV (24",
    ])
}

/// The Verisense SR68-9-0 bench report (verisense_factory_test_report.rs).
fn verisense_sr68_report() -> String {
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

/// The Verisense SR61-5-0 report (verisense_factory_test_report.rs).
fn verisense_sr61_report() -> String {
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

/// A report of these lines, between short banners.
fn framed(lines: &[&str]) -> String {
    let mut all = vec!["//*** TEST START ***//"];
    all.extend(lines);
    all.push("//*** TEST END ***//");
    crlf(&all)
}

fn some(s: &str) -> Option<String> {
    Some(s.to_string())
}

fn n(key: &'static str, value: f64) -> (&'static str, Value) {
    (key, Value::Number(value))
}

fn s(key: &'static str, value: &str) -> (&'static str, Value) {
    (key, Value::Text(value.to_string()))
}

fn result(
    id: Option<u16>,
    test: Option<Test>,
    verdict: Verdict,
    values: Record,
    detail: &[&str],
) -> TestResult {
    TestResult {
        id,
        test,
        verdict,
        values,
        printed_values: Vec::new(),
        detail: detail.iter().map(|d| d.to_string()).collect(),
    }
}

/// A Shimmer3R's test, by its number.
fn numbered(id: u16, test: Test, verdict: Verdict, values: Record, detail: &[&str]) -> TestResult {
    result(Some(id), Some(test), verdict, values, detail)
}

/// A Shimmer3's, which has none.
fn unnumbered(test: Test, verdict: Verdict, values: Record, detail: &[&str]) -> TestResult {
    result(None, Some(test), verdict, values, detail)
}

/// The test a report printed with this number.
fn printed(report: &FactoryTestReport, id: u16) -> &TestResult {
    let found = report.tests.iter().find(|t| t.id == Some(id));
    found.unwrap_or_else(|| panic!("no S3R_TEST_{:04} in {:?}", id, report.tests))
}

fn tested(report: &FactoryTestReport, test: Test) -> &TestResult {
    let found = report.test(test);
    found.unwrap_or_else(|| panic!("no {:?} in {:?}", test, report.tests))
}

/// The tests the main report's MCU section prints, which the faults report prints the same.
fn shimmer3r_rails() -> Vec<TestResult> {
    vec![
        numbered(
            7,
            Test::Vref,
            Verdict::Pass,
            vec![
                n("vref_mv", 2497.0),
                n("limit_low_mv", 2420.0),
                n("limit_high_mv", 2580.0),
            ],
            &["PASS: VRef = 2497mV (2420-2580mV)"],
        ),
        numbered(
            8,
            Test::Vcore,
            Verdict::Pass,
            vec![
                n("vcore_mv", 1210.0),
                n("limit_low_mv", 1100.0),
                n("limit_high_mv", 1300.0),
            ],
            &["PASS: VCore = 1210mV (1100-1300mV)"],
        ),
        numbered(
            9,
            Test::VbattPin,
            Verdict::Pass,
            vec![
                n("vbatt_pin_mv", 2088.0),
                n("limit_low_mv", 1800.0),
                n("limit_high_mv", 2300.0),
            ],
            &["PASS: VBatt pin = 2088mV (1800-2300mV)"],
        ),
        numbered(
            10,
            Test::McuTemperature,
            Verdict::Pass,
            vec![n("temperature_c", 27.0)],
            &["PASS: Temperature = 27 degC"],
        ),
    ]
}

fn shimmer3r_mcu(lse_drive: &str, io: Io) -> Mcu {
    Mcu {
        mac_id: None,
        device_id: some("1313"),
        revision_id: some("4096"),
        unique_id: some("0x0033002A3438510C34333630"),
        last_reset_reason: None,
        lse_drive: some(lse_drive),
        stack_high_water: None,
        stack_size: None,
        io,
    }
}

fn io(docked: bool, bt_connected: bool, button_pressed: bool, usb_connected: Option<bool>) -> Io {
    Io {
        docked: Some(docked),
        bt_connected: Some(bt_connected),
        button_pressed: Some(button_pressed),
        usb_connected,
    }
}

#[test]
fn the_shimmer3r_main_report_is_read_whole_test_by_test() {
    let mut tests = vec![numbered(
        3,
        Test::Model,
        Verdict::Pass,
        vec![s("name", "Shimmer3R"), s("sr_revision", "SR62-0-0")],
        &["PASS: Shimmer3R (SR62-0-0)"],
    )];
    tests.extend(shimmer3r_rails());
    tests.extend([
        numbered(
            28,
            Test::LseCrystal,
            Verdict::Pass,
            vec![n("error_ppm", 14.2), n("limit_ppm", 50.0), s("caps", "HSE-fixed")],
            &["PASS: 32k LSE vs 16M HSE error = +14.2 ppm (limit +/-50.0 ppm, HSE-fixed caps rev)"],
        ),
        numbered(
            11,
            Test::BatteryVoltage,
            Verdict::Pass,
            vec![
                n("vbatt_mv", 4021.0),
                n("limit_low_mv", 3300.0),
                n("limit_high_mv", 4200.0),
            ],
            &["PASS: VBatt = 4021mV (3300-4200mV)"],
        ),
        numbered(
            12,
            Test::Charger,
            Verdict::Pass,
            vec![s(
                "charger_chip_status",
                "Pre-qualification mode, CC and CV charging, or Top-off mode",
            )],
            &["PASS: Charger chip status = 'Pre-qualification mode, CC and CV charging, or Top-off mode'"],
        ),
        numbered(13, Test::SdCard, Verdict::Pass, vec![], &["PASS: MCU read/write test"]),
        numbered(
            14,
            Test::Bluetooth,
            Verdict::Fail,
            vec![],
            &["FAIL: Incorrect BT firmware version"],
        ),
        numbered(
            15,
            Test::Ads7028,
            Verdict::NotApplicable,
            vec![],
            &["ADS7028 test not applicable for this model"],
        ),
        numbered(
            16,
            Test::Lsm6dsv,
            Verdict::Pass,
            vec![n("temperature_c", 24.37)],
            &["PASS: LSM6DSV (24.37 degC)"],
        ),
        numbered(
            17,
            Test::Bmp390,
            Verdict::Fail,
            vec![s("fail_reason", "Chip not detected")],
            &["FAIL: BMP390 - Chip not detected"],
        ),
        numbered(
            18,
            Test::Adxl371,
            Verdict::NotApplicable,
            vec![],
            &["ADXL371 test not applicable for this model"],
        ),
        numbered(
            19,
            Test::Lis3mdl,
            Verdict::NotApplicable,
            vec![],
            &["LIS3MDL test not applicable for this model"],
        ),
        numbered(
            20,
            Test::Lis2dw12,
            Verdict::Pass,
            vec![n("temperature_c", -3.5)],
            &["PASS: LIS2DW12 (-3.50 degC)"],
        ),
        numbered(
            21,
            Test::Ads1292r,
            Verdict::Fail,
            vec![],
            &["PASS: ADS1292R Chip1 detect", "FAIL: ADS1292R Chip2 detect"],
        ),
        numbered(
            22,
            Test::Lis2mdl,
            Verdict::Pass,
            vec![n("temperature_c", 24.51)],
            &["PASS: LIS2MDL (24.51 degC)"],
        ),
        numbered(23, Test::Eeprom, Verdict::Pass, vec![], &["PASS: CAT24C16"]),
        numbered(24, Test::I2c4, Verdict::Pass, vec![], &["PASS: I2C4"]),
        numbered(
            25,
            Test::GsrSignal,
            Verdict::Warning,
            vec![],
            &["WARNING: GSR - Correct test rig not detected"],
        ),
        numbered(26, Test::Microphone, Verdict::Pass, vec![], &["PASS"]),
        numbered(
            27,
            Test::Led,
            Verdict::Info,
            vec![],
            &[
                "All LEDs off",
                "Lower Red LED on",
                "Lower Green LED on",
                "Lower Blue LED on",
                "Upper Red LED on",
                "Upper Green LED on",
                "Upper Blue LED on",
                "All LEDs off",
                "All LEDs on",
            ],
        ),
    ]);
    let mut mcu = shimmer3r_mcu("MEDIUMLOW", io(false, true, false, Some(false)));
    mcu.mac_id = some("0006666E9E42");
    let expected = FactoryTestReport {
        started: true,
        complete: true,
        board: Some(Board::Shimmer3R),
        firmware: some("1.01.012"),
        date: some("2026-09-03"),
        time_utc: some("14:22:07"),
        temperature_range_c: Some((10.0, 40.0)),
        mcu,
        model: Some(Model {
            name: some("Shimmer3R"),
            sr_revision: some("SR62-0-0"),
        }),
        values: vec![
            s("charging_status", "Charging"),
            s("sd_manufacturer", "SanDisk"),
            s("sd_manufacture_date", "2023-05"),
            s(
                "bt_module_version",
                "RN4678 V1.23.0 5/28/2019 (c) Microchip Technology Inc",
            ),
        ],
        tests,
        verdict: FactoryTestVerdict::Fail,
        failure_mask: 0x0011_2000,
        failure_mask_meant: 0x0011_2000,
        failed: vec![
            (14, Some(Test::Bluetooth)),
            (17, Some(Test::Bmp390)),
            (21, Some(Test::Ads1292r)),
        ],
        failed_by_print_order: false,
        unread: vec![],
        split: vec![],
    };
    let report = FactoryTestReport::parse(&shimmer3r_main_report());
    for (got, want) in report.tests.iter().zip(&expected.tests) {
        assert_eq!(got, want);
    }
    assert_eq!(report, expected);
}

#[test]
fn a_shimmer3r_report_is_known_by_its_numbers_and_its_banners_and_header_are_read() {
    let report = FactoryTestReport::parse(&shimmer3r_main_report());
    assert_eq!(report.board, Some(Board::Shimmer3R));
    assert!(report.started);
    assert!(report.complete);
    assert_eq!(report.firmware, some("1.01.012"));
    assert_eq!(report.date, some("2026-09-03"));
    assert_eq!(report.time_utc, some("14:22:07"));
}

#[test]
fn each_numbered_test_is_known_by_its_words() {
    let report = FactoryTestReport::parse(&shimmer3r_main_report());
    let named = [
        (3, Test::Model),
        (7, Test::Vref),
        (8, Test::Vcore),
        (9, Test::VbattPin),
        (10, Test::McuTemperature),
        (11, Test::BatteryVoltage),
        (12, Test::Charger),
        (13, Test::SdCard),
        (14, Test::Bluetooth),
        (16, Test::Lsm6dsv),
        (20, Test::Lis2dw12),
        (22, Test::Lis2mdl),
        (23, Test::Eeprom),
        (24, Test::I2c4),
        (25, Test::GsrSignal),
        (28, Test::LseCrystal),
    ];
    for (id, test) in named {
        assert_eq!(printed(&report, id).test, Some(test), "S3R_TEST_{:04}", id);
    }
}

#[test]
fn a_line_with_no_words_of_its_own_is_known_by_its_number() {
    // The microphone's verdict is ` - S3R_TEST_0026 - PASS`: only its number names it.
    let report = FactoryTestReport::parse(&shimmer3r_main_report());
    let microphone = printed(&report, 26);
    assert_eq!(microphone.test, Some(Test::Microphone));
    assert_eq!(microphone.verdict, Verdict::Pass);
    assert_eq!(microphone.detail, ["PASS"]);
}

#[test]
fn the_mcus_identity_and_io_status_are_read() {
    let report = FactoryTestReport::parse(&shimmer3r_main_report());
    let mut mcu = shimmer3r_mcu("MEDIUMLOW", io(false, true, false, Some(false)));
    mcu.mac_id = some("0006666E9E42");
    assert_eq!(report.mcu, mcu);
}

#[test]
fn the_model_rails_temperatures_and_chip_failures_are_read() {
    let report = FactoryTestReport::parse(&shimmer3r_main_report());
    assert_eq!(
        report.model,
        Some(Model {
            name: some("Shimmer3R"),
            sr_revision: some("SR62-0-0")
        })
    );
    assert_eq!(report.temperature_range_c, Some((10.0, 40.0)));
    let value = |test: Test, name: &str| tested(&report, test).value(name).cloned();
    let number = |v: f64| Some(Value::Number(v));
    let text = |t: &str| Some(Value::Text(t.to_string()));
    assert_eq!(value(Test::Vref, "vref_mv"), number(2497.0));
    assert_eq!(value(Test::Vref, "limit_low_mv"), number(2420.0));
    assert_eq!(value(Test::Vref, "limit_high_mv"), number(2580.0));
    assert_eq!(value(Test::Vcore, "vcore_mv"), number(1210.0));
    assert_eq!(value(Test::VbattPin, "vbatt_pin_mv"), number(2088.0));
    assert_eq!(value(Test::BatteryVoltage, "vbatt_mv"), number(4021.0));
    assert_eq!(value(Test::McuTemperature, "temperature_c"), number(27.0));
    assert_eq!(value(Test::LseCrystal, "error_ppm"), number(14.2));
    assert_eq!(value(Test::LseCrystal, "limit_ppm"), number(50.0));
    assert_eq!(value(Test::LseCrystal, "caps"), text("HSE-fixed"));
    assert_eq!(
        value(Test::Charger, "charger_chip_status"),
        text("Pre-qualification mode, CC and CV charging, or Top-off mode")
    );
    assert_eq!(report.value("charging_status").cloned(), text("Charging"));
    assert_eq!(report.value("sd_manufacturer").cloned(), text("SanDisk"));
    assert_eq!(
        report.value("sd_manufacture_date").cloned(),
        text("2023-05")
    );
    assert_eq!(
        report.value("bt_module_version").cloned(),
        text("RN4678 V1.23.0 5/28/2019 (c) Microchip Technology Inc")
    );
    assert_eq!(
        value(Test::Bmp390, "fail_reason"),
        text("Chip not detected")
    );
}

#[test]
fn a_shimmer3rs_temperatures_are_read_to_two_decimals_negatives_included() {
    let report = FactoryTestReport::parse(&shimmer3r_main_report());
    let temperature = |test: Test| tested(&report, test).value("temperature_c").cloned();
    assert_eq!(temperature(Test::Lsm6dsv), Some(Value::Number(24.37)));
    assert_eq!(temperature(Test::Lis2mdl), Some(Value::Number(24.51)));
    assert_eq!(temperature(Test::Lis2dw12), Some(Value::Number(-3.5)));
}

#[test]
fn a_warning_is_a_verdict_of_its_own_and_sets_no_bit() {
    let report = FactoryTestReport::parse(&shimmer3r_main_report());
    assert_eq!(tested(&report, Test::GsrSignal).verdict, Verdict::Warning);
    assert!(!report.failed.iter().any(|f| f.1 == Some(Test::GsrSignal)));
}

#[test]
fn a_test_the_model_has_no_part_for_is_not_applicable_not_failed() {
    let report = FactoryTestReport::parse(&shimmer3r_main_report());
    for test in [Test::Ads7028, Test::Adxl371, Test::Lis3mdl] {
        assert_eq!(
            tested(&report, test).verdict,
            Verdict::NotApplicable,
            "{:?}",
            test
        );
    }
}

#[test]
fn the_two_exg_chips_lines_are_one_test_the_worse_verdict_its_own() {
    let report = FactoryTestReport::parse(&shimmer3r_main_report());
    let exg: Vec<_> = report
        .tests
        .iter()
        .filter(|t| t.test == Some(Test::Ads1292r))
        .collect();
    assert_eq!(exg.len(), 1);
    assert_eq!(exg[0].verdict, Verdict::Fail);
    assert_eq!(
        exg[0].detail,
        ["PASS: ADS1292R Chip1 detect", "FAIL: ADS1292R Chip2 detect"]
    );
}

#[test]
fn the_led_walk_is_one_test_that_reports_and_has_no_bit() {
    let report = FactoryTestReport::parse(&shimmer3r_main_report());
    let walks: Vec<_> = report
        .tests
        .iter()
        .filter(|t| t.test == Some(Test::Led))
        .collect();
    assert_eq!(walks.len(), 1);
    assert_eq!(walks[0].id, Some(27));
    assert_eq!(walks[0].verdict, Verdict::Info);
    assert!(walks[0].detail.contains(&"Lower Red LED on".to_string()));
    assert!(walks[0].detail.contains(&"Upper Blue LED on".to_string()));
    assert_eq!(Test::Led.number(), None);
}

#[test]
fn the_mask_is_read_through_the_numbers_the_report_printed() {
    let report = FactoryTestReport::parse(&shimmer3r_main_report());
    assert_eq!(report.verdict, FactoryTestVerdict::Fail);
    assert_eq!(report.failure_mask, 0x0011_2000);
    // Bits 13, 16 and 20: tests 14, 17 and 21.
    assert_eq!(
        report.failed,
        [
            (14, Some(Test::Bluetooth)),
            (17, Some(Test::Bmp390)),
            (21, Some(Test::Ads1292r))
        ]
    );
    assert!(!report.failed.iter().any(|f| f.1 == Some(Test::Led)));
    assert!(!report.failed_by_print_order);
}

#[test]
fn every_line_of_the_main_report_is_read_and_none_split() {
    let report = FactoryTestReport::parse(&shimmer3r_main_report());
    assert_eq!(report.unread, Vec::<String>::new());
    assert_eq!(report.split, Vec::<String>::new());
}

#[test]
fn the_shimmer3r_faults_report_is_read_whole_test_by_test() {
    // The LSE's line as far as the firmware wrote it, and its text after its number.
    let lse_line = &LSE_LONG_LINE[..MAX_TEST_REPORT_LENGTH];
    let lse_text = lse_line.strip_prefix(" - S3R_TEST_0028 - ").unwrap();
    let mut tests = vec![numbered(
        3,
        Test::Model,
        Verdict::Fail,
        vec![],
        &["FAIL: not set"],
    )];
    tests.extend(shimmer3r_rails());
    tests.extend([
        numbered(
            28,
            Test::LseCrystal,
            Verdict::Pass,
            vec![
                n("error_ppm", 14.2),
                n("limit_ppm", 50.0),
                s("caps", "HSE-fixed"),
            ],
            &[lse_text],
        ),
        numbered(
            14,
            Test::Bluetooth,
            Verdict::Fail,
            vec![],
            &["FAIL - BT hasn't initialised"],
        ),
        numbered(
            21,
            Test::Ads1292r,
            Verdict::NotApplicable,
            vec![],
            &["ADS1292R test not applicable for this model"],
        ),
        numbered(
            26,
            Test::Microphone,
            Verdict::Fail,
            vec![],
            &["FAIL: Test buffer is empty"],
        ),
    ]);
    let expected = FactoryTestReport {
        started: true,
        complete: true,
        board: Some(Board::Shimmer3R),
        firmware: some("1.01.012"),
        date: some("2026-09-03"),
        time_utc: some("09:04:41"),
        temperature_range_c: Some((10.0, 40.0)),
        mcu: shimmer3r_mcu("NONE", io(true, false, false, Some(true))),
        model: Some(Model {
            name: None,
            sr_revision: None,
        }),
        values: vec![],
        tests,
        verdict: FactoryTestVerdict::Fail,
        failure_mask: 0x0200_2004,
        failure_mask_meant: 0x0200_2004,
        failed: vec![
            (3, Some(Test::Model)),
            (14, Some(Test::Bluetooth)),
            (26, Some(Test::Microphone)),
        ],
        failed_by_print_order: false,
        unread: vec![],
        split: vec![format!("{} - LSE drive applied at boot: NONE", lse_line)],
    };
    assert_eq!(
        FactoryTestReport::parse(&shimmer3r_faults_report()),
        expected
    );
}

#[test]
fn a_bluetooth_module_not_started_is_read_with_its_dash() {
    let report = FactoryTestReport::parse(&shimmer3r_faults_report());
    let bluetooth = printed(&report, 14);
    assert_eq!(bluetooth.test, Some(Test::Bluetooth));
    assert_eq!(bluetooth.verdict, Verdict::Fail);
    assert_eq!(bluetooth.detail, ["FAIL - BT hasn't initialised"]);
}

#[test]
fn a_line_cut_at_the_firmwares_128_bytes_is_split_from_the_line_run_on_to_it() {
    assert!(LSE_LONG_LINE.len() + 2 > MAX_TEST_REPORT_LENGTH);
    let text = shimmer3r_faults_report();
    assert!(text.contains("H429496729 - LSE drive applied at boot: NONE"));
    let report = FactoryTestReport::parse(&text);
    assert_eq!(report.split.len(), 1);
    assert!(report.split[0].ends_with("H429496729 - LSE drive applied at boot: NONE"));
    // Both lines are read.
    let lse = tested(&report, Test::LseCrystal);
    assert_eq!(lse.value("error_ppm"), Some(&Value::Number(14.2)));
    assert_eq!(lse.value("caps"), Some(&Value::Text("HSE-fixed".into())));
    assert_eq!(report.mcu.lse_drive, some("NONE"));
    assert_eq!(report.unread, Vec::<String>::new());
}

#[test]
fn a_model_not_set_fails_and_names_no_board() {
    let report = FactoryTestReport::parse(&shimmer3r_faults_report());
    let model = tested(&report, Test::Model);
    assert_eq!(model.verdict, Verdict::Fail);
    assert_eq!(model.value("name"), None);
    assert_eq!(
        report.model,
        Some(Model {
            name: None,
            sr_revision: None
        })
    );
}

#[test]
fn a_mask_whose_bits_span_the_numbers_gaps_is_read() {
    let report = FactoryTestReport::parse(&shimmer3r_faults_report());
    // Bits 2, 13 and 25: tests 3, 14 and 26.
    assert_eq!(
        report.failed,
        [
            (3, Some(Test::Model)),
            (14, Some(Test::Bluetooth)),
            (26, Some(Test::Microphone))
        ]
    );
}

#[test]
fn a_bit_for_a_test_the_report_did_not_print_is_named_by_the_shimmer3rs_numbering() {
    let report = FactoryTestReport::parse(&framed(&[
        " - S3R_TEST_0003 - PASS: Shimmer3R (SR62-0-0)",
        "Overall Result = FAIL (0x00001004)",
    ]));
    // Bit 12 is test 13, the SD card's, which this report never reached.
    assert_eq!(
        report.failed,
        [(3, Some(Test::Model)), (13, Some(Test::SdCard))]
    );
}

#[test]
fn a_test_the_reader_does_not_know_is_kept_with_its_number_and_the_numbers_it_prints() {
    let report = FactoryTestReport::parse(&framed(&[
        " - S3R_TEST_0099 - PASS: Widget check (Foo = 12 bar)",
    ]));
    assert_eq!(
        report.tests,
        [TestResult {
            id: Some(99),
            test: None,
            verdict: Verdict::Pass,
            values: vec![],
            printed_values: vec![("foo".to_string(), 12.0)],
            detail: vec!["PASS: Widget check (Foo = 12 bar)".to_string()],
        }]
    );
    assert_eq!(report.unread, Vec::<String>::new());
}

#[test]
fn a_whole_degree_temperature_is_read_however_its_degree_sign_came() {
    for degrees in ["25° C", "25Â° C", "25\u{FFFD} C"] {
        let line = format!(" - S3R_TEST_0016 - PASS: LSM6DSV ({})", degrees);
        let report = FactoryTestReport::parse(&framed(&[line.as_str()]));
        let lsm6dsv = tested(&report, Test::Lsm6dsv);
        assert_eq!(
            lsm6dsv.value("temperature_c"),
            Some(&Value::Number(25.0)),
            "{}",
            degrees
        );
    }
}

#[test]
fn the_leds_suite_is_one_test_that_reports_with_no_overall_result() {
    let report = FactoryTestReport::parse(&shimmer3r_leds_report());
    assert!(report.complete);
    assert_eq!(report.verdict, FactoryTestVerdict::None);
    assert_eq!(report.tests.len(), 1);
    let walk = &report.tests[0];
    assert_eq!(
        (walk.id, walk.test, walk.verdict),
        (Some(27), Some(Test::Led), Verdict::Info)
    );
    assert_eq!(walk.detail.len(), 9);
    assert_eq!(report.unread, Vec::<String>::new());
}

#[test]
fn the_led_states_walk_is_one_test_that_reports_with_the_states_it_walked() {
    let report = FactoryTestReport::parse(&led_states_report());
    assert!(report.complete);
    assert_eq!(report.verdict, FactoryTestVerdict::None);
    let states = [
        "Idle",
        "SD Logging",
        "Idle",
        "SD Logging",
        "BT Streaming",
        "BT Streaming and SD Logging",
        "BT Connected",
        "BT Connected and SD Logging",
        "Idle",
        "SD Logging waiting for initial sync (slave)",
        "SD Logging waiting for initial sync (master)",
        "SD Logging and BT advertising",
        "SD Logging and syncing",
        "Configuring",
        "Time not set",
    ];
    // The ellipsis each state ends with is not the state's.
    assert_eq!(
        report.tests,
        [result(
            None,
            Some(Test::LedStates),
            Verdict::Info,
            vec![n("states_walked", 15.0)],
            &states
        )]
    );
    assert_eq!(report.unread, Vec::<String>::new());
}

#[test]
fn a_shimmer3_report_is_known_by_its_headings() {
    let report = FactoryTestReport::parse(&shimmer3_pass_report());
    assert_eq!(report.board, Some(Board::Shimmer3));
    assert_eq!(report.firmware, some("0.16.011"));
}

#[test]
fn the_shimmer3_main_report_is_read_whole_test_by_test() {
    let leds = [
        "All LEDs off",
        "Lower Green LED on",
        "Lower Yellow LED on",
        "Lower Red LED on",
        "Upper Green LED on",
        "Upper Blue LED on",
        "All LEDs off",
        "All LEDs on",
    ];
    let expected = FactoryTestReport {
        started: true,
        complete: true,
        board: Some(Board::Shimmer3),
        firmware: some("0.16.011"),
        date: None,
        time_utc: None,
        temperature_range_c: None,
        mcu: Mcu {
            mac_id: some("0006666E9E42"),
            last_reset_reason: some("Brownout (BOR) (highest priority)"),
            io: io(false, true, false, None),
            ..Mcu::default()
        },
        model: Some(Model {
            name: some("Shimmer3"),
            sr_revision: some("SR31-6-0"),
        }),
        values: vec![
            s(
                "bt_module_version",
                "RN4678 V1.23.0 5/28/2019 (c) Microchip Technology Inc",
            ),
            n("bt_data_rate_test_blockages", 0.0),
            n("bt_disconnects_while_streaming", 2.0),
            n("bt_rts_lockups", 0.0),
            n("bt_unsolicited_reboots", 1.0),
        ],
        tests: vec![
            unnumbered(
                Test::Model,
                Verdict::Pass,
                vec![s("name", "Shimmer3"), s("sr_revision", "SR31-6-0")],
                &["PASS: Shimmer3 (SR31-6-0)"],
            ),
            unnumbered(
                Test::SdCard,
                Verdict::Pass,
                vec![],
                &["PASS: SD card detected", "PASS: SD card read/write test"],
            ),
            result(None, None, Verdict::Pass, vec![], &["PASS"]),
            unnumbered(Test::Eeprom, Verdict::Pass, vec![], &["PASS: CAT24C16"]),
            unnumbered(
                Test::Lsm303,
                Verdict::Info,
                vec![],
                &["LSM303AH detected (self-test not implemented yet)"],
            ),
            unnumbered(
                Test::Mpu9x50,
                Verdict::Info,
                vec![],
                &["MPU9x50 detected (self-test not implemented yet)"],
            ),
            unnumbered(
                Test::Bmpx80,
                Verdict::Info,
                vec![],
                &["BMP280 detected (self-test not implemented yet)"],
            ),
            unnumbered(
                Test::Ads1292r,
                Verdict::Pass,
                vec![],
                &["PASS: ADS1292R Chip1 detect", "PASS: ADS1292R Chip2 detect"],
            ),
            unnumbered(Test::Led, Verdict::Info, vec![], &leds),
        ],
        verdict: FactoryTestVerdict::Pass,
        failure_mask: 0,
        failure_mask_meant: 0,
        failed: vec![],
        failed_by_print_order: false,
        unread: vec![],
        split: vec![],
    };
    assert_eq!(FactoryTestReport::parse(&shimmer3_pass_report()), expected);
}

#[test]
fn a_shimmer3s_tests_have_no_numbers_and_are_known_by_their_words() {
    let report = FactoryTestReport::parse(&shimmer3_pass_report());
    assert!(report.tests.iter().all(|t| t.id.is_none()));
    let tests: Vec<_> = report.tests.iter().map(|t| t.test).collect();
    assert_eq!(
        tests,
        [
            Some(Test::Model),
            Some(Test::SdCard),
            None,
            Some(Test::Eeprom),
            Some(Test::Lsm303),
            Some(Test::Mpu9x50),
            Some(Test::Bmpx80),
            Some(Test::Ads1292r),
            Some(Test::Led),
        ]
    );
}

#[test]
fn a_line_with_no_number_and_no_words_is_known_by_its_place_among_the_tests() {
    // The Bluetooth module's verdict is a bare ` - PASS` under `BT Module:`: nothing in it names
    // the test, which is the third printed without a number.
    let report = FactoryTestReport::parse(&shimmer3_pass_report());
    let third = report
        .tests
        .iter()
        .filter(|t| t.id.is_none())
        .nth(2)
        .unwrap();
    assert_eq!(third.test, None);
    assert_eq!(third.verdict, Verdict::Pass);
    assert_eq!(third.detail, ["PASS"]);
}

#[test]
fn a_shimmer3s_two_sd_card_lines_and_two_exg_lines_are_a_test_each() {
    let report = FactoryTestReport::parse(&shimmer3_pass_report());
    let count = |test: Test| report.tests.iter().filter(|t| t.test == Some(test)).count();
    assert_eq!(count(Test::SdCard), 1);
    assert_eq!(tested(&report, Test::SdCard).verdict, Verdict::Pass);
    assert_eq!(tested(&report, Test::Ads1292r).verdict, Verdict::Pass);
}

#[test]
fn a_chip_found_and_not_self_tested_reports_without_judging() {
    let report = FactoryTestReport::parse(&shimmer3_pass_report());
    let lsm303 = tested(&report, Test::Lsm303);
    assert_eq!(lsm303.verdict, Verdict::Info);
    assert_eq!(lsm303.values, vec![]);
}

#[test]
fn a_shimmer3s_mcu_io_status_and_bluetooth_fault_counts_are_read() {
    let report = FactoryTestReport::parse(&shimmer3_pass_report());
    assert_eq!(
        report.mcu.last_reset_reason,
        some("Brownout (BOR) (highest priority)")
    );
    assert_eq!(report.mcu.io.docked, Some(false));
    // A Shimmer3 prints no USB line.
    assert_eq!(report.mcu.io.usb_connected, None);
    let count = |name: &str| report.value(name).cloned();
    assert_eq!(
        count("bt_data_rate_test_blockages"),
        Some(Value::Number(0.0))
    );
    assert_eq!(
        count("bt_disconnects_while_streaming"),
        Some(Value::Number(2.0))
    );
    assert_eq!(count("bt_rts_lockups"), Some(Value::Number(0.0)));
    assert_eq!(count("bt_unsolicited_reboots"), Some(Value::Number(1.0)));
    assert_eq!(report.unread, Vec::<String>::new());
}

#[test]
fn a_shimmer3s_overall_result_is_pass_whatever_its_lines_say() {
    // The Shimmer3's firmware sets no bit of the mask, so its Overall Result line does not sum
    // the lines above it.
    let report = FactoryTestReport::parse(&shimmer3_faults_report());
    assert_eq!(report.verdict, FactoryTestVerdict::Pass);
    assert_eq!(report.failure_mask, 0);
    assert!(report.failed.is_empty());
    assert_eq!(
        report.tests,
        [
            unnumbered(Test::Model, Verdict::Fail, vec![], &["FAIL: not set"]),
            unnumbered(
                Test::SdCard,
                Verdict::Fail,
                vec![],
                &["FAIL: SD Card not detected"]
            ),
            unnumbered(
                Test::Bluetooth,
                Verdict::Fail,
                vec![],
                &["FAIL: incorrect BT firmware version"]
            ),
            unnumbered(Test::Eeprom, Verdict::Fail, vec![], &["FAIL: CAT24C16"]),
            unnumbered(
                Test::Lsm303,
                Verdict::Warning,
                vec![],
                &["WARNING: No LSM303 chip detected"]
            ),
            unnumbered(
                Test::Mpu9x50,
                Verdict::Fail,
                vec![],
                &["FAIL: No Gyro chip detected"]
            ),
            unnumbered(
                Test::Bmpx80,
                Verdict::Fail,
                vec![],
                &["FAIL: No BMPx80 detected"]
            ),
            unnumbered(
                Test::Ads1292r,
                Verdict::Fail,
                vec![],
                &["FAIL: ADS1292R test will not work from dock"]
            ),
        ]
    );
    assert_eq!(report.unread, Vec::<String>::new());
}

#[test]
fn a_shimmer3s_two_lines_printed_without_their_leading_space_are_read() {
    let report = FactoryTestReport::parse(&shimmer3_faults_report());
    assert_eq!(
        tested(&report, Test::Ads1292r).detail,
        ["FAIL: ADS1292R test will not work from dock"]
    );
    let report = FactoryTestReport::parse(&framed(&[
        "SPI:",
        "- ADS1292R test not applicable for this model",
    ]));
    assert_eq!(
        tested(&report, Test::Ads1292r).verdict,
        Verdict::NotApplicable
    );
}

#[test]
fn a_mask_on_a_report_without_numbers_is_read_by_print_order_and_says_so() {
    let report = FactoryTestReport::parse(&shimmer3_report_with_a_mask());
    assert_eq!(report.failure_mask, 0x0000_0001);
    assert_eq!(report.failed, [(1, Some(Test::SdCard))]);
    assert!(report.failed_by_print_order);
}

#[test]
fn a_bit_past_the_tests_a_report_without_numbers_printed_names_no_test() {
    let report = FactoryTestReport::parse(&framed(&[
        "SD Card:",
        " - PASS: SD card detected",
        "Overall Result = FAIL (0x00000010)",
    ]));
    assert_eq!(report.failed, [(5, None)]);
}

#[test]
fn each_board_is_known_by_what_its_report_prints() {
    assert_eq!(board(&shimmer3r_main_report()), Some(Board::Shimmer3R));
    assert_eq!(board(&shimmer3r_leds_report()), Some(Board::Shimmer3R));
    assert_eq!(board(&shimmer3_pass_report()), Some(Board::Shimmer3));
    assert_eq!(board(&shimmer3_faults_report()), Some(Board::Shimmer3));
    assert_eq!(board(&verisense_sr68_report()), Some(Board::Verisense));
    assert_eq!(board(&verisense_sr61_report()), Some(Board::Verisense));
    assert_eq!(board(""), None);
    assert_eq!(board("not a report at all"), None);
}

#[test]
fn the_led_states_walk_reads_as_a_shimmer3s_whichever_board_printed_it() {
    // The walk is printed by code both boards share, with no numbers: nothing in it tells them
    // apart, and with no numbers to read, the two read the same.
    assert_eq!(board(&led_states_report()), Some(Board::Shimmer3));
}

#[test]
fn a_verisense_report_is_known_for_the_verisense_reader() {
    let report = FactoryTestReport::parse(&verisense_sr68_report());
    assert_eq!(report.board, Some(Board::Verisense));
    // Its WS_TEST numbers are not a Shimmer3R's.
    assert!(report.tests.iter().all(|t| t.id.is_none()));
}

#[test]
fn text_that_is_no_report_is_known_as_none_and_not_started() {
    let report = FactoryTestReport::parse("hello");
    assert_eq!(report.board, None);
    assert!(!report.started);
    assert_eq!(report.unread, ["hello"]);
}

#[test]
fn a_report_cut_off_mid_line_keeps_what_it_printed() {
    let report = FactoryTestReport::parse(&shimmer3r_report_cut_short());
    assert!(report.started);
    assert!(!report.complete);
    assert_eq!(report.verdict, FactoryTestVerdict::None);
    assert_eq!(tested(&report, Test::Model).verdict, Verdict::Pass);
    // The rail's line gives what it printed; only its limits, cut mid-number, are missing.
    let vref = tested(&report, Test::Vref);
    assert_eq!(vref.verdict, Verdict::Pass);
    assert_eq!(vref.values, vec![n("vref_mv", 2497.0)]);
}

#[test]
fn a_reading_without_its_unit_is_not_read() {
    // A rail's reading cut before its mV, the LSE's error before its ppm, a chip's temperature
    // with neither its degree sign nor `deg`.
    for line in [
        " - S3R_TEST_0007 - PASS: VRef = 2497",
        " - S3R_TEST_0028 - PASS: 32k LSE vs 16M HSE error = +14.2",
        " - S3R_TEST_0016 - PASS: LSM6DSV (25 C)",
    ] {
        let report = FactoryTestReport::parse(&framed(&[line]));
        assert_eq!(report.tests.len(), 1, "{}", line);
        assert_eq!(report.tests[0].verdict, Verdict::Pass, "{}", line);
        assert_eq!(report.tests[0].values, vec![], "{}", line);
    }
}

#[test]
fn a_line_no_rule_reads_is_kept_as_it_came() {
    let report = FactoryTestReport::parse(&framed(&[
        "SPI1:",
        "Some brand new section nobody has seen",
    ]));
    assert_eq!(report.unread, ["Some brand new section nobody has seen"]);
}

#[test]
fn empty_blank_and_garbage_text_reads_as_a_report_not_started() {
    for text in ["", "   ", "not a report at all", " binary", "\u{0}\u{1}"] {
        let report = FactoryTestReport::parse(text);
        assert!(!report.started, "{:?}", text);
        assert_eq!(report.verdict, FactoryTestVerdict::None, "{:?}", text);
        assert!(report.tests.is_empty(), "{:?}", text);
    }
}

#[test]
fn the_led_walks_0027_names_no_bit_and_the_numbering_has_its_gaps() {
    assert_eq!(Test::numbered(27), None);
    assert_eq!(Test::numbered(3), Some(Test::Model));
    assert_eq!(Test::numbered(28), Some(Test::LseCrystal));
    // Nothing between the model test and the MCU's first rail.
    for id in [1, 2, 4, 5, 6] {
        assert_eq!(Test::numbered(id), None, "{}", id);
    }
}

#[test]
fn the_shimmer3rs_numbering_names_only_tests_the_reader_knows() {
    let numbered: Vec<_> = (0..=32)
        .filter_map(|id| Test::numbered(id).map(|t| (id, t)))
        .collect();
    assert_eq!(numbered.len(), 22);
    for (id, test) in numbered {
        assert!(Test::ALL.contains(&test));
        assert_eq!(test.number(), Some(id), "{:?}", test);
    }
}

// Lines whose words another rule could take, read as the firmware means them. Each report is built
// from what the firmware prints at a release (shimmer3r-firmware LogAndStream_Shimmer3R_v1.01.025
// and earlier, shimmer3-firmware LogAndStream_Shimmer3_v1.01.009 and earlier).

#[test]
fn a_gsr_plus_boards_model_line_is_its_model_test_and_its_gsr_test_is_its_own() {
    let mut t = TracedFactoryReports::new("factory_report_gsr_plus_model_line");
    // ShimBrd_parseDaughterCardId names a GSR+ board `Shimmer3 GSR+`, and print_shimmer_model
    // prints it (v1.01.025, hal_FactoryTest.c:414-419); I2C_test prints the GSR rig's tests.
    let report = t.parse(&framed(&[
        "Shimmer model:",
        " - S3R_TEST_0003 - PASS: Shimmer3 GSR+ (SR48-8-1)",
        "I2C4:",
        " - S3R_TEST_0024 - PASS: I2C4",
        " - S3R_TEST_0025 - PASS: GSR signal test",
    ]));
    assert_eq!(
        report.tests,
        [
            numbered(
                3,
                Test::Model,
                Verdict::Pass,
                vec![s("name", "Shimmer3 GSR+"), s("sr_revision", "SR48-8-1")],
                &["PASS: Shimmer3 GSR+ (SR48-8-1)"]
            ),
            numbered(24, Test::I2c4, Verdict::Pass, vec![], &["PASS: I2C4"]),
            numbered(
                25,
                Test::GsrSignal,
                Verdict::Pass,
                vec![],
                &["PASS: GSR signal test"]
            ),
        ]
    );
    let model = Some(Model {
        name: some("Shimmer3 GSR+"),
        sr_revision: some("SR48-8-1"),
    });
    assert_eq!(report.model, model);
    // A Shimmer3's (v1.01.009, 5xx_HAL/hal_FactoryTest.c:70-75), which numbers none.
    let report = t.parse(&framed(&[
        "Shimmer model:",
        " - PASS: Shimmer3 GSR+ (SR48-4-2)",
    ]));
    assert_eq!(tested(&report, Test::Model).verdict, Verdict::Pass);
    assert_eq!(report.test(Test::GsrSignal), None);
    assert_eq!(report.model.and_then(|m| m.sr_revision), some("SR48-4-2"));
}

#[test]
fn each_bluetooth_modules_version_is_read_as_it_answered() {
    let mut t = TracedFactoryReports::new("factory_report_bluetooth_module_versions");
    let mut version = |lines: &[&str]| {
        let report = t.parse(&framed(lines));
        assert_eq!(report.unread, Vec::<String>::new(), "{:?}", lines);
        report.value("bt_module_version").cloned()
    };
    let text = |t: &str| Some(Value::Text(t.to_string()));
    // A Shimmer3R's CYW20820 (v1.01.025, BT_generateCyw20820FirmwareVersionStr, printed by
    // bt_module_test, hal_FactoryTest.c:851).
    let cyw20820 = "CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50";
    let line = format!(" - {}", cyw20820);
    assert_eq!(
        version(&[
            "BT Module:",
            " - MAC ID: E747AA7D2F31",
            &line,
            " - S3R_TEST_0014 - PASS: Correct BT firmware version",
        ]),
        text(cyw20820)
    );
    // A Shimmer3's (v1.01.009, hal_FactoryTest.c:288) prints the module's answer as it came,
    // CRLF and all (RN4X.h): an RN42's and an RN41's over two lines.
    let mut rn = |answer: &str| {
        let line = format!(" - {}", answer);
        let mut lines = vec!["BT Module:", " - MAC ID: E8EB1B713E36"];
        lines.extend(line.split("\r\n"));
        lines.push(" - PASS");
        version(&lines)
    };
    assert_eq!(
        rn("Ver 6.15 04/26/2013\r\n(c) Roving Networks"),
        text("Ver 6.15 04/26/2013 (c) Roving Networks")
    );
    assert_eq!(
        rn("Ver 4.77 05/12/09 \r\n(c) Roving Networks"),
        text("Ver 4.77 05/12/09 (c) Roving Networks")
    );
    assert_eq!(
        rn("RN4678 V1.23 06/30/2021 (c)Microchip Technology Inc"),
        text("RN4678 V1.23 06/30/2021 (c)Microchip Technology Inc")
    );
}

#[test]
fn a_shimmer3s_stack_high_water_is_read() {
    let mut t = TracedFactoryReports::new("factory_report_stack_high_water");
    // print_mcu_details, from v1.01.007 (hal_FactoryTest.c:106-108).
    for (line, high_water) in [
        (" - Stack high-water = 312 of 1024 bytes", 312),
        (" - Stack high-water = 1024 of 1024 bytes (FULL)", 1024),
    ] {
        let report = t.parse(&framed(&[
            "MCU:",
            " - Last reset reason = Brownout (BOR) (highest priority)",
            line,
        ]));
        assert_eq!(report.mcu.stack_high_water, Some(high_water), "{}", line);
        assert_eq!(report.mcu.stack_size, Some(1024), "{}", line);
        assert_eq!(report.unread, Vec::<String>::new(), "{}", line);
    }
}

#[test]
fn the_sd_cards_maker_and_size_are_read_apart() {
    let mut t = TracedFactoryReports::new("factory_report_sd_card_maker_and_size");
    // printSdCardInfo (Core/Src/sdmmc.c): the size straight after the maker from v1.00.049
    // (printSdCardSize), after `, Size=` before; no maker for a card it does not know.
    for (line, maker, size) in [
        (
            " - Manufacturer: SanDisk29.72GB, Manufacture Date=2023-04",
            Some("SanDisk"),
            29.72,
        ),
        (
            " - Manufacturer: Silicon Power7.45GB, Manufacture Date=2023-04",
            Some("Silicon Power"),
            7.45,
        ),
        (
            " - Manufacturer: SanDisk, Size=29.72GB, Manufacture Date=2023-04",
            Some("SanDisk"),
            29.72,
        ),
        (
            " - Manufacturer: 29.72GB, Manufacture Date=2023-04",
            None,
            29.72,
        ),
    ] {
        let report = t.parse(&framed(&["SD Card:", line]));
        let mut values = vec![];
        if let Some(maker) = maker {
            values.push(s("sd_manufacturer", maker));
        }
        values.extend([n("sd_size_gb", size), s("sd_manufacture_date", "2023-04")]);
        assert_eq!(report.values, values, "{}", line);
    }
}

/// The SD card's identity as a Shimmer3R prints it from DEV-1398 (log-and-stream-common
/// `SDCard/shimmer_sd_card_id.c`, ShimSdCardId_reportLine), captured from a Shimmer3R with an
/// Integral 16 GB card on 2 Nov 2026: a brand the maker code does not name, and an OID in hex.
const SD_IDENTITY: [&str; 3] = [
    " - Manufacturer: Integral, Manufacture Date=2025-09",
    " - Model: matches Integral UltimaPro 16GB INMSDH16G10-90U1",
    " - CID: MID=0x6F, OID=0x0303, PNM=SDABC, PRV=1.0, PSN=0xAA001102, Size=14.56GB",
];

/// A Shimmer3R's SD card section: the identity lines `sd`, then its read/write test.
fn sd_identity_text(sd: &[&str]) -> String {
    let mut lines = vec!["SD Card:"];
    lines.extend(sd);
    lines.push(" - S3R_TEST_0013 - PASS: MCU read/write test");
    framed(&lines)
}

fn sd_identity(sd: &[&str]) -> FactoryTestReport {
    FactoryTestReport::parse(&sd_identity_text(sd))
}

#[test]
fn the_sd_cards_model_and_cid_are_read() {
    let mut t = TracedFactoryReports::new("factory_report_sd_card_identity");
    let report = t.parse(&sd_identity_text(&SD_IDENTITY));
    assert_eq!(
        report.values,
        vec![
            s("sd_manufacturer", "Integral"),
            s("sd_manufacture_date", "2025-09"),
            n("sd_model_recognised", 1.0),
            s("sd_model", "Integral UltimaPro 16GB INMSDH16G10-90U1"),
            n("sd_cid_available", 1.0),
            n("sd_mid", f64::from(0x6F_u8)),
            s("sd_oid", "0x0303"),
            s("sd_pnm", "SDABC"),
            s("sd_prv", "1.0"),
            n("sd_psn", f64::from(0xAA00_1102_u32)),
            n("sd_size_gb", 14.56),
        ]
    );
    assert_eq!(report.unread, Vec::<String>::new());
    let sd = report.test(Test::SdCard).unwrap();
    assert_eq!((sd.id, sd.verdict), (Some(13), Verdict::Pass));
}

#[test]
fn the_cids_oid_and_pnm_are_kept_as_printed() {
    let mut t = TracedFactoryReports::new("factory_report_sd_card_cid_as_printed");
    // Hex where a byte is not printable: a Verbatim 47041's PNM is "SD" and three zero bytes.
    let hex = t.parse(&sd_identity_text(&[
        " - Manufacturer: Verbatim, Manufacture Date=2026-07",
        " - Model: matches Verbatim 32GB industrial 47041",
        " - CID: MID=0x9F, OID=0x0303, PNM=0x5344000000, PRV=2.0, PSN=0x00004953, Size=29.12GB",
    ]));
    assert_eq!(
        hex.value("sd_mid"),
        Some(&Value::Number(f64::from(0x9F_u8)))
    );
    assert_eq!(hex.value("sd_oid"), Some(&Value::Text("0x0303".into())));
    assert_eq!(
        hex.value("sd_pnm"),
        Some(&Value::Text("0x5344000000".into()))
    );
    assert_eq!(
        hex.value("sd_psn"),
        Some(&Value::Number(f64::from(0x4953_u32)))
    );
    assert_eq!(hex.unread, Vec::<String>::new());

    // A Silicon Power card's PNM ends in a space, which the width keeps.
    let space = t.parse(&sd_identity_text(&[
        " - Manufacturer: Silicon Power, Manufacture Date=2026-06",
        " - Model: matches Silicon Power 16GB SP016GBSTHBU1V10SP",
        " - CID: MID=0x9F, OID=TI, PNM=SPCC , PRV=2.0, PSN=0x27780191, Size=14.48GB",
    ]));
    assert_eq!(space.value("sd_pnm"), Some(&Value::Text("SPCC ".into())));
    assert_eq!(space.value("sd_size_gb"), Some(&Value::Number(14.48)));
}

#[test]
fn a_card_the_firmware_does_not_recognise_has_no_model() {
    let report = sd_identity(&[
        " - Manufacturer: Unknown (0x6F), Manufacture Date=2025-09",
        " - Model: not recognised",
        " - CID: MID=0x6F, OID=0x0303, PNM=SDABC, PRV=1.0, PSN=0xAA001102, Size=14.56GB",
    ]);
    assert_eq!(
        report.value("sd_manufacturer"),
        Some(&Value::Text("Unknown (0x6F)".into()))
    );
    assert_eq!(
        report.value("sd_model_recognised"),
        Some(&Value::Number(0.0))
    );
    assert_eq!(report.value("sd_model"), None);
    assert_eq!(
        report.value("sd_mid"),
        Some(&Value::Number(f64::from(0x6F_u8)))
    );
}

#[test]
fn a_card_that_failed_to_initialise_has_no_cid() {
    let report = sd_identity(&[" - CID: unavailable (card not initialised)"]);
    assert_eq!(report.values, vec![n("sd_cid_available", 0.0)]);
    assert_eq!(report.unread, Vec::<String>::new());
}

#[test]
fn a_shimmer3_gives_its_sd_cards_identity_to_its_sd_test() {
    // shimmer3-firmware from DEV-1405 (hal_FactoryTest.c, sd_card_test): undocked, the lines come
    // after the read/write test has initialised the card; docked, it cannot reach the card, so
    // they are the copy from its last undock, or `unavailable` before the docked FAIL.
    let mut t = TracedFactoryReports::new("factory_report_shimmer3_sd_card_identity");
    let undocked = t.parse(&framed(&[
        "SD Card:",
        " - PASS: SD card detected",
        " - Manufacturer: SanDisk, Manufacture Date=2020-06",
        " - Model: matches SanDisk 8GB SDSDQAB-008G",
        " - CID: MID=0x03, OID=SD, PNM=SS08G, PRV=8.0, PSN=0x1C2EADFE, Size=7.40GB",
        " - PASS: SD card read/write test",
    ]));
    let sd = undocked.test(Test::SdCard).unwrap();
    assert_eq!(sd.verdict, Verdict::Pass);
    assert_eq!(
        sd.value("sd_model"),
        Some(&Value::Text("SanDisk 8GB SDSDQAB-008G".into()))
    );
    assert_eq!(
        sd.value("sd_psn"),
        Some(&Value::Number(f64::from(0x1C2E_ADFE_u32)))
    );
    assert_eq!(undocked.value("sd_size_gb"), Some(&Value::Number(7.40)));
    assert_eq!(undocked.unread, Vec::<String>::new());

    let docked = t.parse(&framed(&[
        "SD Card:",
        " - PASS: SD card detected",
        " - CID: unavailable (not read since boot, undock to read it)",
        " - FAIL: Shimmer is docked so SD card test can not be performed",
    ]));
    let sd = docked.test(Test::SdCard).unwrap();
    assert_eq!(sd.verdict, Verdict::Fail);
    assert_eq!(sd.value("sd_cid_available"), Some(&Value::Number(0.0)));
    assert_eq!(docked.unread, Vec::<String>::new());
}

#[test]
fn lines_that_only_look_like_the_sd_cards_identity_are_not_read_as_it() {
    // A model that is neither form, and CIDs a field short, a field too wide or out of order.
    for line in [
        " - Model: SDSDQAB-008G",
        " - Model: matches",
        " - CID: MID=0x6F, OID=0x0303, PNM=SDABC, PRV=1.0, PSN=0xAA001102",
        " - CID: MID=0x6F, OID=0x0303, PNM=SDABCD, PRV=1.0, PSN=0xAA001102, Size=14.56GB",
        " - CID: OID=0x0303, MID=0x6F, PNM=SDABC, PRV=1.0, PSN=0xAA001102, Size=14.56GB",
        " - CID: MID=0x6F, OID=0x0303, PNM=SDABC, PRV=1, PSN=0xAA001102, Size=14.56GB",
    ] {
        let report = FactoryTestReport::parse(&framed(&["SD Card:", line]));
        assert_eq!(report.values, Vec::new(), "{}", line);
        assert_eq!(report.unread, vec![line.to_string()], "{}", line);
    }
}

/// A Shimmer3R's MCU, battery and SD card tests as v1.01.025 prints them, tests 7 to 12 each with
/// its verdict, its SD card's line `sd`, then its Overall Result line; and its firmware version
/// line where `firmware`.
fn sd_card_report(firmware: bool, verdicts: [&str; 6], sd: &str, mask: &str) -> String {
    let [vref, vcore, vbatt_pin, temperature, vbatt, charger] = verdicts;
    let lines = [
        format!(" - S3R_TEST_0007 - {}: VRef = 3002mV (2920-3080mV)", vref),
        format!(" - S3R_TEST_0008 - {}: VCore = 1213mV (900-1800mV)", vcore),
        format!(
            " - S3R_TEST_0009 - {}: VBatt pin = 1987mV (1710-2200mV)",
            vbatt_pin
        ),
        format!(" - S3R_TEST_0010 - {}: Temperature = 27 degC", temperature),
        format!(" - S3R_TEST_0011 - {}: VBatt = 4012mV (2980-4750mV)", vbatt),
        format!(
            " - S3R_TEST_0012 - {}: Charger chip status = Unknown",
            charger
        ),
        "SD Card:".to_string(),
        " - Manufacturer: SanDisk29.72GB, Manufacture Date=2023-04".to_string(),
        sd.to_string(),
        format!("Overall Result = FAIL ({})", mask),
    ];
    let mut all: Vec<&str> = Vec::new();
    if firmware {
        all.push("Firmware version: v1.01.025");
    }
    all.push("MCU:");
    all.extend(lines.iter().map(String::as_str));
    framed(&all)
}

const SD_READ_WRITE_FAILED: &str = " - S3R_TEST_0013 - FAIL: MCU read/write test";

#[test]
fn an_sd_cards_failure_added_to_the_mask_is_read_as_the_tests_the_firmware_meant() {
    let mut t = TracedFactoryReports::new("factory_report_sd_failure_added_to_the_mask");
    // sd_card_test adds the SD test's 1-bit sdBadFile shifted by 6 to the mask
    // (`testResult += ShimSd_test1() << 6`, hal_FactoryTest.c:822 from v1.00.019), then sets
    // S3R_TEST_0013's bit: 0x40 sets S3R_TEST_0007's bit where it is clear, and otherwise carries
    // through the set bits from it into the first clear one.
    let pass = "PASS";
    let fail = "FAIL";
    let cases = [
        // Nothing else failed: S3R_TEST_0007's bit, though VRef passed.
        (
            [pass; 6],
            "0x00001040",
            0x0000_1000,
            vec![(13, Some(Test::SdCard))],
        ),
        // VRef failed: 0x40 + 0x40 carries into VCore's bit, though VCore passed.
        (
            [fail, pass, pass, pass, pass, pass],
            "0x00001080",
            0x0000_1040,
            vec![(7, Some(Test::Vref)), (13, Some(Test::SdCard))],
        ),
        // VRef and VCore failed: the carry runs on into the VBatt pin's bit.
        (
            [fail, fail, pass, pass, pass, pass],
            "0x00001100",
            0x0000_10C0,
            vec![
                (7, Some(Test::Vref)),
                (8, Some(Test::Vcore)),
                (13, Some(Test::SdCard)),
            ],
        ),
        // All six failed: the carry ends in the SD test's own bit, and none of theirs is left.
        (
            [fail; 6],
            "0x00001000",
            0x0000_1FC0,
            vec![
                (7, Some(Test::Vref)),
                (8, Some(Test::Vcore)),
                (9, Some(Test::VbattPin)),
                (10, Some(Test::McuTemperature)),
                (11, Some(Test::BatteryVoltage)),
                (12, Some(Test::Charger)),
                (13, Some(Test::SdCard)),
            ],
        ),
    ];
    for (verdicts, printed, meant, failed) in cases {
        let text = sd_card_report(true, verdicts, SD_READ_WRITE_FAILED, printed);
        let report = t.parse(&text);
        let printed = u32::from_str_radix(&printed[2..], 16).unwrap();
        assert_eq!(report.failure_mask, printed);
        assert_eq!(report.failure_mask_meant, meant, "{:#010x}", printed);
        assert_eq!(report.failed, failed, "{:#010x}", printed);
    }
}

#[test]
fn a_mask_nothing_was_added_to_stands_as_printed() {
    // Firmware before v1.00.019 sets only S3R_TEST_0013's bit (v1.00.017, hal_FactoryTest.c:411),
    // and prints no firmware version line: the verdicts printed agree with the mask as printed.
    let report = FactoryTestReport::parse(&sd_card_report(
        false,
        ["PASS"; 6],
        SD_READ_WRITE_FAILED,
        "0x00001000",
    ));
    assert_eq!(report.failure_mask_meant, 0x0000_1000);
    assert_eq!(report.failed, [(13, Some(Test::SdCard))]);
    // From v1.00.019 to v1.01.005, which add it and print no firmware version line, the verdicts
    // say which.
    let report = FactoryTestReport::parse(&sd_card_report(
        false,
        ["PASS"; 6],
        SD_READ_WRITE_FAILED,
        "0x00001040",
    ));
    assert_eq!(report.failure_mask_meant, 0x0000_1000);
    // A card not detected adds nothing (hal_FactoryTest.c:807-808).
    let report = FactoryTestReport::parse(&sd_card_report(
        true,
        ["FAIL", "PASS", "PASS", "PASS", "PASS", "PASS"],
        " - S3R_TEST_0013 - FAIL: not detected",
        "0x00001040",
    ));
    assert_eq!(report.failure_mask_meant, 0x0000_1040);
    assert_eq!(
        report.failed,
        [(7, Some(Test::Vref)), (13, Some(Test::SdCard))]
    );
}

// --- The conformance traces ---------------------------------------------------------------------

/// The Shimmer3R's reports, everything with three tests failing and with its faults, read as the C
/// ABI gives them; the cases the firmware's words mislead are traced by the tests above.
#[test]
fn the_shimmer3r_reports_are_kept_as_a_trace() {
    let mut t = TracedFactoryReports::new("factory_report_shimmer3r");
    let report = t.parse(&shimmer3r_main_report());
    assert_eq!(report.board, Some(Board::Shimmer3R));
    assert_eq!(report.failure_mask, 0x0011_2000);
    let report = t.parse(&shimmer3r_faults_report());
    assert!(report.complete);
}

/// The Shimmer3's reports, passing and with its faults, read as the C ABI gives them.
#[test]
fn the_shimmer3_reports_are_kept_as_a_trace() {
    let mut t = TracedFactoryReports::new("factory_report_shimmer3");
    let report = t.parse(&shimmer3_pass_report());
    assert_eq!(report.board, Some(Board::Shimmer3));
    let report = t.parse(&shimmer3_faults_report());
    assert_eq!(report.board, Some(Board::Shimmer3));
}
