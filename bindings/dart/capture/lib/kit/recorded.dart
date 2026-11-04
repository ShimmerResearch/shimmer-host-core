// The recorded sensor (bindings/CAPTURE.md): a device that answers from the conformance traces, for
// trying the app with nothing on the desk. Its traces are copies in assets/traces, which a test
// keeps equal to conformance/traces.

import 'package:shimmer_logandstream/shimmer_logandstream.dart';

/// The traces it answers from, in the spec's order: the first that recorded a write answers it.
const recordedTraces = [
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
  'names_view',
];

/// A recorded sensor, its traces read by [load] (each by its name, without `.trace`).
Future<TraceSensor> recordedSensor(Future<String> Function(String name) load) async =>
    TraceSensor([for (final name in recordedTraces) await load(name)], name: 'Shimmer3R (recorded)');
