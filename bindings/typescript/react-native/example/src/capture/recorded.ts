/**
 * The recorded sensor (bindings/CAPTURE.md): a device that answers from the conformance traces, for
 * trying the app with nothing on the desk. The traces the web's Capture page answers from, in its
 * order: the first that recorded a write answers it. The first is the event markers and audio
 * view's, whose handshake makes the sensor a Shimmer3R on LogAndStream v1.01.026; the SD card view's
 * are sd_card_browsed, then sd_card_companions, its card with the event files, WAVs and fingerprint
 * files the firmware writes beside the data. And the same sensor on USB, answering the dock protocol
 * from what each app does over USB.
 */

import { RecordedSensor, TraceSensor, type LogAndStream } from '@shimmerresearch/host-core';

export const RECORDED_TRACES = [
  'events_and_audio_view',
  'if820_shimmer3r_v1_01_022',
  'shimmer3r_session',
  'status_read_on_demand_while_ready',
  'config_sampling_rate_written',
  'data_rate_test',
  'clock_read_and_set',
  'bt_version_read',
  'red_led_toggled',
  'logging_started',
  'logging_stopped',
  'sd_log_config_updated',
  'calibration_written',
  'sd_card_browsed',
  'sd_card_companions',
  'names_view',
  'factory_test_leds',
  'factory_test_chips_pass',
  'factory_test_everything_fail',
];

export const RECORDED_USB_TRACES = ['dock_capture_view'];

function traced(traces: Readonly<Record<string, string>>, names: readonly string[]): string[] {
  return names.map((name) => {
    const text = traces[`${name}.trace`];
    if (text === undefined) throw new Error(`the trace ${name} is not bundled`);
    return text;
  });
}

/** A new recorded sensor, from the traces bundled by name. */
export function recordedSensor(lib: LogAndStream, traces: Readonly<Record<string, string>>): TraceSensor {
  return new TraceSensor(lib, traced(traces, RECORDED_TRACES), { name: 'Shimmer3R (recorded)' });
}

/** The recorded sensor as a device, which an app keeps across its connections (bindings/CAPTURE.md,
 * the recorded sensor): `link()` is a new link to it, answered afresh, with what was written to it
 * kept; `drop()` ends the open link as a device going out of range would. */
export function recordedDevice(lib: LogAndStream, traces: Readonly<Record<string, string>>): RecordedSensor {
  return new RecordedSensor(lib, traced(traces, RECORDED_TRACES), { name: 'Shimmer3R (recorded)' });
}

/** The recorded sensor on USB: the dock protocol, answered from `dock_capture_view`. */
export function recordedUsbSensor(lib: LogAndStream, traces: Readonly<Record<string, string>>): TraceSensor {
  return new TraceSensor(lib, traced(traces, RECORDED_USB_TRACES), { name: 'Shimmer3R (recorded, USB)' });
}
