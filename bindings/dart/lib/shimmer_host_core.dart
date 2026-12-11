/// The Shimmer LogAndStream protocol (every LogAndStream release on a Shimmer3 or Shimmer3R) and the
/// device model behind it, from the shimmer-host-core library: the same implementation as every
/// other language, through its C ABI (include/shimmer_host_core.h). For Dart and Flutter.
library;

export 'src/configuration.dart';
export 'src/dock.dart';
export 'src/factory_test_report.dart';
export 'src/file_records.dart';
export 'src/core.dart' show bindingAbiVersion, libraryAbiVersion, libraryVersion, monotonicMs, wallMs;
export 'src/errors.dart';
export 'src/if820_update.dart';
export 'src/protocol.dart' hide protocolHandle;
export 'src/reconnector.dart';
export 'src/sd_data_file.dart';
export 'src/sd_session.dart';
export 'src/session.dart';
export 'src/smart_dock.dart';
export 'src/span.dart';
export 'src/link.dart';
export 'src/trace_sensor.dart';
export 'src/types.dart';
export 'src/verisense.dart' hide verisenseRecordOf;
export 'src/verisense_session.dart';
export 'src/verisense_utilities.dart';
