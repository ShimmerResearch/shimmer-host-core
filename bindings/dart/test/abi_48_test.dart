// The calls of C ABI 48 through the Dart binding: an Infineon test build's image (the build a module
// runs, which modules it is offered to, when it has taken, and the sensor firmware it needs), and
// the Bluetooth module's label. The same checks as the library's own tests of its C ABI.

import 'dart:io';

import 'package:shimmer_host_core/if820.dart';
import 'package:shimmer_host_core/logandstream.dart';
import 'package:test/test.dart';

import 'trace_format.dart';

const v16 = 'CYW20820 app=v01.04.16.16, stack=0x00000000, protocol=0x0104, hardware=0xf1';
const v18 = 'CYW20820 app=v01.04.18.18, stack=0x00000233, protocol=0x0104, hardware=0x50';
const v18Test254 = '$v18, build=test_254';
const v18Test249 = '$v18, build=test_249';
const rn4678 = 'RN4678 V1.23 06/30/2021 (c)Microchip Technology Inc';

void main() {
  group('C ABI 48', () {
    test('the module has one label', () {
      final p = LogAndStreamProtocol();
      expect(p.bluetoothModuleLabel(v18Test249), 'IF820 v1.4.18.18 test_249');
      expect(p.bluetoothModuleLabel(v16), 'IF820 v1.4.16.16');
      expect(p.bluetoothModuleLabel(rn4678), 'RN4678 v1.23');
      expect(p.bluetoothModuleLabel('RN4678 V1.24\r\n(c)Someone'), 'RN4678 V1.24 (c)Someone');
      expect(p.bluetoothModuleLabel(''), isNull);
      final d = DockProtocol();
      expect(d.bluetoothModuleLabel(v18), 'IF820 v1.4.18.18');
      expect(d.bluetoothModuleLabel('  '), isNull);
    });

    test('a test build is named by the banner', () {
      final p = LogAndStreamProtocol();
      expect(p.if820ModuleBuild(v18Test249), 'test_249');
      expect(p.if820ModuleVersion(v18Test249), '1.4.18.18');
      expect(p.if820ModuleBuild(v18), isNull);
      expect(p.if820ModuleBuild(rn4678), isNull);
    });

    test('a same-version module is offered a build only where the image replaces it', () {
      const replaces = ['release', 'test_254'];
      expect(if820UpdateOffered(banner: v16, version: '1.4.18.18', build: 'test_249', replaces: replaces), isTrue);
      expect(if820UpdateOffered(banner: v18, version: '1.4.18.18', build: 'test_249', replaces: replaces), isTrue);
      expect(if820UpdateOffered(banner: v18Test254, version: '1.4.18.18', build: 'test_249', replaces: replaces), isTrue);
      expect(if820UpdateOffered(banner: v18Test249, version: '1.4.18.18', build: 'test_249', replaces: replaces), isFalse);
      expect(if820UpdateOffered(banner: v18, version: '1.4.18.18', build: 'test_249'), isFalse);
      expect(if820UpdateOffered(banner: rn4678, version: '1.4.18.18', build: 'test_249', replaces: replaces), isFalse);
      expect(if820UpdateOffered(banner: v18Test254, version: '1.4.18.18', replaces: ['test_254']), isTrue);
    });

    test("an update has taken when the module runs the image's version and build", () {
      expect(if820UpdateInstalled(banner: v18Test249, version: '1.4.18.18', build: 'test_249'), isTrue);
      expect(if820UpdateInstalled(banner: v18Test254, version: '1.4.18.18', build: 'test_249'), isFalse);
      expect(if820UpdateInstalled(banner: v18, version: '1.4.18.18', build: 'test_249'), isFalse);
      expect(if820UpdateInstalled(banner: v18, version: '1.4.18.18'), isTrue);
      expect(if820UpdateInstalled(banner: v16, version: '1.4.18.18'), isFalse);
    });

    // The recorded Shimmer3R is on v1.01.022: a public release's image, not a test build's.
    test('a test build needs a sensor that names the build', () {
      final p = LogAndStreamProtocol();
      expect(p.if820UnsupportedReasonFor(testBuild: true), If820Unsupported.unknown);
      for (final line in File('../../conformance/traces/logandstream/if820_shimmer3r_v1_01_022.trace').readAsLinesSync()) {
        final call = line.split('\t');
        if (call[0] != 'call') continue;
        if (call[1] == 'if820unsupported') break;
        final m = int.parse(call[2]), w = int.parse(call[3]);
        switch (call[1]) {
          case 'connect':
            p.connect(monotonicMs: m, wallMs: w);
          case 'receive':
            p.receive(bytes(call[4]), monotonicMs: m, wallMs: w);
          case 'tick':
            p.tick(monotonicMs: m, wallMs: w);
        }
      }
      expect(p.if820UnsupportedReasonFor(testBuild: false), If820Unsupported.none);
      expect(p.if820UnsupportedFor(testBuild: false), isNull);
      expect(p.if820UnsupportedReasonFor(testBuild: true), If820Unsupported.buildNotReported);
      expect(
        p.if820UnsupportedFor(testBuild: true),
        "the module update needs LogAndStream v1.01.027 or later on the sensor, the first that names the module's test build",
      );
    });
  });
}
