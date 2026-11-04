/**
 * The native module's codegen spec. React Native's codegen cannot type a Uint8Array, so the module
 * has one method: `createCore()` makes the `Core` (bindings/typescript/src/core.ts) as a plain object
 * of JSI functions, one per function of the C ABI, which convert their arguments themselves.
 */

import { TurboModuleRegistry, type TurboModule } from 'react-native';

export interface Spec extends TurboModule {
  createCore(): Object;
}

export default TurboModuleRegistry.getEnforcing<Spec>('ShimmerLogAndStream');
