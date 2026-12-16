// The conformance traces (conformance/traces; see conformance/README.md): a folder for each product
// family, and a trace found by its file name alone, in whichever folder holds it.

import { readdirSync } from "node:fs";

const TRACES = new URL("../../../conformance/traces/", import.meta.url);

/** Every trace's file, by its file name, in the order of their names. */
export const traceFiles: ReadonlyMap<string, URL> = new Map(
  readdirSync(TRACES, { withFileTypes: true })
    .filter((d) => d.isDirectory())
    .flatMap((d) =>
      readdirSync(new URL(`${d.name}/`, TRACES))
        .filter((n) => n.endsWith(".trace"))
        .map((n): [string, URL] => [n, new URL(`${d.name}/${n}`, TRACES)]),
    )
    .sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)),
);

/** A trace's file by its name, with or without `.trace`. */
export function traceUrl(name: string): URL {
  const url = traceFiles.get(name.endsWith(".trace") ? name : `${name}.trace`);
  if (url === undefined) throw new Error(`no trace ${name} in conformance/traces`);
  return url;
}
