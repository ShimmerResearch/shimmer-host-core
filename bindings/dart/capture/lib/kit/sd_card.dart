// A Shimmer3R's SD card over Bluetooth in Shimmer Capture (bindings/CAPTURE.md): the card's folders
// and free space; the files ticked downloaded into a folder, under Consensys' backup layout or as
// the card lays them out, with progress, abort and resume; each verified, and the verified deleted
// from the card with the folders they leave empty. The files the firmware writes beside a data file
// (events/, audio/) go with their session: downloaded after it with the layout off, left on the card
// and counted with it on. The library does the transfer and pairs the files; this does the folders
// and the files.

import 'dart:io';

import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';

import 'configure.dart';
import 'device.dart';
import 'event_log.dart';
import 'markers.dart';

/// A file to download, with its size on the card.
final class SdFile {
  const SdFile(this.path, this.size, {this.companion = false});
  final String path;
  final int size;

  /// A file written beside a data file (an event file, a WAV, a fingerprint file), verified by the
  /// library's parser for its kind instead of `SdDataFile`.
  final bool companion;
}

/// A download: the device's MAC, where it goes, its files, those done and those verified (in
/// order). Kept after it ends, to resume and to delete from.
final class SdRun {
  SdRun({
    required this.mac,
    required this.folder,
    required this.stamp,
    required this.consensys,
    required this.files,
    this.companionsLeft = 0,
    this.unlisted = const [],
  });
  final String? mac;
  final Directory folder;

  /// The import's folder for Consensys: this host's local time, yyyy-MM-dd_HH.mm.ss.
  final String stamp;
  final bool consensys;
  final List<SdFile> files;
  final Set<String> done = {};
  final List<String> verified = [];

  /// With Consensys backup layout on, the files written beside the data files it took that it left
  /// on the card.
  final int companionsLeft;

  /// The companion folders the card refused to list for a reason other than "not found": their
  /// sessions have none of that kind in this download.
  final List<String> unlisted;
  bool get finished => done.length == files.length;
}

/// The download under way, for the progress bar.
final class SdProgress {
  SdProgress(this.count, this.total);
  int index = 0;
  final int count;
  String path = '';
  final int total;
  int done = 0;

  /// Held already when it started: not counted in the rate.
  int resumedFrom = 0;
  final Stopwatch _clock = Stopwatch()..start();

  double get bytesPerSecond {
    final s = _clock.elapsedMilliseconds / 1000;
    return s > 0 ? (done - (resumedFrom < done ? resumedFrom : done)) / s : 0;
  }

  double get secondsLeft => bytesPerSecond > 0 ? (total - (done < total ? done : total)) / bytesPerSecond : double.nan;
}

final class SdCard {
  SdCard(this.device, {required this.onChange});

  /// The device's view now: a reconnection reads the card afresh and keeps the download, to resume.
  Device device;
  final void Function() onChange;

  /// The free and total KiB; null until read.
  List<double>? free;

  /// Each folder listed, by its path ("/" the root).
  Map<String, List<SdEntry>> folders = {};

  /// The folder shown.
  String at = '/';

  /// The paths ticked in it.
  Set<String> selected = {};
  SdRun? run;
  SdProgress? progress;
  bool busy = false;

  /// Consensys' backup layout: `<stamp>/<MAC>/<the card's path>`.
  bool consensys = true;

  void attach(Device d) {
    if (identical(d, device)) return;
    device = d;
    free = null;
    folders = {};
    at = '/';
    selected = {};
  }

  List<SdEntry> get entries => folders[at] ?? const [];
  bool get resumable => run != null && !run!.finished && run!.mac == device.f.macAddress;

  static String child(String dir, String name) => dir == '/' ? name : '$dir/$name';
  static String parent(String path) {
    final i = path.lastIndexOf('/');
    return i < 0 ? '/' : path.substring(0, i);
  }

  /// This host's local time as Consensys names an import's folder: 2026-11-03_14.25.01.
  static String importStamp([DateTime? date]) {
    final t = (date ?? DateTime.now()).toLocal();
    String two(int n) => n.toString().padLeft(2, '0');
    return '${t.year}-${two(t.month)}-${two(t.day)}_${two(t.hour)}.${two(t.minute)}.${two(t.second)}';
  }

  ShimmerSession? get _s => device.f.ended ? null : device.session;

  /// Runs [body] as the view's one step at a time; what failed, or null.
  Future<String?> _working(Future<String?> Function(ShimmerSession s) body) async {
    final s = _s;
    if (s == null) return 'not connected';
    busy = true;
    onChange();
    try {
      return await body(s);
    } catch (e) {
      return '$e';
    } finally {
      busy = false;
      onChange();
    }
  }

  /// The free space and the card's root.
  Future<String?> open() => _working((s) async {
    final space = await s.sdFreeSpace();
    if (!space.complete) return space.message;
    free = space.figures;
    folders = {};
    at = '/';
    selected = {};
    return _list(s, '/');
  });

  /// Shows a folder, listing it the first time.
  Future<String?> openFolder(String path) async {
    if (folders.containsKey(path)) {
      at = path;
      selected = {};
      onChange();
      return null;
    }
    return _working((s) async {
      final problem = await _list(s, path);
      if (problem != null) return problem;
      at = path;
      selected = {};
      return null;
    });
  }

  /// Every entry of a folder, 16 at a time.
  Future<String?> _list(ShimmerSession s, String path) async => (await _listing(s, path))?.message;

  /// Every entry of a folder, 16 at a time; the result that refused it, or null.
  Future<SdResult?> _listing(ShimmerSession s, String path) async {
    final entries = <SdEntry>[];
    for (;;) {
      final r = await s.sdListDirectory(path, start: entries.length);
      if (!r.complete) return r;
      entries.addAll(r.entries);
      if (r.figures.length < 2 || r.figures[1] != 1 || r.entries.isEmpty) break;
    }
    folders[path] = entries;
    return null;
  }

  /// The files ticked, folders walked (listing what has not been listed), downloaded into [folder].
  /// Before any is downloaded, the companion folders of the sessions they are taken from are listed;
  /// with Consensys backup layout off each data file brings its companions, and with it on they are
  /// counted and left on the card.
  Future<String?> download(Directory folder) async {
    final layout = consensys;
    final files = <SdFile>[];
    final taken = <SdFile>[];
    var left = 0;
    var unlisted = <String>[];
    final picked = await _working((s) async {
      for (final e in entries) {
        final path = child(at, e.name);
        if (!selected.contains(path) || e.nameTruncated) continue;
        if (e.directory) {
          final problem = await _walk(s, path, files);
          if (problem != null) return problem;
        } else {
          files.add(SdFile(path, e.size));
        }
      }
      if (files.isEmpty) return 'nothing ticked to download';
      final ticked = sdTicked(files, consensys: layout, companion: (p) => s.protocol.sdDataPathForCompanion(p) != null);
      if (ticked.isEmpty) return 'with Consensys backup layout, the files written beside a data file stay on the card';
      final kinds = _companionKinds();
      unlisted = await _listCompanions(s, ticked, kinds);
      for (final f in ticked) {
        if (taken.any((t) => t.path == f.path)) continue;
        taken.add(f);
        final companions = _companions(s, f, kinds);
        if (layout) {
          left += companions.length;
        } else {
          taken.addAll(companions.where((c) => !taken.any((t) => t.path == c.path)).toList());
        }
      }
      return null;
    });
    if (picked != null) return picked;
    final r = run = SdRun(
      mac: device.f.macAddress,
      folder: folder,
      stamp: importStamp(),
      consensys: layout,
      files: taken,
      companionsLeft: left,
      unlisted: unlisted,
    );
    device.say(
      LogLevel.info,
      'downloading ${r.files.length} file(s), ${byteCount(r.files.fold(0, (n, f) => n + f.size))}'
      '${layout ? ', leaving $left companion file(s) on the card' : ''}',
    );
    return resume();
  }

  /// The kinds of file written beside a data file that the device has, in the library's order: the
  /// event file where its probe said it has the event markers, the WAV and the fingerprint file
  /// where it said it records audio; none where it was not asked.
  List<SdCompanionKind> _companionKinds() => [
    for (final kind in SdCompanionKind.all)
      if ((kind.name == 'events' && device.f.eventChannel == true) || (kind.name == 'audio' && device.f.audio == true))
        kind,
  ];

  /// Lists the folder of each session a file under data/ is taken from, under each kind's root, as a
  /// folder is (once): the sessions in the order their first files come, and for each the kinds in
  /// the library's order. A listing refused as not found (FatFs 4 or 5) means that session has none
  /// of that kind; any other refusal is returned, and that session has none of that kind in this
  /// download.
  Future<List<String>> _listCompanions(ShimmerSession s, List<SdFile> files, List<SdCompanionKind> kinds) async {
    final sessions = <String>[];
    for (final f in files) {
      final dir = parent(f.path);
      if (f.path.startsWith('data/') && !sessions.contains(dir)) sessions.add(dir);
    }
    final refusals = <String>[];
    for (final dir in sessions) {
      for (final kind in kinds) {
        final companions = s.protocol.sdCompanionPath(dir, kind: kind.index);
        if (companions == null || folders.containsKey(companions)) continue;
        final refused = await _listing(s, companions);
        if (refused == null || refused.status == 4 || refused.status == 5) continue;
        refusals.add(refused.message);
        device.say(LogLevel.warning, '$companions: not listed, so its files stay (${refused.message})');
      }
    }
    return refusals;
  }

  /// A data file's companions, of the kinds given, in the library's order of kinds and extensions
  /// (the event file; the WAV, then the fingerprint file), where its session's listing has them.
  List<SdFile> _companions(ShimmerSession s, SdFile file, List<SdCompanionKind> kinds) {
    if (!file.path.startsWith('data/')) return const [];
    final out = <SdFile>[];
    for (final kind in kinds) {
      final List<int?> extensions = kind.extensions.isEmpty
          ? [null]
          : [for (var i = 0; i < kind.extensions.length; i++) i];
      for (final e in extensions) {
        final path = s.protocol.sdCompanionPath(file.path, kind: kind.index, fileExtension: e);
        if (path == null) continue;
        final dir = parent(path);
        for (final entry in folders[dir] ?? const <SdEntry>[]) {
          if (!entry.directory && child(dir, entry.name) == path) out.add(SdFile(path, entry.size, companion: true));
        }
      }
    }
    return out;
  }

  Future<String?> _walk(ShimmerSession s, String dir, List<SdFile> files) async {
    if (!folders.containsKey(dir)) {
      final problem = await _list(s, dir);
      if (problem != null) return problem;
    }
    for (final e in folders[dir] ?? const <SdEntry>[]) {
      if (e.nameTruncated) continue;
      final path = child(dir, e.name);
      if (e.directory) {
        final problem = await _walk(s, path, files);
        if (problem != null) return problem;
      } else {
        files.add(SdFile(path, e.size));
      }
    }
    return null;
  }

  /// Carries on with the download: a file already whole in the folder is not read again, one part
  /// held resumes from its size. Stops at the first that does not finish (aborted, the card lost).
  Future<String?> resume() async {
    final r = run;
    if (r == null) return 'nothing to resume';
    return _working((s) async {
      final p = progress = SdProgress(r.files.length, r.files.fold(0, (n, f) => n + f.size));
      try {
        for (var index = 0; index < r.files.length; index++) {
          final f = r.files[index];
          p
            ..index = index
            ..path = f.path;
          onChange();
          if (r.done.contains(f.path)) {
            p.done += f.size;
            continue;
          }
          // The library's backup path is empty for a card path that would leave the folder: it is
          // asked in both layouts, as the library's word on the path. Then the file itself must
          // lie inside the folder. Both before anything is made on disk.
          final accepted = s.protocol.sdBackupPath(f.path, importStamp: r.stamp);
          final file = accepted.isEmpty ? null : sdFileInside(r.folder, r.consensys ? accepted : f.path);
          if (file == null) {
            return 'SD card: ${f.path}: not downloaded: it would be written outside ${r.folder.path}';
          }
          await file.parent.create(recursive: true);
          final held = await file.exists() ? await file.length() : null;
          final offset = held != null && held <= f.size ? held : 0;
          final base = p.done;
          p
            ..done += offset
            ..resumedFrom += offset;
          if (offset < f.size) {
            final raf = await file.open(mode: offset == 0 ? FileMode.write : FileMode.append);
            await raf.truncate(offset);
            var failed = false;
            Future<void> writing = Future.value();
            final result = await s.sdDownload(
              f.path,
              offset: offset,
              onData: (at, bytes) {
                writing = writing.then((_) async {
                  try {
                    await raf.setPosition(at);
                    await raf.writeFrom(bytes);
                  } catch (_) {
                    failed = true;
                  }
                });
                p.done = base + at + bytes.length;
                onChange();
              },
            );
            await writing;
            await raf.close();
            if (!result.complete) return result.message;
            if (failed) return '${file.path}: a write to the file failed';
          } else {
            device.say(LogLevel.info, '${f.path}: already whole in the folder');
          }
          r.done.add(f.path);
          final why = await unverified(file, f.size, companion: f.companion);
          if (why != null) {
            device.say(LogLevel.warning, '${f.path}: not verified, so not to be deleted ($why)');
          } else {
            r.verified.add(f.path);
            device.say(LogLevel.info, '${f.path}: verified, ${byteCount(f.size)}');
          }
          p.done = base + f.size;
        }
        device.say(
          LogLevel.info,
          'downloaded ${r.done.length} file(s), ${r.verified.length} verified, into '
          '${r.consensys ? '${r.folder.path}/${r.stamp}' : r.folder.path}',
        );
        return null;
      } finally {
        progress = null;
      }
    });
  }

  /// Stops the download under way.
  void abort() {
    device.say(LogLevel.info, 'aborting the download');
    device.session?.sdAbort();
  }

  /// A file downloaded whole and read by the library as a logged file: its header parses, its
  /// records decode; a companion read instead by the library's parser for its kind (the WAV by its
  /// header, with its length). Why not, or null if it is.
  static Future<String?> unverified(File file, int size, {bool companion = false}) async {
    final List<int> data;
    try {
      data = await file.readAsBytes();
    } catch (_) {
      return 'it cannot be read back';
    }
    if (data.length != size) return '${data.length} bytes where the card has $size';
    if (companion) {
      try {
        CompanionFile.of(file.uri.pathSegments.last).read(data);
        return null;
      } on Refused catch (e) {
        return e.reason;
      } catch (e) {
        return '$e';
      }
    }
    final reader = SdDataFile();
    try {
      reader.receive(data);
      reader.finish();
      return reader.records > 0 ? null : 'no records';
    } catch (e) {
      return '$e';
    } finally {
      reader.dispose();
    }
  }

  /// Deletes the verified files from the card, in the order they were downloaded, then the folders
  /// they leave empty, deepest first, inside data/ and, where the device has them, events/ and
  /// audio/ (the firmware deletes nothing else); at one depth in the order their files were
  /// downloaded, so a session's folder under data/ before its companions'. A folder not listed here
  /// is left alone, and the card refuses one that is not empty.
  Future<String?> deleteVerified() async {
    final r = run;
    if (r == null || r.verified.isEmpty) return 'nothing verified to delete';
    final roots = ['data/', for (final kind in _companionKinds()) '${kind.name}/'];
    return _working((s) async {
      String? problem;
      final emptied = <String>[];
      for (final path in List.of(r.verified)) {
        final result = await s.sdDelete(path);
        if (!result.complete) {
          problem ??= result.message;
          continue;
        }
        r.verified.remove(path);
        final dir = parent(path);
        folders[dir]?.removeWhere((e) => child(dir, e.name) == path);
        if (!emptied.contains(dir)) emptied.add(dir);
      }
      int depth(String p) => p.split('/').length;
      while (emptied.isNotEmpty) {
        // The first of the deepest: the order the folders were emptied in.
        var deepest = 0;
        for (var i = 1; i < emptied.length; i++) {
          if (depth(emptied[i]) > depth(emptied[deepest])) deepest = i;
        }
        final dir = emptied.removeAt(deepest);
        if (!roots.any(dir.startsWith) || folders[dir]?.isEmpty != true) continue;
        final result = await s.sdDelete(dir);
        if (!result.complete) {
          problem ??= result.message;
          continue;
        }
        folders.remove(dir);
        final up = parent(dir);
        folders[up]?.removeWhere((e) => child(up, e.name) == dir);
        if (!emptied.contains(up)) emptied.add(up);
      }
      while (at != '/' && !folders.containsKey(at)) {
        at = parent(at);
      }
      selected = {};
      return problem;
    });
  }
}

/// The files ticked that a download takes, before the data files' companions join them
/// (bindings/CAPTURE.md): each once; a file written beside a data file that is ticked itself
/// ([companion] says so of its path) as a companion, read by its kind's parser; with Consensys
/// backup layout, without those, which stay on the card.
List<SdFile> sdTicked(List<SdFile> files, {required bool consensys, required bool Function(String path) companion}) {
  final out = <SdFile>[];
  for (final f in files) {
    if (out.any((t) => t.path == f.path)) continue;
    if (!companion(f.path)) {
      out.add(f);
    } else if (!consensys) {
      out.add(SdFile(f.path, f.size, companion: true));
    }
  }
  return out;
}

/// The file [relative] (a path on the card, or its backup path) names under [folder], or null where
/// it would lie anywhere else: `..`, a rooted path or a `\` taking it out (bindings/CAPTURE.md). A
/// file is made only inside the folder chosen.
File? sdFileInside(Directory folder, String relative) {
  if (relative.isEmpty) return null;
  final base = Uri.directory(folder.absolute.path, windows: Platform.isWindows).normalizePath();
  final target = base.resolveUri(Uri(path: relative.replaceAll(r'\', '/')));
  final inside = target.path.startsWith(base.path) && target.path.length > base.path.length;
  return inside ? File.fromUri(target) : null;
}
