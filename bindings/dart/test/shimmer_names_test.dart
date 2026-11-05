// The rule a scan and a BLE link apply (bindings/HOST.md, finding a Shimmer over BLE), held to what
// units advertise: a Shimmer3R the same name both ways, with its serial service; a Shimmer3 its stock
// BLE name, S3BLE-XXXX, while its device name is its Classic one.

import 'package:shimmer_logandstream/shimmer_logandstream.dart';
import 'package:test/test.dart';

void main() {
  const cyspp = '65333333-A115-11E2-9E9A-0800200CA100';

  test('a Shimmer3R is a Shimmer by its name or its service', () {
    expect(isShimmer('Shimmer3R-86F8-BLE', 'Shimmer3R-86F8-BLE', [cyspp]), isTrue);
    expect(isShimmer('Shimmer3R-86F8-BLE', null), isTrue);
    // Renamed through the names view: still found by its service.
    expect(isShimmer('AcmeBLE-86F8-BLE', null, [cyspp.toLowerCase()]), isTrue);
  });

  test('a Shimmer3 advertising its stock BLE name is a Shimmer', () {
    // What a Shimmer3 (RN4678) advertises: its stock BLE name, and no service.
    expect(isShimmer('S3BLE-BE69', 'Shimmer3-BE69'), isTrue);
    expect(isShimmer('S3BLE-BE69', null), isTrue);
    expect(isShimmer(null, 'Shimmer3-BE69'), isTrue);
  });

  test('other devices are not', () {
    expect(isShimmer('Polar H10 1234', null), isFalse);
    expect(isShimmer(null, null), isFalse);
    expect(isShimmer('AcmeBLE-BE69', 'Acme-BE69'), isFalse);
  });

  test('a name asked for matches either name', () {
    expect(matchesShimmerName('Shimmer3-BE69', 'S3BLE-BE69', 'Shimmer3-BE69'), isTrue);
    expect(matchesShimmerName('S3BLE-BE69', 'S3BLE-BE69', null), isTrue);
    expect(matchesShimmerName('Shimmer3-BE69', 'S3BLE-BE69', null), isFalse);
    expect(matchesShimmerName('Shimmer3R-2F31', 'Shimmer3R-86F8-BLE', 'Shimmer3R-86F8-BLE'), isFalse);
  });

  test('a scan lists the device name first', () {
    expect(shownShimmerName('S3BLE-BE69', 'Shimmer3-BE69'), 'Shimmer3-BE69');
    expect(shownShimmerName('S3BLE-BE69', null), 'S3BLE-BE69');
    expect(shownShimmerName('S3BLE-BE69', ''), 'S3BLE-BE69');
    expect(shownShimmerName(null, null), isNull);
  });
}
