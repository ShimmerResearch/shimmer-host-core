/**
 * The Shimmer LogAndStream library on React Native: the core as a native module (a C++ Turbo Module
 * over the C ABI), under the TypeScript binding's classes. React Native's engine, Hermes, runs no
 * WebAssembly, so this is the `Core` an app there gives `LogAndStream`.
 *
 *     import { ShimmerSession } from '@shimmerresearch/logandstream';
 *     import { loadNative } from '@shimmerresearch/logandstream-react-native';
 *     const lib = loadNative();
 *     const p = lib.protocol();
 */

import { LogAndStream, type Core } from '@shimmerresearch/logandstream';

import NativeShimmerLogAndStream from './NativeShimmerLogAndStream';

/** A new `Core` over the native module: every handle it makes is its own. */
export function nativeCore(): Core {
  return NativeShimmerLogAndStream.createCore() as Core;
}

/** The library on the native core: `new LogAndStream(nativeCore())`. Throws if the core linked in has
 * another ABI version than the binding is written for. */
export function loadNative(): LogAndStream {
  return new LogAndStream(nativeCore());
}
