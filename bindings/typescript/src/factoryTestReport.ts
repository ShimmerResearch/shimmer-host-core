/** The Shimmer3, Shimmer3R and Verisense factory test reports, read test by test by the
 * shimmer-host-core library through its C ABI. */

import type { Core, Handle } from "./core.ts";
import type { HostCore } from "./library.ts";
import type { FieldRecord } from "./types.ts";

/** One test as the report printed it. */
export interface FactoryTestReportTest {
  /** The number printed, S3R_TEST_00nn; undefined where the line printed none, as a Shimmer3's do. */
  readonly number?: number;
  /** The test ("MODEL", "VREF", "SD_CARD", ...); undefined for one the reader does not know. */
  readonly test?: string;
  /** PASS, FAIL, WARNING, NOT_APPLICABLE, INFO or MISSING. */
  readonly verdict: string;
  /** Its lines: the line after its number, then each line printed under it. */
  readonly detail: readonly string[];
  /** Every field of its record, `number`, `test`, `verdict` and `detail` among them, then the values
   * its lines give ("vref_mv", "temperature_c") and, for a test the reader does not know, each
   * `name = number` it printed as "printed_<name>". */
  readonly fields: FieldRecord;
}

/** A bit of the mask the firmware meant: its number (n for bit n - 1) and the test it names. */
export interface FactoryTestReportFailure {
  readonly number: number;
  /** As a test's `test` names it; undefined where the bit names none. */
  readonly test?: string;
}

/**
 * A factory test report a Shimmer3 or Shimmer3R printed (a FACTORY_TEST_RESULT's `report`, whole or
 * cut short), read: `FactoryTestReport.parse()`; a Verisense's is `FactoryTestReport.parseVerisense()`'s.
 * Nothing is refused, and text that is no report reads as a report not started.
 *
 * `fields` are the report's own, named as the library names them in every binding: started and
 * complete (1 or 0), board (SHIMMER3R, SHIMMER3 or VERISENSE), firmware, date, time_utc, the
 * temperature range, the model, the MCU's lines and I/O status, the Overall Result line's verdict
 * (PASS or FAIL), failure_mask as printed and failure_mask_meant (without what a Shimmer3R's SD card
 * test adds to it), failed_by_print_order, then the report's own values (charging_status,
 * sd_manufacturer, bt_module_version, ...). A value the report did not print is not there.
 * `tests` are its tests in the order printed, and `failed` the tests the meant mask names.
 */
export interface FactoryTestReport {
  readonly fields: FieldRecord;
  readonly tests: readonly FactoryTestReportTest[];
  readonly failed: readonly FactoryTestReportFailure[];
}

export const FactoryTestReport = {
  /** The report a Shimmer3 or Shimmer3R printed for its factory test (a FACTORY_TEST_RESULT's
   * report), read test by test. */
  parse(lib: HostCore, text: string): FactoryTestReport {
    return readFactoryTestReport(lib.core, lib.core.logandstreamFactoryTestReportParse(text));
  },

  /** The report a Verisense printed for its factory test, whole or cut short, read test by test as a
   * Shimmer's is: its own fields (firmware_major, numbering, the MCU's and the model's lines, the
   * Overall Result's verdict and failure_mask), its tests (VCORE ... BOOTLOADER) and the failed
   * tests the mask names. */
  parseVerisense(lib: HostCore, text: string): FactoryTestReport {
    return readFactoryTestReport(lib.core, lib.core.verisenseFactoryTestReportParse(text));
  },
};

/** The report the core's handle `r` holds, the handle freed after. */
function readFactoryTestReport(core: Core, r: Handle): FactoryTestReport {
  if (!r) throw new Error("the shimmer-host-core library read no report");
  try {
    const records = Array.from({ length: core.factoryTestReportRecordCount(r) }, (_, i) => readRecord(core, r, i));
    const tests = records.slice(1).map((fields): FactoryTestReportTest => {
      const detail = String(fields["detail"] ?? "");
      return {
        ...(typeof fields["number"] === "number" ? { number: fields["number"] } : {}),
        ...(typeof fields["test"] === "string" ? { test: fields["test"] } : {}),
        verdict: String(fields["verdict"] ?? ""),
        detail: detail === "" ? [] : detail.split("\n"),
        fields,
      };
    });
    const failed = Array.from({ length: core.factoryTestReportFailedCount(r) }, (_, i): FactoryTestReportFailure => {
      const test = core.factoryTestReportFailedTest(r, i);
      return { number: core.factoryTestReportFailedNumber(r, i), ...(test === null ? {} : { test }) };
    });
    return { fields: records[0] ?? {}, tests, failed };
  } finally {
    core.factoryTestReportFree(r);
  }
}

/** Record `record`'s fields, in order. */
function readRecord(core: Core, r: Handle, record: number): FieldRecord {
  const fields: Record<string, number | string> = {};
  for (let i = 0, n = core.factoryTestReportFieldCount(r, record); i < n; i++) {
    const key = core.factoryTestReportFieldKey(r, record, i) ?? "";
    fields[key] = core.factoryTestReportFieldText(r, record, i) ?? core.factoryTestReportFieldNumber(r, record, i);
  }
  return fields;
}
