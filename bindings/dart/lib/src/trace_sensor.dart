import 'dart:async';
import 'dart:typed_data';

import 'if820_update.dart';
import 'link.dart';

class _Reply {
  const _Reply(this.bytes, this.afterMs);
  final Uint8List bytes;

  /// After the write, on the trace's clock.
  final int afterMs;
}

class _Exchange {
  _Exchange(this.write);
  final String write;
  final List<_Reply> replies = [];
}

Uint8List _unhex(String text) =>
    Uint8List.fromList([for (var i = 0; i < text.length; i += 2) int.parse(text.substring(i, i + 2), radix: 16)]);

String _hex(List<int> bytes) => bytes.map((b) => b.toRadixString(16).padLeft(2, '0')).join();

const _startStreaming = 0x07;
const _stopStreaming = 0x20;
const _ack = 0xff;
const _dataPacket = 0x00;

/// ACK, then the low byte of its CRC-16: the Shimmer3R's reply to a STOP under a 1-byte link CRC.
const _stopReply = 'fff4';

/// Every write in a trace, with what the device sent after it until the next write.
List<_Exchange> _exchangesOf(String trace) {
  final exchanges = <_Exchange>[];
  _Exchange? current;
  var atMs = 0;
  var callMs = 0;
  for (final line in trace.split('\n')) {
    final fields = line.split('\t');
    if (fields[0] == 'call') {
      callMs = int.parse(fields[2]);
      if (fields[1] == 'receive' && current != null && fields.length > 4 && fields[4].isNotEmpty) {
        current.replies.add(_Reply(_unhex(fields[4]), callMs - atMs));
      }
    } else if (fields[0] == 'write' && fields.length > 1 && fields[1].isNotEmpty) {
      current = _Exchange(fields[1]);
      atMs = callMs;
      exchanges.add(current);
    }
  }
  return exchanges;
}

/// The length on the wire of the data packets that follow a start: the period at which they begin
/// with DATA_PACKET. The recording's chunks are the link's, and do not line up with packets.
int? _packetLength(List<_Reply> replies) {
  final lead = replies.isNotEmpty && replies.first.bytes.isNotEmpty && replies.first.bytes[0] == _ack ? 1 : 0;
  final data = [for (final r in replies.skip(lead)) ...r.bytes];
  for (var length = 4; length <= 256; length++) {
    final packets = data.length ~/ length;
    if (packets < 20) break;
    var aligned = true;
    for (var k = 0; k < (packets < 200 ? packets : 200) && aligned; k++) {
      aligned = data[k * length] == _dataPacket;
    }
    if (aligned) return length;
  }
  return null;
}

/// A stream's replies cut to a whole number of packets, so that a STOP sent once all of it has gone
/// has its ACK taken as an ACK, not as the rest of a packet.
List<_Reply> _wholePackets(List<_Reply> replies, int lead, int? packetBytes) {
  if (packetBytes == null) return replies;
  var excess = replies.skip(lead).fold<int>(0, (n, r) => n + r.bytes.length) % packetBytes;
  final out = List.of(replies);
  while (excess > 0 && out.length > lead) {
    final last = out.removeLast();
    if (last.bytes.length > excess) {
      out.add(_Reply(Uint8List.sublistView(last.bytes, 0, last.bytes.length - excess), last.afterMs));
    }
    excess -= excess < last.bytes.length ? excess : last.bytes.length;
  }
  return out;
}

class _Stream {
  _Stream(this.replies, this.lead, this.packetBytes);
  final List<_Reply> replies;

  /// The leading ACK, which is not stream data.
  final int lead;
  final int? packetBytes;

  /// The next reply not yet sent.
  int next = 0;

  /// Stream bytes sent so far.
  int sent = 0;
}

/// A Shimmer that answers from conformance traces (conformance/traces): for trying a host, an app
/// or a test with no hardware on the desk.
///
/// A trace records a real device's side of a session: after each write the protocol made, the
/// bytes the device sent back, with their times. TraceSensor is a [Link] that does the same: when
/// the host writes, it finds that write in the traces and sends back what the device sent after
/// it, at the pace it was sent. A write made more than once is answered as the first trace that
/// recorded it answered it each time, in turn, the last answer again after that. A write it has no
/// record of goes unanswered, as a real device would leave a command it did not understand.
///
/// It is not a simulation: it answers what was recorded. A STOP it has no record of is answered
/// with the ACK a Shimmer3R sends under the 1-byte link CRC the recorded handshake asks for, and a
/// stream is sent cut to whole packets, so that a STOP after all of it is acknowledged too.
final class TraceSensor implements Link {
  /// [traces] are the text of each trace, the first taking precedence where two record a write.
  /// [minReplyMs] is the least time before a reply, so that none arrives inside the write that
  /// asked for it.
  TraceSensor(List<String> traces, {this.name = 'Shimmer3R (recorded)', this.minReplyMs = 2}) {
    for (final trace in traces) {
      final own = <String, List<_Exchange>>{};
      final ownByOpcode = <int, List<_Exchange>>{};
      for (final e in _exchangesOf(trace)) {
        own.putIfAbsent(e.write, () => []).add(e);
        ownByOpcode.putIfAbsent(int.parse(e.write.substring(0, 2), radix: 16), () => []).add(e);
      }
      own.forEach((write, answers) => _byWrite.putIfAbsent(write, () => answers));
      ownByOpcode.forEach((opcode, answers) => _byOpcode.putIfAbsent(opcode, () => answers));
    }
    _byOpcode.putIfAbsent(
      _stopStreaming,
      () => [_Exchange(_stopStreaming.toRadixString(16))..replies.add(_Reply(_unhex(_stopReply), 10))],
    );
  }

  @override
  final String name;

  @override
  String get description => 'Recorded';

  final int minReplyMs;

  /// Every write the host made, in order.
  final List<Uint8List> writes = [];

  void Function(Uint8List)? _onBytes;
  void Function(String)? _onLost;
  final _byWrite = <String, List<_Exchange>>{};
  final _byOpcode = <int, List<_Exchange>>{};

  /// How many times each write (by its hex, or by its opcode) has been answered.
  final _answered = <Object, int>{};
  final _timers = <Timer>{};
  _Stream? _stream;
  bool _closed = false;

  @override
  Future<void> open(void Function(Uint8List bytes) onBytes, void Function(String reason) onLost) async {
    if (_onBytes != null) throw StateError('a link is opened once');
    if (_closed) throw StateError('the link is closed');
    _onBytes = onBytes;
    _onLost = onLost;
  }

  @override
  Future<void> write(Uint8List bytes) async {
    if (_closed) throw StateError('the link is closed');
    writes.add(Uint8List.fromList(bytes));
    final key = _hex(bytes);
    // A write with the time in it (SET_RWC) never matches a recording exactly: then its opcode does.
    final exchange = _next(_byWrite[key], key) ?? _next(_byOpcode[bytes[0]], bytes[0]);
    // A STOP ends the stream being sent, after the packet in flight, as the firmware does: a packet
    // cut short would swallow the STOP's ACK.
    final tail = bytes[0] == _stopStreaming ? _endStream() : null;
    if (tail != null) _send(tail, 0);
    if (exchange == null) return;
    _Stream? stream;
    var replies = exchange.replies;
    if (bytes[0] == _startStreaming) {
      final lead = replies.isNotEmpty && replies.first.bytes.isNotEmpty && replies.first.bytes[0] == _ack ? 1 : 0;
      final packetBytes = _packetLength(replies);
      replies = _wholePackets(replies, lead, packetBytes);
      stream = _stream = _Stream(replies, lead, packetBytes);
    }
    for (var i = 0; i < replies.length; i++) {
      final reply = replies[i];
      _send(reply.bytes, reply.afterMs + (tail != null ? 1 : 0), () {
        if (stream != null && identical(_stream, stream)) {
          stream.next = i + 1;
          if (i >= stream.lead) stream.sent += reply.bytes.length;
        }
      });
    }
  }

  /// The next of a write's recorded answers, in turn, the last again after that.
  _Exchange? _next(List<_Exchange>? answers, Object key) {
    if (answers == null || answers.isEmpty) return null;
    final n = _answered[key] ?? 0;
    _answered[key] = n + 1;
    return answers[n < answers.length ? n : answers.length - 1];
  }

  void _send(Uint8List bytes, int afterMs, [void Function()? then]) {
    late Timer timer;
    timer = Timer(Duration(milliseconds: afterMs > minReplyMs ? afterMs : minReplyMs), () {
      _timers.remove(timer);
      if (_closed) return;
      then?.call();
      _onBytes?.call(Uint8List.fromList(bytes));
    });
    _timers.add(timer);
  }

  /// Stops the stream being sent; returns what is left of the packet in flight.
  Uint8List? _endStream() {
    final s = _stream;
    _stream = null;
    _cancelReplies();
    final packetBytes = s?.packetBytes;
    if (s == null || packetBytes == null) return null;
    var remaining = (packetBytes - s.sent % packetBytes) % packetBytes;
    final tail = <int>[];
    for (var i = s.next; i < s.replies.length && remaining > 0; i++) {
      final b = s.replies[i].bytes;
      final take = b.length < remaining ? b.length : remaining;
      tail.addAll(b.take(take));
      remaining -= take;
    }
    return tail.isEmpty ? null : Uint8List.fromList(tail);
  }

  @override
  Future<void> close() async {
    _closed = true;
    _cancelReplies();
  }

  /// A Bluetooth module update channel answering as a healthy IF820 would (bindings/CAPTURE.md):
  /// any image taken, checked against VERIFY's CRC-32, and after a good VERIFY the module restarts,
  /// which drops the link.
  @override
  UpdateChannel moduleUpdate() => _RecordedUpdateChannel(this);

  /// The link drops, as a device going out of range would.
  void drop([String reason = 'the link dropped']) {
    if (_closed) return;
    _closed = true;
    _cancelReplies();
    _onLost?.call(reason);
  }

  void _cancelReplies() {
    for (final t in _timers) {
      t.cancel();
    }
    _timers.clear();
  }
}

/// CRC-32/IEEE, which VERIFY carries.
int _crc32(List<int> bytes) {
  var crc = 0xffffffff;
  for (final b in bytes) {
    crc ^= b;
    for (var k = 0; k < 8; k++) {
      crc = crc & 1 != 0 ? (crc >> 1) ^ 0xedb88320 : crc >> 1;
    }
  }
  return (crc ^ 0xffffffff) & 0xffffffff;
}

/// The recorded sensor's update channel: a healthy module, answering after a few milliseconds.
final class _RecordedUpdateChannel implements UpdateChannel {
  _RecordedUpdateChannel(this._sensor);
  final TraceSensor _sensor;
  void Function(int)? _onStatus;
  List<int> _received = [];
  int _size = 0;
  bool _closed = false;

  @override
  Future<If820Service> open(void Function(int status) onStatus, void Function() onLost) {
    _onStatus = onStatus;
    return Future.delayed(const Duration(milliseconds: 30), () => If820Service.plain);
  }

  @override
  Future<If820Service> reconnect() => Future.delayed(const Duration(milliseconds: 30), () => If820Service.plain);

  @override
  Future<void> write(bool toData, Uint8List bytes) async {
    await Future<void>.delayed(const Duration(milliseconds: 5));
    if (toData) {
      _received.addAll(bytes);
      return;
    }
    final view = ByteData.sublistView(bytes);
    final command = bytes[0];
    int? status = 0;
    if (command == 2) {
      _size = view.getUint32(1, Endian.little);
      _received = [];
    } else if (command == 3) {
      status = _received.length == _size && _crc32(_received) == view.getUint32(1, Endian.little) ? 0 : 3;
    } else if (command == 7) {
      status = null;
    }
    if (status == null) return;
    final s = status;
    Timer(const Duration(milliseconds: 10), () {
      if (_closed && command != 3) return;
      _onStatus?.call(s);
      // The module restarts on its new image, dropping the link.
      if (command == 3 && s == 0) {
        Timer(
          const Duration(milliseconds: 50),
          () => _sensor.drop('the Bluetooth module restarted on its new firmware'),
        );
      }
    });
  }

  @override
  void drop() => _sensor.drop("the link was dropped for the Bluetooth module's update");

  @override
  Future<void> close() async => _closed = true;
}
