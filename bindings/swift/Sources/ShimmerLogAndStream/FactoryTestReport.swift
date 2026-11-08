import CShimmerLogAndStream
import Foundation

/// The report a Shimmer3 or Shimmer3R printed for its factory test (a FACTORY_TEST_RESULT's
/// message, whole or cut short), read test by test by the shimmer-logandstream library every
/// platform uses, here through its C ABI. Nothing is refused: text that is no report reads as a
/// report not started.
///
/// Every part is named fields, as a Verisense payload's are (`VerisenseRecord`): an enum's value is
/// text, its name in capitals, a flag is 1 or 0, and a value the report did not print is not there.
/// `fields` are the report's own: `started` and `complete`; `board` (SHIMMER3R, SHIMMER3 or
/// VERISENSE); `firmware`, `date`, `time_utc`; the model, the MCU's lines and its I/O status; the
/// Overall Result line's `verdict` (PASS or FAIL); `failure_mask` as printed and
/// `failure_mask_meant`, the mask the firmware meant (a Shimmer3R adds 0x40 to it where its SD card
/// fails its read and write, and that is taken out); then the report's own values
/// (`charging_status`, `sd_size_gb`, `bt_module_version`, ...).
public struct FactoryTestReport: Equatable, Sendable {
    /// One test, as the report printed it.
    public struct TestResult: Equatable, Sendable {
        /// The number printed, S3R_TEST_00nn; nil where the line printed none, as a Shimmer3's do.
        public var number: Int?
        /// The test (`MODEL`, `VREF`, `SD_CARD`, ...); nil for one the reader does not know.
        public var test: String?
        /// PASS, FAIL, WARNING, NOT_APPLICABLE, INFO or MISSING.
        public var verdict: String
        /// Its text: the line after its number, then each line printed under it.
        public var detail: [String]
        /// All its fields: the four above, then the values its lines give (`vref_mv`,
        /// `temperature_c`, ...), and for a test the reader does not know each `name = number` it
        /// printed, as `printed_<name>`.
        public var fields: VerisenseRecord
    }

    /// A test that failed, as the mask the firmware meant names it.
    public struct FailedTest: Equatable, Sendable {
        /// n for bit n - 1: on a Shimmer3R, S3R_TEST_000n.
        public var number: Int
        /// The test it names, as `TestResult.test` names it; nil where it names none.
        public var test: String?

        public init(number: Int, test: String?) {
            self.number = number
            self.test = test
        }
    }

    public var fields: VerisenseRecord
    /// In the order printed.
    public var tests: [TestResult]
    public var failed: [FailedTest]

    /// Reads a report from the text the device printed.
    public static func parse(_ text: String) -> FactoryTestReport {
        read(shimmer_logandstream_factory_test_report_parse(text))
    }

    /// Reads a Verisense's report from the text it printed, into the same shape: `fields` are its
    /// own (`started`, `complete`, `board` VERISENSE, `firmware_major`, `firmware_minor`,
    /// `firmware_internal`, `numbering` CURRENT or LEGACY, the MCU's and the model's lines, `verdict`,
    /// `failure_mask`, and `unread` and `split` where there are any); each test is known by its words
    /// (`VCORE`, `LF_CRYSTAL`, `IMU`, ...), numbered WS_TEST_00nn; and the failed tests are the
    /// mask's bits, each named by the test the report printed with its number.
    public static func parseVerisense(_ text: String) -> FactoryTestReport {
        read(shimmer_logandstream_verisense_factory_test_report_parse(text))
    }

    private static func read(_ r: OpaquePointer?) -> FactoryTestReport {
        guard let r else {
            preconditionFailure("the shimmer-logandstream library could not read a factory test report")
        }
        defer { shimmer_logandstream_factory_test_report_free(r) }
        let records = (0..<shimmer_logandstream_factory_test_report_record_count(r)).map { record in
            verisenseRecord(
                shimmer_logandstream_factory_test_report_field_count(r, record),
                key: { shimmer_logandstream_factory_test_report_field_key(r, record, $0) },
                number: { shimmer_logandstream_factory_test_report_field_number(r, record, $0) },
                text: { shimmer_logandstream_factory_test_report_field_text(r, record, $0) })
        }
        let tests = records.dropFirst().map { fields -> TestResult in
            let detail = fields.text("detail") ?? ""
            return TestResult(
                number: fields.number("number").map { Int($0) }, test: fields.text("test"),
                verdict: fields.text("verdict") ?? "",
                detail: detail.isEmpty ? [] : detail.components(separatedBy: "\n"), fields: fields)
        }
        let failed = (0..<shimmer_logandstream_factory_test_report_failed_count(r)).map { i in
            FailedTest(
                number: Int(shimmer_logandstream_factory_test_report_failed_number(r, i)),
                test: string(shimmer_logandstream_factory_test_report_failed_test(r, i)))
        }
        return FactoryTestReport(fields: records[0], tests: Array(tests), failed: failed)
    }

    /// The Overall Result line's verdict, PASS or FAIL; nil where the report has none.
    public var verdict: String? {
        fields.text("verdict")
    }
}
