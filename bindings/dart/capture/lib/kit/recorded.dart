// The recorded sensor (bindings/CAPTURE.md): a device that answers from the conformance traces, for
// trying the app with nothing on the desk. It is the core's (C ABI 25, the binding's TraceSensor):
// a new one at each connection, which keeps what the app writes to it for that connection, as a
// device does. Its traces are copies in assets/traces, which a test keeps equal to
// conformance/traces.

import 'package:shimmer_logandstream/shimmer_logandstream.dart';

/// The traces it answers from, in order: the first that recorded a write answers it. The event
/// markers and audio view's is first: its handshake makes the recorded sensor a Shimmer3R on
/// LogAndStream v1.01.026, and after its configuration write every configuration read-back has
/// that view's settings in. After the SD card's, the same card with the files the firmware writes
/// beside a data file: the companion folders of its session listed, and a second session downloaded
/// with its event files, WAVs and fingerprint files, then deleted.
const recordedTraces = [
  'events_and_audio_view',
  'if820_shimmer3r_v1_01_022',
  'shimmer3r_session',
  'status_read_on_demand_while_ready',
  'config_sampling_rate_written',
  'data_rate_test',
  'factory_test_leds',
  'factory_test_chips_pass',
  'factory_test_everything_fail',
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
];

/// A recorded sensor, its traces read by [load] (each by its name, without `.trace`).
Future<TraceSensor> recordedSensor(Future<String> Function(String name) load) async =>
    TraceSensor([for (final name in recordedTraces) await load(name)], name: 'Shimmer3R (recorded)');
