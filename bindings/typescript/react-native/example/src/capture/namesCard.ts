/**
 * The device's names (bindings/CAPTURE.md): the name record read, the four names edited (each
 * previewed as the device will show it, and checked as it would take it), written and read back,
 * the stock names restored, and the reboot on disconnect armed. Over Bluetooth through the names
 * calls, over USB through the dock's memory calls; the library does the record either way.
 */

import { NOT_OVER_USB, type Device, type Session } from './device';

import { namePlatformName } from '@shimmerresearch/host-core/capture';
import {
  NameField,
  ShimmerSession,
  type NameRecord,
  type Names,
} from '@shimmerresearch/host-core/logandstream';

export const NAME_FIELDS = [
  { field: NameField.BT_CLASSIC, key: 'btClassic', label: 'Bluetooth Classic' },
  { field: NameField.BLE, key: 'ble', label: 'BLE' },
  { field: NameField.USB_PRODUCT, key: 'usbProduct', label: 'USB product' },
  { field: NameField.USB_MANUFACTURER, key: 'usbManufacturer', label: 'USB manufacturer' },
] as const;
export type NameKey = (typeof NAME_FIELDS)[number]['key'];

export interface NameCheck {
  readonly limit: number;
  readonly problem: string | null;
  readonly preview: string;
}

export class NamesCard {
  device: Device;
  /** The names as typed. */
  typed: Record<NameKey, string> = { btClassic: '', ble: '', usbProduct: '', usbManufacturer: '' };
  /** The record last read, or read back; null before. */
  record: NameRecord | null = null;
  /** The last result's message, whether it was done, and what it was. */
  result: { message: string; complete: boolean; what: string } | null = null;
  private readonly onChange: () => void;

  constructor(device: Device, onChange: () => void) {
    this.device = device;
    this.onChange = onChange;
  }

  private get protocol(): Session['protocol'] | null {
    return this.device.f.ended ? null : (this.device.session?.protocol ?? null);
  }

  /** What the library says of a name as typed: its limit, why not, the name it makes. */
  check(key: NameKey): NameCheck {
    const p = this.protocol;
    const field = NAME_FIELDS.find((f) => f.key === key)!.field;
    if (!p) return { limit: 0, problem: 'not connected', preview: '' };
    const text = this.typed[key];
    const problem = p.nameProblem(field, text);
    return { limit: p.nameLimit(field), problem, preview: problem === null ? p.namePreview(field, text) : '' };
  }

  type(key: NameKey, text: string): void {
    this.typed = { ...this.typed, [key]: text };
    this.onChange();
  }

  /** Every name as typed is one the device takes, and the record has been read. */
  get writable(): boolean {
    return this.record !== null && NAME_FIELDS.every((f) => this.check(f.key).problem === null);
  }

  /** Whether the record holds this hardware's stock names. */
  get stock(): boolean {
    const r = this.record;
    const p = this.protocol;
    return r !== null && p !== null && NAME_FIELDS.every((f) => r[f.key] === p.stockName(f.field));
  }

  /** The record in words, as the view says it. */
  get state(): string {
    const r = this.record;
    if (!r) return 'not read';
    if (!r.valid) return 'not valid: the sensor uses its stock names';
    return this.stock ? 'the stock names' : "the sensor's own names";
  }

  /** The platform that wrote the record read, as the view says it ("Shimmer3R"); null before a
   * record is read. */
  get writtenBy(): string | null {
    const p = this.protocol;
    return this.record !== null && p !== null ? namePlatformName(p.namesPlatform) : null;
  }

  /** Reads the record into the fields. What failed, or null. */
  read(): Promise<string | null> {
    return this.names('read', (s) => s.readNames());
  }

  /** Writes the names as typed and reads them back. */
  write(): Promise<string | null> {
    const names: Names = { ...this.typed };
    return this.names('written and read back', (s) => s.writeNames(names));
  }

  /** Writes the stock names and reads them back. */
  restoreStock(): Promise<string | null> {
    return this.names('the stock names restored', (s) => s.restoreStockNames());
  }

  /** Arms the reboot on disconnect: the device takes new names only at its next Bluetooth start. */
  armReboot(): Promise<string | null> {
    return this.call('arming the reboot on disconnect', async (s) => {
      if (!(s instanceof ShimmerSession)) return NOT_OVER_USB.reboot;
      const r = await s.setRebootOnDisconnect(true);
      this.result = { message: r.message, complete: r.complete, what: r.complete ? 'reboots on disconnect' : 'reboot not armed' };
      return r.complete ? null : r.message;
    });
  }

  private names(
    what: string,
    call: (s: Session) => Promise<{ readonly complete: boolean; readonly message: string }>,
  ): Promise<string | null> {
    return this.call(`the names (${what})`, async (s) => {
      const r = await call(s);
      this.result = { message: r.message, complete: r.complete, what: r.complete ? what : 'not done' };
      this.record = s.protocol.names;
      const rec = this.record;
      if (rec) this.typed = { btClassic: rec.btClassic, ble: rec.ble, usbProduct: rec.usbProduct, usbManufacturer: rec.usbManufacturer };
      return r.complete ? null : r.message;
    });
  }

  /** One of the device's commands; what failed, or null. */
  private async call(what: string, body: (s: Session) => Promise<string | null>): Promise<string | null> {
    const out = await this.device.command(what, async (s) => {
      try {
        return { problem: await body(s) };
      } catch (e) {
        const problem = e instanceof Error ? e.message : String(e);
        this.result = { message: problem, complete: false, what: 'not done' };
        return { problem };
      }
    });
    this.onChange();
    return out ? out.problem : (this.device.f.busy ?? 'not connected');
  }
}
