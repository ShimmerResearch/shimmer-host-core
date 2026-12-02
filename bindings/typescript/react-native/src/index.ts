/**
 * The Shimmer LogAndStream library on React Native: the core as a native module (a C++ Turbo Module
 * over the C ABI), under the TypeScript binding's classes. React Native's engine, Hermes, runs no
 * WebAssembly, so this is the `Core` an app there gives `LogAndStream`. And its BLE link, over
 * react-native-ble-plx (`BlePlxLink`), with the Bluetooth module's update channel.
 *
 *     import { ShimmerSession } from '@shimmerresearch/host-core';
 *     import { BlePlxLink, loadNative, scanForShimmers } from '@shimmerresearch/host-core-react-native';
 *     const stop = scanForShimmers(new BleManager(), (device) => found.push(device));
 *     const session = new ShimmerSession(loadNative(), new BlePlxLink(device));
 */

import { LogAndStream, type Core } from '@shimmerresearch/host-core';

import NativeShimmerHostCore from './NativeShimmerHostCore';

/** A new `Core` over the native module: every handle it makes is its own. */
export function nativeCore(): Core {
  return NativeShimmerHostCore.createCore() as Core;
}

/** The library on the native core: `new LogAndStream(nativeCore())`. Throws if the core linked in has
 * another ABI version than the binding is written for. */
export function loadNative(): LogAndStream {
  return new LogAndStream(nativeCore());
}

export {
  BlePlxLink,
  blePlxGatt,
  scanForShimmers,
  whenModuleUpdateIdle,
  type BlePlxDevice,
  type BlePlxLinkOptions,
  type BlePlxManager,
} from './blePlx.ts';
export { fromBase64, toBase64 } from './base64.ts';
