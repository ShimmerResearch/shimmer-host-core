// Resolves the shared package to the TypeScript binding's source (../../src), for the Node tests:
// node --import ./test/register.mjs --test test/*.test.ts. The app resolves it the same way, through
// its Metro config.
import { registerHooks } from "node:module";

const shared = new URL("../../src/", import.meta.url);
const entries = {
  "@shimmerresearch/logandstream": "index.ts",
  "@shimmerresearch/logandstream/wasm": "wasm.ts",
  "@shimmerresearch/logandstream/web": "web.ts",
};

registerHooks({
  resolve(specifier, context, next) {
    const file = entries[specifier];
    return next(file ? new URL(file, shared).href : specifier, context);
  },
});
