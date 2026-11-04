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

const out = { traces: read("traces/", ".trace"), verisense: read("verisense/", ".vectors") };
writeFileSync(new URL("../src/conformance.generated.json", import.meta.url), JSON.stringify(out));
console.log(`bundled ${Object.keys(out.traces).length} traces and ${Object.keys(out.verisense).length} Verisense vector files`);
