/**
 * A Shimmer3 or Shimmer3R over react-native-ble-plx: its serial service as a `Link`, and its
 * Bluetooth module's update channel, as bindings/HOST.md defines them. The rules are the TypeScript
 * binding's shared link (src/gatt.ts), which the web's BleLink runs too; this is ble-plx's
 * `GattDevice` under it.
 *
 *     const manager = new BleManager();
 *     const stop = scanForShimmers(manager, (device) => found.push(device));
 *     const session = new ShimmerSession(loadNative(), new BlePlxLink(device));
 *
 * As REACT_NATIVE.md has it: MTU 517 asked for when it connects (Android; iOS settles the MTU
 * itself), writes without response cut to the MTU's payload, notifications on the data
 * characteristic, and the IF820's RX flow subscribed to as well, best effort. ble-plx gives each
 * notification as base64, decoded once here.
 */

import {
  GattLink,
  whenGattIdle,
  type GattCharacteristic,
  type GattDevice,
  type GattService,
  type OpenOptions,
} from '@shimmerresearch/host-core/gatt';
import { isShimmer, matchesShimmerName } from '@shimmerresearch/host-core/logandstream';

import { fromBase64, toBase64 } from './base64.ts';

/* The part of react-native-ble-plx used here, as structural types: its Device and BleManager fit
   them, and so does a test double. The package then does not import ble-plx itself. */
interface PlxSubscription {
  remove(): void;
}
/** A device, as ble-plx's scan or BleManager gives it. */
export interface BlePlxDevice {
  readonly id: string;
  readonly name: string | null;
  /** The local name in its advertisement; `name` is the device name the platform reports. */
  readonly localName?: string | null;
  /** The services it advertises, in a scan's result. */
  readonly serviceUUIDs?: readonly string[] | null;
  /** On the device a connect resolves with. */
  readonly mtu: number;
  connect(options?: { requestMTU?: number; timeout?: number }): Promise<BlePlxDevice>;
  isConnected(): Promise<boolean>;
  cancelConnection(): Promise<unknown>;
  /** Resolves with the device as it now is, its MTU among it. */
  discoverAllServicesAndCharacteristics(): Promise<BlePlxDevice>;
  services(): Promise<readonly { readonly uuid: string }[]>;
  characteristicsForService(serviceUUID: string): Promise<readonly { readonly uuid: string }[]>;
  onDisconnected(listener: (error: unknown, device: unknown) => void): PlxSubscription;
  monitorCharacteristicForService(
    serviceUUID: string,
    characteristicUUID: string,
    listener: (error: unknown, characteristic: { readonly value: string | null } | null) => void,
  ): PlxSubscription;
  writeCharacteristicWithResponseForService(serviceUUID: string, characteristicUUID: string, valueBase64: string): Promise<unknown>;
  writeCharacteristicWithoutResponseForService(serviceUUID: string, characteristicUUID: string, valueBase64: string): Promise<unknown>;
}
/** ble-plx's BleManager, for a scan. */
export interface BlePlxManager {
  startDeviceScan(
    uuids: string[] | null,
    options: object | null,
    listener: (error: { readonly message: string } | null, device: BlePlxDevice | null) => void,
  ): unknown;
  stopDeviceScan(): unknown;
  /** The adapter's state as it changes, the current one first. A stand-in may leave it out. */
  onStateChange?(listener: (state: string) => void, emitCurrentState: boolean): PlxSubscription;
}

export interface BlePlxLinkOptions extends OpenOptions {
  /** The MTU asked for on connecting (Android only: iOS settles it). 517 if not given. */
  requestMtu?: number;
  /** How long a connect may take, in ms. 15 s if not given. */
  connectTimeoutMs?: number;
  /** True where the app runs on a Mac (an iOS app as "Designed for iPad", or Mac Catalyst): a
   * Shimmer3R's first command then waits for the link's quiet spell (`Link.firstStreamQuiet`),
   * since macOS reads the device's name by itself and a Shimmer3R that is busy often
   * never answers it. The package's own `BlePlxLink` fills it from the native module (`onMac()`),
   * which knows a "Designed for iPad" app on a Mac from one on an iPad; given here, this is used.
   * To `blePlxGatt` alone, absent is false. iOS and Android have not been seen to need it. */
  onMac?: boolean;
}

/** One lease object per device: one update at a time per device, however many links wrap it. */
const leaseObjects = new Map<string, object>();
function leaseFor(id: string): object {
  let lease = leaseObjects.get(id);
  if (!lease) leaseObjects.set(id, (lease = { id }));
  return lease;
}

const same = (a: string, b: string): boolean => a.toLowerCase() === b.toLowerCase();

function characteristic(device: BlePlxDevice, serviceUuid: string, uuid: string): GattCharacteristic {
  const listeners = new Set<(bytes: Uint8Array) => void>();
  let monitor: PlxSubscription | null = null;
  return {
    // ble-plx turns notifications on as it starts monitoring, and says when that fails only to the
    // monitor's listener: a failure here shows as values that never come.
    async startNotifications() {
      if (monitor) return;
      monitor = device.monitorCharacteristicForService(serviceUuid, uuid, (error, c) => {
        // An error ends the monitor (a disconnect, a cancel): the disconnect is reported apart.
        if (error || !c?.value) return;
        const bytes = fromBase64(c.value);
        for (const l of [...listeners]) l(listeners.size === 1 ? bytes : bytes.slice());
      });
    },
    async stopNotifications() {
      monitor?.remove();
      monitor = null;
    },
    onValue(listener) {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    async writeWithoutResponse(bytes) {
      await device.writeCharacteristicWithoutResponseForService(serviceUuid, uuid, toBase64(bytes));
    },
    async writeWithResponse(bytes) {
      await device.writeCharacteristicWithResponseForService(serviceUuid, uuid, toBase64(bytes));
    },
  };
}

function service(device: BlePlxDevice, serviceUuid: string): GattService {
  // One object per characteristic, so that the Shimmer3R's, which carries both directions, is one.
  const made = new Map<string, GattCharacteristic>();
  return {
    async characteristic(uuid) {
      const key = uuid.toLowerCase();
      const known = made.get(key);
      if (known) return known;
      const offered = await device.characteristicsForService(serviceUuid);
      if (!offered.some((c) => same(c.uuid, uuid))) throw new Error(`the service ${serviceUuid} has no characteristic ${uuid}`);
      const c = characteristic(device, serviceUuid, uuid);
      made.set(key, c);
      return c;
    },
  };
}

/** `device` as the shared link reaches it. */
export function blePlxGatt(device: BlePlxDevice, options: BlePlxLinkOptions = {}): GattDevice {
  const name = device.name || device.localName || device.id;
  let connected = false;
  let mtu: number | null = null;
  const listeners = new Set<() => void>();
  let watching: PlxSubscription | null = null;
  // One ble-plx subscription to the device's disconnects, which ble-plx also gives for one asked for.
  const watch = (): void => {
    watching ??= device.onDisconnected(() => {
      connected = false;
      mtu = null;
      for (const l of [...listeners]) l();
    });
  };
  return {
    name,
    unavailable: null,
    lease: leaseFor(device.id),
    get connected() {
      return connected;
    },
    async connect() {
      watch();
      if (connected) return;
      try {
        // Already connected (another link on the device, the update channel on the serial link's
        // connection): taken as it is, as ble-plx refuses a second connect.
        if (!(await device.isConnected())) {
          await device.connect({ requestMTU: options.requestMtu ?? 517, timeout: options.connectTimeoutMs ?? 15000 });
        }
        mtu = (await device.discoverAllServicesAndCharacteristics()).mtu;
      } catch (e) {
        // Connected but not discovered: undone, so that the next attempt connects afresh.
        void device.cancelConnection().catch(() => {});
        throw e;
      }
      connected = true;
    },
    disconnect() {
      connected = false;
      void device.cancelConnection().catch(() => {});
    },
    onDisconnected(listener) {
      watch();
      listeners.add(listener);
      return () => void listeners.delete(listener);
    },
    async service(uuid) {
      const offered = await device.services();
      return offered.some((s) => same(s.uuid, uuid)) ? service(device, uuid) : null;
    },
    // The ATT payload of the MTU: what one write without response carries.
    get maxWriteWithoutResponse() {
      return mtu === null ? null : Math.max(20, mtu - 3);
    },
    get description() {
      return mtu === null ? 'BLE' : `BLE, MTU ${mtu}`;
    },
    firstStreamQuiet: options.onMac ?? false,
  };
}

/**
 * `device`'s serial service, as a `Link`, and its Bluetooth module's update channel
 * (`moduleUpdate()`): the shared link over react-native-ble-plx.
 */
export class BlePlxLink extends GattLink {
  constructor(device: BlePlxDevice, options: BlePlxLinkOptions = {}) {
    super(blePlxGatt(device, options), { rxFlow: true, ...options });
  }
}

/** Resolves once no update holds the device with this id: none is running, and none has link work
 * still settling. */
export function whenModuleUpdateIdle(device: { readonly id: string }): Promise<void> {
  return whenGattIdle(leaseFor(device.id));
}

/**
 * Scans for Shimmers, by the rule every binding applies (bindings/HOST.md, `isShimmer`): either of
 * a device's names starts with "Shimmer" or "S3BLE" (a Shimmer3 advertises its stock BLE name,
 * `S3BLE-XXXX`, while its device name is `Shimmer3-XXXX`), or it advertises the Shimmer3R's serial
 * service. With `namePrefix`, only those either of whose names starts with it. Each device once, to
 * `onFound`. Returns what stops the scan. The app must be granted Bluetooth
 * (Android's BLUETOOTH_SCAN and BLUETOOTH_CONNECT; iOS's Bluetooth usage description).
 *
 * The scan starts once the adapter is PoweredOn. A manager is Unknown when it is new, on iOS and
 * macOS until CoreBluetooth answers, and ble-plx refuses a scan then; so the scan waits through
 * Unknown and Resetting, and PoweredOff, Unauthorized or Unsupported is given to `onError` and
 * ends it.
 */
export function scanForShimmers(
  manager: BlePlxManager,
  onFound: (device: BlePlxDevice) => void,
  onError?: (error: { readonly message: string }) => void,
  namePrefix?: string,
): () => void {
  const seen = new Set<string>();
  let scanning = false;
  let stopped = false;
  const start = () => {
    scanning = true;
    void manager.startDeviceScan(null, null, (error, device) => {
      if (error) {
        onError?.(error);
        return;
      }
      if (!device || seen.has(device.id) || !isShimmer(device.localName, device.name, device.serviceUUIDs)) return;
      if (namePrefix !== undefined && !matchesShimmerName(namePrefix, device.localName, device.name)) return;
      seen.add(device.id);
      onFound(device);
    });
  };
  if (!manager.onStateChange) {
    start();
    return () => void manager.stopDeviceScan();
  }
  let subscription: PlxSubscription | null = null;
  let done = false; // settled before onStateChange returned its subscription
  const settle = () => {
    done = true;
    subscription?.remove();
  };
  subscription = manager.onStateChange((state) => {
    if (done || stopped) return;
    if (state === 'PoweredOn') {
      settle();
      start();
    } else if (state === 'PoweredOff' || state === 'Unauthorized' || state === 'Unsupported') {
      settle();
      const why = { PoweredOff: 'Bluetooth is off', Unauthorized: 'the app is not allowed Bluetooth', Unsupported: 'this device has no Bluetooth LE' }[state];
      onError?.({ message: why });
    }
  }, true);
  if (done) subscription.remove();
  return () => {
    stopped = true;
    subscription?.remove();
    if (scanning) void manager.stopDeviceScan();
  };
}
