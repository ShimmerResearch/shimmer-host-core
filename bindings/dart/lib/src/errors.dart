/// Why a call into the library failed.
///
/// A protocol failure (a timeout, an unsupported device) is not thrown: it is an ERROR event and
/// the FAILED state, as in every binding.
sealed class ShimmerLibraryException implements Exception {
  const ShimmerLibraryException();

  /// The core failed internally (SHIMMER_ERROR_INTERNAL): a bug in it. The object that threw can
  /// no longer be used.
  const factory ShimmerLibraryException.internalFailure() = InternalFailure;

  /// The core refused the call with this code.
  const factory ShimmerLibraryException.refusedCall(int code) = RefusedCall;
}

final class InternalFailure extends ShimmerLibraryException {
  const InternalFailure();

  @override
  String toString() => 'the shimmer-host-core library failed internally; this object can no longer be used';
}

final class RefusedCall extends ShimmerLibraryException {
  const RefusedCall(this.code);
  final int code;

  @override
  String toString() => 'the shimmer-host-core library refused the call ($code)';
}

/// A change refused, with the core's reason: no such setting or sensor, a read-only setting, a
/// value it does not take; or a Verisense request or payload it would not build or read; or a file
/// written beside a data file that it does not read.
final class Refused extends ShimmerLibraryException {
  const Refused(this.reason);
  final String reason;

  @override
  String toString() => reason;
}

/// An argument this binding cannot pass on, such as a calibration that is not 3, 3 and 9 values.
final class InvalidArgument extends ShimmerLibraryException {
  const InvalidArgument(this.what);
  final String what;

  @override
  String toString() => what;
}

/// An event kind, or a state, this binding does not know: the library is newer than it.
final class UnknownEvent extends ShimmerLibraryException {
  const UnknownEvent(this.kind);
  final int kind;

  @override
  String toString() => 'unknown event kind $kind from the shimmer-host-core library';
}

final class UnknownState extends ShimmerLibraryException {
  const UnknownState(this.state);
  final int state;

  @override
  String toString() => 'unknown state $state from the shimmer-host-core library';
}
