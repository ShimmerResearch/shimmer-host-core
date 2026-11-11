// A factory test's report, read test by test (C ABI 19).

import 'dart:ffi';

import 'package:ffi/ffi.dart';

import 'core.dart';
import 'native.dart';
import 'verisense.dart' show VerisenseField, VerisenseRecord;

/// One test, as the report printed it.
final class FactoryTestReportTest {
  const FactoryTestReportTest({
    required this.number,
    required this.test,
    required this.verdict,
    required this.detail,
    required this.fields,
  });

  /// The number printed, S3R_TEST_00nn; null where the line printed none, as a Shimmer3's do.
  final int? number;

  /// The test (`MODEL`, `VREF`, `SD_CARD`, ...); null for one the reader does not know.
  final String? test;

  /// PASS, FAIL, WARNING, NOT_APPLICABLE, INFO or MISSING.
  final String verdict;

  /// Its text: the line after its number, then each line printed under it.
  final List<String> detail;

  /// All its fields: the four above, then the values its lines give (`vref_mv`, `temperature_c`,
  /// ...), and for a test the reader does not know each `name = number` it printed, as
  /// `printed_<name>`.
  final VerisenseRecord fields;
}

/// A test that failed, as the mask the firmware meant names it.
final class FactoryTestFailedTest {
  const FactoryTestFailedTest(this.number, this.test);

  /// n for bit n - 1: on a Shimmer3R, S3R_TEST_000n.
  final int number;

  /// The test it names, as [FactoryTestReportTest.test] names it; null where it names none.
  final String? test;

  @override
  bool operator ==(Object other) => other is FactoryTestFailedTest && other.number == number && other.test == test;

  @override
  int get hashCode => Object.hash(number, test);
}

/// The report a Shimmer3 or Shimmer3R printed for its factory test (a FACTORY_TEST_RESULT's message,
/// whole or cut short), read test by test. Nothing is refused: text that is no report reads as a
/// report not started.
///
/// Every part is named fields, as a Verisense payload's are ([VerisenseRecord]): an enum's value is
/// text, its name in capitals, a flag is 1 or 0, and a value the report did not print is not there.
/// [fields] are the report's own: `started` and `complete`; `board` (SHIMMER3R, SHIMMER3 or
/// VERISENSE); `firmware`, `date`, `time_utc`; the model, the MCU's lines and its I/O status; the
/// Overall Result line's `verdict` (PASS or FAIL); `failure_mask` as printed and
/// `failure_mask_meant`, the mask the firmware meant (a Shimmer3R adds 0x40 to it where its SD card
/// fails its read and write, and that is taken out); then the report's own values
/// (`charging_status`, `sd_size_gb`, `bt_module_version`, ...).
final class FactoryTestReport {
  const FactoryTestReport(this.fields, this.tests, this.failed);

  final VerisenseRecord fields;

  /// In the order printed.
  final List<FactoryTestReportTest> tests;
  final List<FactoryTestFailedTest> failed;

  /// The Overall Result line's verdict, PASS or FAIL; null where the report has none.
  String? get verdict => fields.text('verdict');

  /// Reads a report from the text a Shimmer3 or Shimmer3R printed.
  static FactoryTestReport parse(String text) {
    checkAbi();
    return using((a) => _read(shimmer_logandstream_factory_test_report_parse(stringIn(a, text))));
  }

  /// Reads a report from the text a Verisense printed over USB (C ABI 20), into the same fields:
  /// its `board` is VERISENSE.
  static FactoryTestReport parseVerisense(String text) {
    checkAbi();
    return using((a) => _read(shimmer_logandstream_verisense_factory_test_report_parse(stringIn(a, text))));
  }

  static FactoryTestReport _read(Pointer<ShimmerFactoryTestReport> r) {
    if (r == nullptr) throw StateError('the shimmer-logandstream library could not read a factory test report');
    try {
      final records = [
        for (var record = 0; record < shimmer_logandstream_factory_test_report_record_count(r); record++)
          VerisenseRecord([
            for (var i = 0; i < shimmer_logandstream_factory_test_report_field_count(r, record); i++)
              _field(
                string(shimmer_logandstream_factory_test_report_field_key(r, record, i)) ?? '',
                string(shimmer_logandstream_factory_test_report_field_text(r, record, i)),
                shimmer_logandstream_factory_test_report_field_number(r, record, i),
              ),
          ]),
      ];
      final tests = [
        for (final fields in records.skip(1))
          FactoryTestReportTest(
            number: fields.number('number')?.toInt(),
            test: fields.text('test'),
            verdict: fields.text('verdict') ?? '',
            detail: (fields.text('detail') ?? '').isEmpty ? const [] : fields.text('detail')!.split('\n'),
            fields: fields,
          ),
      ];
      final failed = [
        for (var i = 0; i < shimmer_logandstream_factory_test_report_failed_count(r); i++)
          FactoryTestFailedTest(
            shimmer_logandstream_factory_test_report_failed_number(r, i),
            string(shimmer_logandstream_factory_test_report_failed_test(r, i)),
          ),
      ];
      return FactoryTestReport(records.first, tests, failed);
    } finally {
      shimmer_logandstream_factory_test_report_free(r);
    }
  }
}

VerisenseField _field(String key, String? text, double number) =>
    text != null ? VerisenseField.text(key, text) : VerisenseField.number(key, number);
