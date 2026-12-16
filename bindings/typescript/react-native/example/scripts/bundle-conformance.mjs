// Writes src/conformance.generated.json: every conformance trace and Verisense vector file
// (conformance/), by name, for the app's replay to bundle. Not committed; the replay scripts run it.

import { readFileSync, readdirSync, writeFileSync } from "node:fs";

const conformance = new URL("../../../../../conformance/", import.meta.url);
const read = (folder, extension) =>
  Object.fromEntries(
    readdirSync(new URL(folder, conformance))
      .filter((n) => n.endsWith(extension))
      .sort()
      .map((n) => [n, readFileSync(new URL(`${folder}${n}`, conformance), "utf8")]),
  );

// conformance/traces has a folder for each product family; the bundle keys a trace by its file name.
const families = readdirSync(new URL("traces/", conformance), { withFileTypes: true }).filter((d) => d.isDirectory());
const traces = Object.fromEntries(
  families.flatMap((d) => Object.entries(read(`traces/${d.name}/`, ".trace"))).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)),
);
const out = { traces, verisense: read("verisense/", ".vectors") };
writeFileSync(new URL("../src/conformance.generated.json", import.meta.url), JSON.stringify(out));
console.log(`bundled ${Object.keys(out.traces).length} traces and ${Object.keys(out.verisense).length} Verisense vector files`);
