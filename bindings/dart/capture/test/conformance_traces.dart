// The conformance traces (conformance/traces), a folder for each product family: one found by its name.

import 'dart:io';

/// A conformance trace's file by its name, from whichever family's folder holds it.
File conformanceTrace(String name) => Directory('../../../conformance/traces')
    .listSync()
    .whereType<Directory>()
    .map((Directory d) => File('${d.path}/$name.trace'))
    .firstWhere((File f) => f.existsSync(), orElse: () => throw StateError('no conformance trace $name'));
