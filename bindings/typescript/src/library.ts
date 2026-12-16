/** The library, loaded: its engine, checked for the ABI version this binding is written for. */

import { ABI_VERSION, type Core } from "./core.ts";

/**
 * The shimmer-host-core library, loaded: the one implementation of every product family's protocol
 * and device model that every platform uses. Its engine is a `Core`: in a browser, a worker or
 * Node, the core built as WebAssembly, which needs no imports (`loadWasm`, from the package's
 * `/wasm`); on React Native, which has no WebAssembly, a native module.
 *
 *     const lib = await loadWasm(fetch("shimmer_host_core.wasm"));   // a browser
 *     const lib = await loadWasm(await readFile(path));                 // Node
 *     const lib = new HostCore(core);                                   // any engine
 *     const p = new LogAndStreamProtocol(lib);   // from "@shimmerresearch/host-core/logandstream"
 *
 * Each product family's objects are made from it, by their constructors and functions in the
 * family's own module: `/logandstream` (a Shimmer3 or Shimmer3R, and its dock), `/smartdock` (a
 * Consensys Base6 or Base15), `/verisense`, `/neurolynq` (the Span and its nodes) and `/if820` (a
 * Shimmer3R's Bluetooth module update). What more than one family uses, the reconnector among it,
 * is the package's own. Every object made from one HostCore shares its engine; each is independent
 * of the others.
 */
export class HostCore {
  /** The engine, for the classes in this package. */
  readonly core: Core;

  /** The library over `core`; throws unless it has the ABI version this binding is written for. */
  constructor(core: Core) {
    const abi = core.abiVersion();
    if (abi !== ABI_VERSION) throw new Error(`the core has ABI version ${abi}; this binding needs ${ABI_VERSION}`);
    this.core = core;
  }

  /** The ABI version of the core loaded. */
  get abiVersion(): number {
    return this.core.abiVersion();
  }

  /** The core library's version, e.g. "0.1.0". */
  get version(): string {
    return this.core.version();
  }
}
