// What the shared source (bindings/typescript/src) and its replays use that React Native has at
// runtime but its type declarations leave out: React Native's performance.now(), and Hermes's
// TextEncoder.
declare const performance: { now(): number };
declare class TextEncoder {
  encode(input?: string): Uint8Array<ArrayBuffer>;
}
