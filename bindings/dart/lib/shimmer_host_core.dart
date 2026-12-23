/// The shimmer-host-core library for Dart and Flutter: the same implementation as every other
/// language, through its C ABI (include/shimmer_host_core.h). This library is what every product
/// family shares: the library's version, errors, events and states, the link, the reconnector, the
/// clock drift, the recorded sensor, the factory test report and file records. Each family has its
/// own library beside it:
///
/// | Product | Library |
/// |---|---|
/// | Shimmer3, Shimmer3R and their single docks | `package:shimmer_host_core/logandstream.dart` |
/// | Consensys Base6 and Base15 docks | `package:shimmer_host_core/smartdock.dart` |
/// | Verisense | `package:shimmer_host_core/verisense.dart` |
/// | NeuroLynQ Span | `package:shimmer_host_core/neurolynq.dart` |
/// | A Shimmer3R's Bluetooth module (IF820) update | `package:shimmer_host_core/if820.dart` |
library;

export 'src/clock_drift.dart';
export 'src/core.dart' show bindingAbiVersion, libraryAbiVersion, libraryVersion, monotonicMs, wallMs;
export 'src/errors.dart';
export 'src/factory_test_report.dart';
export 'src/fields.dart';
export 'src/file_records.dart';
export 'src/link.dart';
export 'src/reconnector.dart';
export 'src/setting.dart';
export 'src/trace_sensor.dart';
export 'src/types.dart';
