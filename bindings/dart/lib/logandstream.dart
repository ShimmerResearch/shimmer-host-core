/// The Shimmer LogAndStream protocol (every LogAndStream release on a Shimmer3 or Shimmer3R), its
/// single dock, and the device model behind them: the protocol, a session over a link, a
/// configuration, an SD card's data files and sessions, and a Shimmer's BLE services and names.
/// What every family shares is in `package:shimmer_host_core/shimmer_host_core.dart`.
library;

export 'src/logandstream/ble.dart';
export 'src/logandstream/calibration_codecs.dart';
export 'src/logandstream/configuration.dart';
export 'src/logandstream/dock.dart';
export 'src/logandstream/protocol.dart' hide protocolHandle;
export 'src/logandstream/sd_data_file.dart';
export 'src/logandstream/sd_session.dart';
export 'src/logandstream/session.dart';
export 'src/logandstream/stream_resume.dart';
export 'src/logandstream/types.dart';
