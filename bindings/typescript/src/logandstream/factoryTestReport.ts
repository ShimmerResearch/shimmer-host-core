/** A Shimmer3's or Shimmer3R's factory test report, read test by test. */

import { readFactoryTestReport, type FactoryTestReport } from "../factoryTestReport.ts";
import type { HostCore } from "../library.ts";

/** The report a Shimmer3 or Shimmer3R printed for its factory test (a FACTORY_TEST_RESULT's
 * `report`), read test by test. */
export function parseFactoryTestReport(lib: HostCore, text: string): FactoryTestReport {
  return readFactoryTestReport(lib.core, lib.core.logandstreamFactoryTestReportParse(text));
}
