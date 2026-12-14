/**
 * The native module's codegen spec. React Native's codegen cannot type a Uint8Array, so the module
 * has one method: `createCore()` makes the `Core` (bindings/typescript/src/core.ts) as a plain object
 * of JSI functions, one per function of the C ABI, which convert their arguments themselves. And
 * `onMac()`, which is the host's to say and not the core's: whether the app runs on a Mac.
 */

import { TurboModuleRegistry, type TurboModule } from 'react-native';

export interface Spec extends TurboModule {
  createCore(): Object;
  onMac(): boolean;
}

export default TurboModuleRegistry.getEnforcing<Spec>('ShimmerHostCore');
