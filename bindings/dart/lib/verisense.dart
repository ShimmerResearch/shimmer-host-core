/// Verisense: its messages, payloads, operational configuration, data blocks and files, calibration,
/// a session with one, its firmware update (DFU) and its advertised names. What every family shares
/// is in `package:shimmer_host_core/shimmer_host_core.dart`.
library;

export 'src/verisense/verisense.dart' hide verisenseRecordOf;
export 'src/verisense/verisense_session.dart';
export 'src/verisense/verisense_utilities.dart';
