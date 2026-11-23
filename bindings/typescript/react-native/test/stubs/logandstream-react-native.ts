/** This package as the example app's model imports it, with no BLE (react-native-ble-plx needs a
 * phone), for the Node tests of that model (in `test/`): the recorded sensor is all it
 * connects there. */

export class BlePlxLink {
  constructor() {
    throw new Error("no BLE in the Node tests");
  }
}

export async function scanForShimmers(): Promise<never[]> {
  return [];
}
