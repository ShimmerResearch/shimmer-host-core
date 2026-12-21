// Run by `npm pack` and `npm publish` (the package's "prepack" script), after `npm run build`:
// puts the core's WebAssembly module and the repository's licence into the package, beside
// dist/, so the package is whole. The module comes from the core's release build
// (cargo build --release --target wasm32-unknown-unknown, from the repository's root), or the file
// SHIMMER_HOST_CORE_WASM names. Refuses to go on without dist/ or the module, so that a package is
// never published without either.
import { copyFileSync, existsSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const root = resolve(here, "..", "..");

const fail = (message) => {
  console.error(`prepack: ${message}`);
  process.exit(1);
};

if (!existsSync(join(here, "dist", "index.js"))) fail("dist/ is not built: run `npm run build` first");

const wasm = process.env.SHIMMER_HOST_CORE_WASM
  ? resolve(process.env.SHIMMER_HOST_CORE_WASM)
  : join(root, "target", "wasm32-unknown-unknown", "release", "shimmer_host_core.wasm");
if (!existsSync(wasm)) {
  fail(`no ${wasm}: run \`cargo build --release --target wasm32-unknown-unknown\` from the repository's root`);
}
copyFileSync(wasm, join(here, "dist", "shimmer_host_core.wasm"));
copyFileSync(join(root, "LICENSE"), join(here, "LICENSE"));

// To stderr, so that `npm pack --json` stays JSON.
console.error(`prepack: dist/shimmer_host_core.wasm (${statSync(wasm).size} bytes, from ${wasm}) and LICENSE`);
