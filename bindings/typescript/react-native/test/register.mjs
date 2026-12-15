// Resolves the shared package to the TypeScript binding's source (../../src), for the Node tests:
// node --import ./test/register.mjs --test test/*.test.ts. The app resolves it the same way, through
// its Metro config.
import { registerHooks } from "node:module";

const shared = new URL("../../src/", import.meta.url);
const entries = {
  "@shimmerresearch/host-core": "index.ts",
  "@shimmerresearch/host-core/logandstream": "logandstream.ts",
  "@shimmerresearch/host-core/smartdock": "smartdock.ts",
  "@shimmerresearch/host-core/neurolynq": "neurolynq.ts",
  "@shimmerresearch/host-core/verisense": "verisense.ts",
  "@shimmerresearch/host-core/if820": "if820.ts",
  "@shimmerresearch/host-core/gatt": "gatt.ts",
  "@shimmerresearch/host-core/wasm": "wasm.ts",
  "@shimmerresearch/host-core/web": "web.ts",
  "@shimmerresearch/host-core/capture": "capture.ts",
};

registerHooks({
  resolve(specifier, context, next) {
    const file = entries[specifier];
    return next(file ? new URL(file, shared).href : specifier, context);
  },
});
