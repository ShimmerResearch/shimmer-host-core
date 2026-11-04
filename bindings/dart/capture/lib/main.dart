// Shimmer Capture on the Dart binding, in Flutter: what bindings/CAPTURE.md says every binding's
// Capture app does.

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:path_provider/path_provider.dart';

import 'kit/capture_model.dart';
import 'ui/home.dart';

Future<String> loadTrace(String name) => rootBundle.loadString('assets/traces/$name.trace');

Future<Directory> captureFolder() async {
  final documents = await getApplicationDocumentsDirectory();
  return Directory('${documents.path}/Shimmer Capture');
}

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final model = CaptureModel(loadTrace: loadTrace, folder: await captureFolder());
  runApp(CaptureApp(model));
}

class CaptureApp extends StatelessWidget {
  const CaptureApp(this.model, {super.key});
  final CaptureModel model;

  @override
  Widget build(BuildContext context) {
    const seed = Color(0xFF0B6E99);
    return MaterialApp(
      title: 'Shimmer Capture',
      debugShowCheckedModeBanner: false,
      theme: ThemeData(colorSchemeSeed: seed, useMaterial3: true, visualDensity: VisualDensity.compact),
      darkTheme: ThemeData(
        colorSchemeSeed: seed,
        brightness: Brightness.dark,
        useMaterial3: true,
        visualDensity: VisualDensity.compact,
      ),
      home: HomePage(model),
    );
  }
}
