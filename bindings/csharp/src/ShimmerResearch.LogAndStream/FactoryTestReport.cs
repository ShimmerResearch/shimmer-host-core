using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using ShimmerResearch.LogAndStream.Interop;

namespace ShimmerResearch.LogAndStream
{
    /// <summary>
    /// Named fields, in the order the library gives them: each a number (a double) or text (a
    /// string). A field the report did not print is not there. A flag is 1 or 0; an enum's value is
    /// text, its name in capitals ("PASS", "SD_CARD"). A record of a file written beside a data file
    /// (<see cref="FileRecords"/>) is read the same way.
    /// </summary>
    public sealed class ReportFields : IReadOnlyDictionary<string, object>
    {
        private readonly List<KeyValuePair<string, object>> _fields;

        internal ReportFields(List<KeyValuePair<string, object>> fields) { _fields = fields; }

        /// <summary>A number field's value.</summary>
        /// <exception cref="KeyNotFoundException">No such field.</exception>
        /// <exception cref="InvalidCastException">The field is text.</exception>
        public double Number(string key) => (double)this[key];

        /// <summary>A text field's value.</summary>
        /// <exception cref="KeyNotFoundException">No such field.</exception>
        /// <exception cref="InvalidCastException">The field is a number.</exception>
        public string Text(string key) => (string)this[key];

        public object this[string key] => TryGetValue(key, out var v) ? v : throw new KeyNotFoundException(key);
        public IEnumerable<string> Keys => _fields.Select(f => f.Key);
        public IEnumerable<object> Values => _fields.Select(f => f.Value);
        public int Count => _fields.Count;
        public bool ContainsKey(string key) => _fields.Any(f => f.Key == key);

        public bool TryGetValue(string key, out object value)
        {
            foreach (var f in _fields)
                if (f.Key == key) { value = f.Value; return true; }
            value = null!;
            return false;
        }

        public IEnumerator<KeyValuePair<string, object>> GetEnumerator() => _fields.GetEnumerator();
        IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();
    }

    /// <summary>
    /// A Shimmer3's or Shimmer3R's factory test report, read test by test from the text the firmware
    /// printed (a FactoryTestResult's report, whole or cut short), by the library's reader.
    /// </summary>
    /// <remarks>
    /// Nothing is refused: text that is no report reads as a report not started. <see cref="Fields"/>
    /// are the report's own: started and complete, board, firmware, date, time_utc, the temperature
    /// range, the model, the MCU's lines and I/O status, the Overall Result's verdict, failure_mask
    /// (as printed), failure_mask_meant (with what a Shimmer3R's SD card test adds taken out),
    /// failed_by_print_order, then the values printed outside the tests (charging_status,
    /// sd_manufacturer, bt_module_version, ...).
    /// </remarks>
    public sealed class FactoryTestReport
    {
        private FactoryTestReport(ReportFields fields, IReadOnlyList<TestResult> tests, IReadOnlyList<FailedTest> failed)
        {
            Fields = fields;
            Tests = tests;
            Failed = failed;
        }

        /// <summary>One test as the report printed it.</summary>
        /// <param name="Number">The number printed, S3R_TEST_00nn; null where the line printed none, as a Shimmer3's do.</param>
        /// <param name="Test">Which test it is ("VREF", "SD_CARD", ...); null for one the reader does not know.</param>
        /// <param name="Verdict">PASS, FAIL, WARNING, NOT_APPLICABLE, INFO or MISSING.</param>
        /// <param name="Detail">Its text: the line after its number, then each line printed under it.</param>
        /// <param name="Fields">All its fields, those above with the values its lines give ("vref_mv",
        /// "temperature_c", and for a test the reader does not know each "printed_" name).</param>
        public sealed record TestResult(int? Number, string? Test, string Verdict, IReadOnlyList<string> Detail, ReportFields Fields);

        /// <summary>A test the firmware meant to fail: its bit's number (n for bit n - 1) and the test it names, or null.</summary>
        public sealed record FailedTest(int Number, string? Test);

        /// <summary>The report's own fields.</summary>
        public ReportFields Fields { get; }

        /// <summary>Each test, in the order printed.</summary>
        public IReadOnlyList<TestResult> Tests { get; }

        /// <summary>The tests the mask the firmware meant names, in order of their bits.</summary>
        public IReadOnlyList<FailedTest> Failed { get; }

        /// <summary>The Overall Result line's verdict, "PASS" or "FAIL"; null where the report printed none.</summary>
        public string? Verdict => Fields.TryGetValue("verdict", out var v) ? (string)v : null;

        /// <summary>Reads a Shimmer3's or Shimmer3R's report from its text.</summary>
        public static FactoryTestReport Parse(string text)
        {
            if (text == null) throw new ArgumentNullException(nameof(text));
            Library.EnsureLoaded();
            return Read(Native.shimmer_logandstream_factory_test_report_parse(Utf8.Z(text)));
        }

        /// <summary>
        /// Reads a Verisense's report from its text, into the same shape: its <see cref="Fields"/> are
        /// started and complete, board (VERISENSE), the firmware's numbers and numbering (CURRENT or
        /// LEGACY), the temperature range, the MCU's lines, the model's, the Overall Result's verdict,
        /// failure_mask, and the lines no rule read (unread) or the firmware ran together (split);
        /// each test's number is its WS_TEST_00nn, and <see cref="Failed"/> the mask's bits.
        /// </summary>
        public static FactoryTestReport ParseVerisense(string text)
        {
            if (text == null) throw new ArgumentNullException(nameof(text));
            Library.EnsureLoaded();
            return Read(Native.shimmer_logandstream_verisense_factory_test_report_parse(Utf8.Z(text)));
        }

        private static FactoryTestReport Read(FactoryTestReportHandle handle)
        {
            using var r = handle;
            if (r.IsInvalid) throw new ArgumentException("the shimmer-logandstream library read no report from this text");
            var count = Native.shimmer_logandstream_factory_test_report_record_count(r);
            var fields = Record(r, 0);
            var tests = new List<TestResult>();
            for (uint record = 1; record < count; record++)
            {
                var f = Record(r, record);
                var detail = f.TryGetValue("detail", out var d) && (string)d != "" ? ((string)d).Split('\n') : Array.Empty<string>();
                tests.Add(new TestResult(
                    f.TryGetValue("number", out var n) ? (int)(double)n : null,
                    f.TryGetValue("test", out var t) ? (string)t : null,
                    (string)f["verdict"],
                    detail,
                    f));
            }
            var failed = new List<FailedTest>();
            var failedCount = Native.shimmer_logandstream_factory_test_report_failed_count(r);
            for (uint i = 0; i < failedCount; i++)
                failed.Add(new FailedTest(
                    Native.shimmer_logandstream_factory_test_report_failed_number(r, i),
                    Utf8.Read(Native.shimmer_logandstream_factory_test_report_failed_test(r, i))));
            return new FactoryTestReport(fields, tests, failed);
        }

        private static ReportFields Record(FactoryTestReportHandle r, uint record)
        {
            var count = Native.shimmer_logandstream_factory_test_report_field_count(r, record);
            var fields = new List<KeyValuePair<string, object>>((int)count);
            for (uint i = 0; i < count; i++)
            {
                var key = Utf8.Read(Native.shimmer_logandstream_factory_test_report_field_key(r, record, i)) ?? "";
                var text = Utf8.Read(Native.shimmer_logandstream_factory_test_report_field_text(r, record, i));
                object value = text ?? (object)Native.shimmer_logandstream_factory_test_report_field_number(r, record, i);
                fields.Add(new KeyValuePair<string, object>(key, value));
            }
            return new ReportFields(fields);
        }
    }
}
