/**
 * The configuration editor, on the configuration the config_bytes_unchanged trace's handshake leaves
 * (a Shimmer3R GSR+, LogAndStream v1.01.016, at 51.2 Hz with GSR off): each edit as the core makes
 * it. Shared: test/configuration.test.ts runs these on the WebAssembly core, and the React Native
 * example app on the native one.
 */

import type { HostCore, Setting } from "../../src/index.ts";
import { Configuration, LogAndStreamProtocol } from "../../src/logandstream.ts";
import { handshakeUntilWrite, type Assert, type SharedTest, type Traces } from "./common.ts";

export function configurationTests(lib: HostCore, traces: Traces, assert: Assert): SharedTest[] {
  const trace = traces["config_bytes_unchanged.trace"]!;
  const handshake = (p: LogAndStreamProtocol): Uint8Array => handshakeUntilWrite(p, trace);

  /** A configuration of the device after the handshake, for `f`; everything closed after. */
  function edited(f: (c: Configuration) => void): void {
    const p = new LogAndStreamProtocol(lib);
    try {
      handshake(p);
      const c = p.editConfiguration()!;
      try {
        f(c);
      } finally {
        c.close();
      }
    } finally {
      p.close();
    }
  }

  const setting = (c: Configuration, key: string): Setting => c.settings.find((s) => s.key === key)!;

  return [
    [
      "a connected device's configuration is the bytes it holds",
      () => {
        const p = new LogAndStreamProtocol(lib);
        assert.equal(p.editConfiguration(), null, "nothing before the handshake");
        const held = handshake(p);
        const c = p.editConfiguration()!;
        assert.equal(c.bytes.length, 384);
        assert.deepEqual(c.bytes, Uint8Array.from(held));
        assert.equal(c.samplingRate, 51.2);
        assert.deepEqual(c.problems, []);
        c.close();
        p.close();
      },
    ],
    [
      "a range set reads back",
      () =>
        edited((c) => {
          const gsrRange = setting(c, "gsr_range");
          assert.deepEqual([gsrRange.label, gsrRange.isText, gsrRange.readOnly], ["GSR Range", false, null]);
          // The Java driver's labels, with the ohm sign (U+2126).
          assert.deepEqual(gsrRange.options, [
            { value: 0, label: "8kΩ to 63kΩ" },
            { value: 1, label: "63kΩ to 220kΩ" },
            { value: 2, label: "220kΩ to 680kΩ" },
            { value: 3, label: "680kΩ to 4.7MΩ" },
            { value: 4, label: "Auto Range" },
          ]);
          assert.equal(c.get("gsr_range"), 4);
          const before = c.bytes;
          c.set("gsr_range", 1);
          assert.equal(c.get("gsr_range"), 1);
          assert.notDeepEqual(c.bytes, before);
          assert.equal(c.bytes.length, 384);
        }),
    ],
    [
      "a sensor turned on says what else it changed",
      () =>
        edited((c) => {
          assert.ok(c.sensors.includes("gsr"));
          assert.equal(c.sensorEnabled("gsr"), false);
          assert.equal(c.get("internal_exp_power"), 0);
          assert.deepEqual(c.setSensorEnabled("gsr", true), ["internal_exp_power turned on: gsr needs it"]);
          assert.equal(c.sensorEnabled("gsr"), true);
          assert.equal(c.get("internal_exp_power"), 1);
          assert.deepEqual(c.setSensorEnabled("gsr", true), [], "nothing else to change");
        }),
    ],
    [
      "a refused change throws why and changes nothing",
      () =>
        edited((c) => {
          const before = c.bytes;
          const refused = (why: string, change: () => unknown) =>
            assert.throws(change, (e: unknown) => e instanceof RangeError && e.message === why);
          refused("gyro_range does not take 9", () => c.set("gyro_range", 9));
          assert.equal(setting(c, "mag_range").readOnly, "the part has one range");
          refused("mag_range cannot be set: the part has one range", () => c.set("mag_range", 0));
          refused("device_name is text; set it with set_text", () => c.set("device_name", 1));
          refused("no number setting no_such_setting", () => c.get("no_such_setting"));
          refused("this device has no sensor ecg", () => c.setSensorEnabled("ecg", true));
          refused("this device has no sensor ecg", () => c.sensorEnabled("ecg"));
          assert.deepEqual(c.bytes, before);
        }),
    ],
    [
      "bytes read some other way are edited the same",
      () => {
        const p = new LogAndStreamProtocol(lib);
        const held = handshake(p);
        const device = p.deviceIdentity!;
        p.close();
        const c = Configuration.fromBytes(lib, held, device);
        assert.equal(setting(c, "device_name").isText, true);
        assert.equal(c.getText("device_name"), "Shimmer_2F31");
        c.setText("device_name", "Bench_2F31");
        assert.equal(c.getText("device_name"), "Bench_2F31");
        assert.throws(() => c.getText("gyro_range"), /^RangeError: no text setting gyro_range$/);
        c.setSamplingRate(102.4);
        assert.equal(c.samplingRate, 102.4);
        assert.equal(c.bytes.length, 384);
        c.close();
        c.close(); // a second close does nothing
        assert.throws(() => c.bytes, /closed/);
        assert.throws(() => Configuration.fromBytes(lib, held, { ...device, hardwareVersion: 2 }), /does not support/);
      },
    ],
    [
      "what a configuration breaks as it stands is each named",
      () => {
        // As tests/logandstream/config_settings_cases.rs breaks the same device's: GSR on with the internal ADC it
        // reads, on a board that uses that ADC, and the expansion power off.
        const p = new LogAndStreamProtocol(lib);
        const held = handshake(p);
        const device = p.deviceIdentity!;
        p.close();
        const broken = Uint8Array.from(held);
        broken[3] = 0xe4;
        broken[4] = 0x24;
        broken[9] = 0x08;
        const c = Configuration.fromBytes(lib, broken, device);
        assert.deepEqual([...c.problems].sort(), [
          "gsr and int_exp_adc_a1 are both on, and conflict",
          "int_exp_adc_a1 is on, but this board does not have it",
          "the internal expansion power is off, but gsr needs it",
        ]);
        c.close();
      },
    ],
    [
      "what a host shows beside the configuration: why a sensor is held, the ExG modes, the rate rows, a setting's gate (ABI 34)",
      () =>
        edited((c) => {
          // A GSR+ board has no ExG: ecg is held, naming both boards; gsr is free.
          const why = c.sensorUnavailable("ecg")!;
          assert.ok(why.includes("GSR+ (SR48)") && why.includes("ECG/EMG/Resp (SR47)"), why);
          assert.equal(c.sensorUnavailable("gsr"), null);
          assert.equal(c.sensorUnavailable("nonesuch"), "this library has no sensor nonesuch");
          assert.deepEqual(c.exgModes, []);
          assert.equal(c.exgMode, -1);
          assert.throws(() => c.setExgMode(0), (e: unknown) => e instanceof RangeError);
          assert.throws(() => c.setExgMode(-2), (e: unknown) => e instanceof RangeError);
          assert.throws(() => c.setExgMode(Number.NaN), (e: unknown) => e instanceof RangeError);
          assert.throws(() => c.setExgMode(0xffffffff), (e: unknown) => e instanceof RangeError);
          assert.deepEqual(c.setExgMode(-1), [], "off is always allowed");
          // The gyroscope at 60 Hz keeps up with 51.2 Hz and not with 102.4 Hz.
          const gyro = c.rateRows.find((r) => r.sensor === "gyro")!;
          assert.deepEqual([gyro.hz, gyro.covers], [60, true]);
          c.setSamplingRate(102.4);
          c.set("imu_rate", 5);
          assert.equal(c.rateRows.find((r) => r.sensor === "gyro")!.covers, false);
          assert.ok(c.problems.some((p) => p.includes("gyro")), c.problems.join("; "));
          // Settings held until the device says so.
          assert.match(c.settingGate("button_mode")!, /no event channel/);
          assert.match(c.settingGate("audio_mode")!, /does not record audio/);
          assert.match(c.settingGate("tcxo")!, /firmware clears/);
          assert.equal(c.settingGate("gyro_range"), null);
          c.setEventChannel(true);
          assert.equal(c.settingGate("button_mode"), null);
        }),
    ],
    [
      "an ExG register bank is replaced in the configuration under edit",
      () =>
        edited((c) => {
          // C ABI 47.
          const bank = Uint8Array.of(0x02, 0xa0, 0x10, 0x40, 0x40, 0x2d, 0x00, 0x00, 0x02, 0x03);
          const before = c.bytes;
          assert.throws(() => c.setExgRegisters(2, bank), /no ExG chip 2/);
          assert.throws(() => c.setExgRegisters(-1, bank), (e: unknown) => e instanceof RangeError);
          assert.throws(() => c.setExgRegisters(0.5, bank), (e: unknown) => e instanceof RangeError);
          assert.throws(() => c.setExgRegisters(0, bank.slice(0, 9)), /10 bytes, not 9/);
          assert.throws(() => c.setExgRegisters(0, [...bank, ...bank]), /10 bytes, not 20/);
          assert.deepEqual(c.bytes, before, "a refusal changes nothing");
          c.setExgRegisters(1, bank);
          const after = c.bytes;
          assert.deepEqual(after.slice(20, 30), bank);
          assert.deepEqual(after.slice(0, 20), before.slice(0, 20));
          assert.deepEqual(after.slice(30), before.slice(30));
          c.setExgRegisters(0, Array.from(bank));
          assert.deepEqual(c.bytes.slice(10, 20), bank);
        }),
    ],
  ];
}
