// How long each piece of a BLE write is (bindings/HOST.md, "Writes out"): the ATT payload of the
// MTU, and no more than the device's module takes. A Shimmer3R's IF820 on module firmware
// v1.4.16.16 never answers a write of 64 bytes or more.

import 'package:shimmer_logandstream/shimmer_logandstream.dart';
import 'package:test/test.dart';

void main() {
  test("a Shimmer3R's module takes fewer than 64 bytes in one write", () {
    expect(shimmer3rMaxWrite, lessThan(64));
    expect(shimmer3rGatt.maxWrite, shimmer3rMaxWrite);
    expect(shimmer3Gatt.maxWrite, isNull);
  });

  test("a Shimmer3R's writes go in pieces of 20, whatever the MTU", () {
    for (final mtu in [517, 515, 247, 23]) {
      expect(gattWritePiece(mtu, shimmer3rGatt), 20, reason: 'MTU $mtu');
    }
  });

  test("a Shimmer3's writes go in pieces of the ATT payload, at least 20", () {
    expect(gattWritePiece(517, shimmer3Gatt), 514);
    expect(gattWritePiece(160, shimmer3Gatt), 157);
    expect(gattWritePiece(23, shimmer3Gatt), 20);
  });
}
