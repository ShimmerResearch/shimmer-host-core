/** A Verisense's factory test report, read test by test as a Shimmer's is. */

import { readFactoryTestReport, type FactoryTestReport } from "../factoryTestReport.ts";
import type { HostCore } from "../library.ts";

/** The report a Verisense printed for its factory test, whole or cut short, read test by test as a
 * Shimmer's is: its own fields (firmware_major, numbering, the MCU's and the model's lines, the
 * Overall Result's verdict and failure_mask), its tests (VCORE ... BOOTLOADER) and the failed
 * tests the mask names. */
export function parseVerisenseFactoryTestReport(lib: HostCore, text: string): FactoryTestReport {
  return readFactoryTestReport(lib.core, lib.core.verisenseFactoryTestReportParse(text));
}
