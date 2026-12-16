/// A BLE link for the shimmer-host-core Dart binding, over universal_ble: on macOS, iOS,
/// Android, Windows and Linux, as bindings/HOST.md defines a link in every binding. It finds a
/// Shimmer by its name or its service (bindings/HOST.md, finding a Shimmer over BLE), finds its serial service among those it offers (the
/// Shimmer3R's IF820 CYSPP, or the Shimmer3's RN4678 transparent UART), subscribes to it, and
/// writes each protocol write in pieces the link carries. On a Shimmer3R it also reaches the
/// Bluetooth module's update service (`moduleUpdate`).
library;

import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/foundation.dart' show TargetPlatform, defaultTargetPlatform;
import 'package:shimmer_host_core/if820.dart';
import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';
import 'package:universal_ble/universal_ble.dart' as ble;

/// A Shimmer found by a scan.
final class FoundShimmer {
  const FoundShimmer(this.id, this.name, this.rssi);

  /// The platform's id for it, which [BleLink] connects by.
  final String id;

  /// Its name as the platform reports it, e.g. `Shimmer3R-2F31-BLE`, or a Shimmer3's `Shimmer3-6A2B`
  /// or `S3BLE-6A2B`.
  final String name;
  final int? rssi;
}

/// Lists the Shimmers in range, by the rule every binding applies (`isShimmer`). universal_ble
/// reports one name for a device, so the rule takes it with the services advertised.
final class BleScanner {
  StreamSubscription<ble.BleDevice>? _subscription;

  /// Asks for the platform's Bluetooth permissions where it has them, and says whether Bluetooth is
  /// on.
  static Future<bool> ready() async {
    try {
      await ble.UniversalBle.requestPermissions();
    } catch (_) {
      // A platform without permissions to ask for.
    }
    return await ble.UniversalBle.getBluetoothAvailabilityState() == ble.AvailabilityState.poweredOn;
  }

  /// Scans for Shimmers, [onFound] getting each advertisement of one (the same device again as its
  /// signal changes), until [stop]. With [namePrefix], only those whose name starts with it.
  ///
  /// The scan has no platform filter: one on the name's prefix would hide a Shimmer3 advertising
  /// `S3BLE-XXXX`, and one on the service would hide every Shimmer3, which advertises none.
  Future<void> start(void Function(FoundShimmer shimmer) onFound, {String? namePrefix}) async {
    await stop();
    _subscription = ble.UniversalBle.scanStream.listen((d) {
      final name = d.name ?? d.rawName;
      if (!isShimmer(name, null, d.services)) return;
      if (namePrefix != null && !matchesShimmerName(namePrefix, name, null)) return;
      onFound(FoundShimmer(d.deviceId, shownShimmerName(name, null) ?? d.deviceId, d.rssi));
    });
    await ble.UniversalBle.startScan();
  }

  Future<void> stop() async {
    await _subscription?.cancel();
    _subscription = null;
    try {
      await ble.UniversalBle.stopScan();
    } catch (_) {
      // Not scanning.
    }
  }
}

String _uuid(String uuid) => ble.BleUuidParser.string(uuid);

/// A link to one Shimmer over BLE (bindings/HOST.md): bytes in from the serial service's
/// notifications, in order; each write cut to the ATT payload of the MTU and written without
/// response, one after another; `onLost` once, when the device disconnects without [close].
final class BleLink implements Link, KeepAliveLink, FirstStreamQuietLink {
  BleLink(this.id, {String? name, this.attempts = 3, this.retry = const Duration(seconds: 2)}) : name = name ?? id;

  /// BLE does not slow when it is left quiet: a session runs it without the keep-alive.
  @override
  bool get keepAlive => false;

  /// On macOS a Shimmer3R's first command waits for the link's quiet spell: macOS reads the
  /// device's name by itself shortly after the app's writes stop, and a Shimmer3R that is
  /// busy often never answers it, after which no write leaves the Mac. False elsewhere;
  /// iOS has not been measured.
  @override
  bool get firstStreamQuiet => defaultTargetPlatform == TargetPlatform.macOS;

  final String id;
  @override
  final String name;

  /// How many times to try to connect and find the service, a link still settling failing the
  /// first try now and then.
  final int attempts;
  final Duration retry;

  GattProfile? _profile;
  int _mtu = 23;
  StreamSubscription<Uint8List>? _values;
  StreamSubscription<bool>? _connection;
  Future<void> _writing = Future.value();
  bool _opened = false;
  bool _isOpen = false;
  bool _closed = false;

  /// The negotiated MTU, once open.
  int get mtu => _mtu;

  @override
  String get description => _isOpen ? 'BLE, MTU $_mtu' : 'BLE';

  @override
  Future<void> open(void Function(Uint8List bytes) onBytes, void Function(String reason) onLost) async {
    if (_opened) throw StateError('a link is opened once');
    _opened = true;
    for (var attempt = 1; ; attempt++) {
      if (_closed) throw StateError('the link was closed while it opened');
      try {
        await _openOnce(onBytes, onLost);
      } catch (e) {
        await _teardown();
        if (attempt >= attempts || _closed) rethrow;
        await Future<void>.delayed(retry);
        continue;
      }
      if (_closed) {
        await _teardown();
        throw StateError('the link was closed while it opened');
      }
      _isOpen = true;
      return;
    }
  }

  Future<void> _openOnce(void Function(Uint8List) onBytes, void Function(String) onLost) async {
    await ble.UniversalBle.connect(id, timeout: const Duration(seconds: 15));
    final services = await ble.UniversalBle.discoverServices(id);
    final offered = {for (final s in services) _uuid(s.uuid)};
    _profile = [shimmer3rGatt, shimmer3Gatt].where((p) => offered.contains(_uuid(p.service))).firstOrNull;
    final profile = _profile;
    if (profile == null) {
      throw StateError("$name offers neither the Shimmer3R's nor the Shimmer3's serial service");
    }
    try {
      _mtu = await ble.UniversalBle.requestMtu(id, 515);
    } catch (_) {
      // The platform's own: the writes are cut to the least, 23.
    }
    _values = ble.UniversalBle.characteristicValueStream(id, _uuid(profile.notify)).listen((bytes) {
      if (!_closed) onBytes(Uint8List.fromList(bytes));
    });
    // Lost only once open: a disconnect while opening fails the attempt instead.
    _connection = ble.UniversalBle.connectionStream(id).listen((connected) {
      if (connected || _closed || !_isOpen) return;
      _closed = true;
      unawaited(_teardown(disconnect: false));
      onLost('the device disconnected');
    });
    await ble.UniversalBle.subscribeNotifications(id, _uuid(profile.service), _uuid(profile.notify));
    final flow = profile.flow;
    if (flow != null) {
      try {
        await ble.UniversalBle.subscribeNotifications(id, _uuid(profile.service), _uuid(flow));
      } catch (_) {
        // The RX flow characteristic is best effort.
      }
    }
  }

  @override
  Future<void> write(Uint8List bytes) {
    if (_closed) return Future.error(StateError('the link is closed'));
    final profile = _profile;
    if (!_isOpen || profile == null) return Future.error(StateError('the link is not open'));
    final piece = _mtu - 3 > 20 ? _mtu - 3 : 20;
    // The pieces of two writes never interleave: each write waits for the one before it.
    final done = _writing.then((_) async {
      for (var at = 0; at < bytes.length; at += piece) {
        final end = at + piece < bytes.length ? at + piece : bytes.length;
        await ble.UniversalBle.write(
          id,
          _uuid(profile.service),
          _uuid(profile.write),
          Uint8List.sublistView(bytes, at, end),
          withoutResponse: true,
        );
      }
    });
    _writing = done.catchError((_) {});
    return done;
  }

  @override
  Future<void> close() async {
    if (_closed) return;
    _closed = true;
    if (_isOpen) await _teardown();
  }

  Future<void> _teardown({bool disconnect = true}) async {
    await _values?.cancel();
    await _connection?.cancel();
    _values = null;
    _connection = null;
    if (disconnect) {
      try {
        await ble.UniversalBle.disconnect(id);
      } catch (_) {
        // Gone already.
      }
    }
  }

  @override
  UpdateChannel? moduleUpdate() => _profile == shimmer3rGatt ? _BleUpdateChannel(this) : null;
}

/// A Shimmer3R's Bluetooth module update channel over the same connection: Infineon's OTA service,
/// its control point subscribed to, writes with response.
final class _BleUpdateChannel implements UpdateChannel {
  _BleUpdateChannel(this._link);
  final BleLink _link;
  String? _service;
  StreamSubscription<Uint8List>? _status;
  StreamSubscription<bool>? _connection;
  void Function(int)? _onStatus;
  void Function()? _onLost;
  bool _dropping = false;
  bool _closed = false;

  String get _id => _link.id;

  @override
  Future<If820Service> open(void Function(int status) onStatus, void Function() onLost) {
    _onStatus = onStatus;
    _onLost = onLost;
    return _attach();
  }

  @override
  Future<If820Service> reconnect() async {
    try {
      await ble.UniversalBle.connect(_id, timeout: const Duration(seconds: 15));
    } catch (e) {
      throw UpdateChannelException('$e', transient: true);
    }
    return _attach();
  }

  Future<If820Service> _attach() async {
    if (_closed) throw const UpdateChannelException('the update channel is closed', transient: false);
    _dropping = false;
    final List<ble.BleService> services;
    try {
      services = await ble.UniversalBle.discoverServices(_id);
    } catch (e) {
      throw UpdateChannelException('$e', transient: true);
    }
    final offered = {for (final s in services) _uuid(s.uuid)};
    final secure = offered.contains(_uuid(If820UpdateGatt.secureService));
    final plain = offered.contains(_uuid(If820UpdateGatt.service));
    if (!secure && !plain) {
      throw UpdateChannelException("${_link.name} has no Bluetooth module update service", transient: false);
    }
    _service = _uuid(plain ? If820UpdateGatt.service : If820UpdateGatt.secureService);
    await _status?.cancel();
    await _connection?.cancel();
    _status = ble.UniversalBle.characteristicValueStream(_id, _uuid(If820UpdateGatt.controlPoint)).listen((bytes) {
      if (!_closed && bytes.isNotEmpty) _onStatus?.call(bytes[0]);
    });
    _connection = ble.UniversalBle.connectionStream(_id).listen((connected) {
      if (!connected && !_closed && !_dropping) _onLost?.call();
    });
    try {
      await ble.UniversalBle.subscribeNotifications(_id, _service!, _uuid(If820UpdateGatt.controlPoint));
    } catch (e) {
      throw UpdateChannelException('$e', transient: true);
    }
    return plain ? If820Service.plain : If820Service.secure;
  }

  @override
  Future<void> write(bool toData, Uint8List bytes) => ble.UniversalBle.write(
    _id,
    _service!,
    _uuid(toData ? If820UpdateGatt.data : If820UpdateGatt.controlPoint),
    bytes,
  );

  @override
  void drop() {
    _dropping = true;
    unawaited(ble.UniversalBle.disconnect(_id).catchError((_) {}));
  }

  @override
  Future<void> close() async {
    _closed = true;
    await _status?.cancel();
    await _connection?.cancel();
  }
}
