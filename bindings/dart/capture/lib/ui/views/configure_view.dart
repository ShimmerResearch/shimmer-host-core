// The configuration editor (bindings/CAPTURE.md): the device's configuration edited as the Java
// driver edits it, through the library's Configuration, taken from what the handshake read and
// afresh after every configuration write, after the probes at READY and on Revert. Nothing reaches
// the device until Write, which makes the firmware's own checks on the edit first, and asks before
// raw audio is recorded.

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart' hide State;

import '../../kit/capture_model.dart';
import '../../kit/configure.dart';
import '../../kit/device.dart';
import '../../kit/exg_card.dart';

class ConfigureView extends StatefulWidget {
  const ConfigureView(this.model, this.device, {super.key});
  final CaptureModel model;
  final Device device;

  @override
  State<ConfigureView> createState() => _ConfigureViewState();
}

class _ConfigureViewState extends State<ConfigureView> {
  Configuration? c;
  int _writes = -1;
  int _probes = -1;
  List<String> notes = const [];
  String? refused;

  Device get d => widget.device;

  void _take() {
    c?.dispose();
    c = d.editConfiguration();
    _writes = d.f.configurationWrites;
    _probes = d.f.probes;
    notes = const [];
    refused = null;
  }

  @override
  void dispose() {
    c?.dispose();
    super.dispose();
  }

  void _change(void Function(Configuration c) edit) {
    final config = c;
    if (config == null) return;
    setState(() {
      try {
        edit(config);
        refused = null;
      } on Refused catch (e) {
        refused = e.reason;
      } on ShimmerLibraryException catch (e) {
        refused = '$e';
      }
    });
  }

  /// Chip [chip]'s register bank as typed, into the edit: a new configuration from the edit's bytes
  /// with those 10 replaced, for the device's identity. Text that is not 10 bytes of hex is refused,
  /// with why, and changes nothing.
  void _editBank(int chip, String text) {
    final config = c;
    if (config == null) return;
    setState(() {
      try {
        final DeviceIdentity? id = d.deviceIdentity;
        if (id == null) throw const ExgBankRefused('no configuration to edit');
        final f = d.figures();
        final next = editExgBank(config, chip, text, id, eventChannel: f.eventChannel, audio: f.audio);
        config.dispose();
        c = next;
        notes = const [];
        refused = null;
      } on ExgBankRefused catch (e) {
        refused = "ExG chip ${chip + 1}'s registers: ${e.reason}";
      } on Refused catch (e) {
        refused = "ExG chip ${chip + 1}'s registers: ${e.reason}";
      } on ShimmerLibraryException catch (e) {
        refused = "ExG chip ${chip + 1}'s registers: $e";
      }
    });
  }

  /// Write: the firmware's own checks on the edit, the question where it would record raw audio,
  /// then the write.
  Future<void> _write(Configuration config) async {
    await d.writeEdit(config, confirm: _confirm);
    if (mounted) setState(() {});
  }

  /// Asks before raw audio is recorded; no unless the answer is Write.
  Future<bool> _confirm(String question) async {
    final bool? ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Record raw audio?'),
        content: Text(question),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: const Text('Cancel')),
          FilledButton(onPressed: () => Navigator.pop(context, true), child: const Text('Write')),
        ],
      ),
    );
    return ok == true;
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: widget.model,
    builder: (context, _) {
      // Taken afresh after every configuration write, and after the probes at READY, which decide
      // which settings it has.
      if (c == null || d.f.configurationWrites != _writes || d.f.probes != _probes) _take();
      final config = c;
      final theme = Theme.of(context);
      if (config == null) return const Center(child: Text('The handshake has not read a configuration yet.'));
      final f = d.figures();
      final changed = changedBytes(config.bytes, d.deviceConfiguration);
      final problems = config.problems;
      return ListView(
        padding: const EdgeInsets.all(16),
        children: [
          Wrap(
            spacing: 8,
            runSpacing: 8,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [
              FilledButton(
                onPressed: f.ready && changed > 0 ? () => unawaited(_write(config)) : null,
                child: const Text('Write'),
              ),
              OutlinedButton(onPressed: () => setState(_take), child: const Text('Revert')),
              Text(
                '$changed byte(s) of ${d.deviceConfiguration.length} changed; '
                '${config.samplingRate.toStringAsFixed(1)} Hz',
              ),
            ],
          ),
          if (f.configurationResult != null) ...[
            const SizedBox(height: 6),
            Text(f.configurationResult!, style: theme.textTheme.bodySmall),
          ],
          if (f.firmwareChecks != null) ...[
            const SizedBox(height: 6),
            Text(
              "The firmware's own checks changed ${f.firmwareChecks} byte(s) of the edit last written.",
              style: theme.textTheme.bodySmall,
            ),
          ],
          if (refused != null) ...[
            const SizedBox(height: 6),
            Text('Refused: $refused', style: TextStyle(color: theme.colorScheme.error)),
          ],
          if (notes.isNotEmpty) ...[
            const SizedBox(height: 6),
            Text('Also changed: ${notes.join('; ')}', style: theme.textTheme.bodySmall),
          ],
          if (problems.isNotEmpty) ...[
            const SizedBox(height: 8),
            Text('What it breaks', style: theme.textTheme.titleSmall),
            for (final p in problems) Text('• $p', style: TextStyle(color: theme.colorScheme.error)),
          ],
          const SizedBox(height: 12),
          Text('Sensors', style: theme.textTheme.titleSmall),
          Wrap(
            spacing: 4,
            children: [
              // On an ExG board the ExG card below shows the ExG sensors, as its modes.
              for (final key in listedSensors(config))
                FilterChip(
                  label: Text(sensorName(key)),
                  selected: config.sensorEnabled(key),
                  onSelected: (on) => _change((c) => notes = c.setSensorEnabled(key, on)),
                ),
            ],
          ),
          // What the board does not carry, greyed, with the library's reason.
          for (final held in heldSensors(config))
            Text('${held.name}: ${held.why}', style: theme.textTheme.bodySmall?.copyWith(color: theme.disabledColor)),
          if (showsExgCard(config)) ...[
            const SizedBox(height: 12),
            _ExgCard(
              config,
              onMode: (i) => _change((c) => notes = c.setExgMode(i)),
              onChange: _change,
              onBank: _editBank,
            ),
          ],
          // Each enabled sensor's own rate against the sampling rate, as the library gives them.
          for (final row in config.rateRows)
            Text(
              rateRowText(row, config.samplingRate),
              style: theme.textTheme.bodySmall?.copyWith(color: row.covers ? null : theme.colorScheme.error),
            ),
          const SizedBox(height: 12),
          Text('Settings', style: theme.textTheme.titleSmall),
          // On an ExG board the card shows the ExG settings, so the list leaves them out.
          for (final s in listedSettings(config)) _SettingRow(config, s, onChange: _change),
          // The settings the library holds back, and why: the event channel, audio and the TCXO.
          for (final held in heldSettings(config))
            Text('${held.name}: ${held.why}', style: theme.textTheme.bodySmall?.copyWith(color: theme.disabledColor)),
        ],
      );
    },
  );
}

/// The ExG card (bindings/CAPTURE.md, "The ExG card"): Off and the board's modes, what the chips
/// hold, the gain and resolution, the rest of the ExG settings and the two chips' register banks
/// under Advanced. Every value is the edit's, so the card, the sensors and the banks agree.
class _ExgCard extends StatelessWidget {
  const _ExgCard(this.config, {required this.onMode, required this.onChange, required this.onBank});
  final Configuration config;

  /// Picks mode [index] of the board's `exgModes`, or Off for -1 (`setExgMode`).
  final void Function(int index) onMode;
  final void Function(void Function(Configuration c) edit) onChange;
  final void Function(int chip, String text) onBank;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final List<ExgChoice> choices = exgChoices(config);
    final int current = config.exgMode;
    final settings = exgSettings(config);
    final List<int> bytes = config.bytes;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(12),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('ECG/EMG (ExG)', style: theme.textTheme.titleSmall),
            const SizedBox(height: 6),
            Wrap(
              spacing: 4,
              children: [
                for (final m in choices)
                  ChoiceChip(
                    label: Text(m.label),
                    selected: m.index == current,
                    onSelected: (_) {
                      if (m.index != current) onMode(m.index);
                    },
                  ),
              ],
            ),
            const SizedBox(height: 6),
            Text(exgHolds(config), style: theme.textTheme.bodySmall),
            for (final s in settings.front) _SettingRow(config, s, onChange: onChange),
            ExpansionTile(
              key: const PageStorageKey<String>('exgAdvanced'),
              title: const Text('Advanced'),
              tilePadding: EdgeInsets.zero,
              childrenPadding: EdgeInsets.zero,
              expandedCrossAxisAlignment: CrossAxisAlignment.start,
              children: [
                for (final s in settings.advanced) _SettingRow(config, s, onChange: onChange),
                for (final chip in const [0, 1])
                  Padding(
                    padding: const EdgeInsets.symmetric(vertical: 3),
                    child: Row(
                      children: [
                        SizedBox(width: 260, child: Text('Chip ${chip + 1} registers')),
                        Expanded(
                          child: Align(
                            alignment: Alignment.centerLeft,
                            child: _TextEditor(
                              width: 320,
                              value: exgBankHex(bytes, chip),
                              onSubmit: (text) => onBank(chip, text),
                            ),
                          ),
                        ),
                      ],
                    ),
                  ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

class _SettingRow extends StatelessWidget {
  const _SettingRow(this.config, this.setting, {required this.onChange});
  final Configuration config;
  final Setting setting;
  final void Function(void Function(Configuration c) edit) onChange;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final s = setting;
    Widget editor;
    if (s.isText) {
      final value = _tryText(config, s.key);
      editor = s.readOnly != null
          ? Text(value)
          : _TextEditor(value: value, onSubmit: (text) => onChange((c) => c.setText(s.key, text)));
    } else {
      final value = _tryNumber(config, s.key);
      if (s.options.isNotEmpty) {
        final known = s.options.any((o) => o.value == value);
        editor = DropdownButton<int>(
          isDense: true,
          value: value,
          items: [
            for (final o in s.options) DropdownMenuItem(value: o.value, child: Text(plainLabel(o.label))),
            if (!known && value != null) DropdownMenuItem(value: value, child: Text('$value')),
          ],
          onChanged: s.readOnly != null ? null : (v) => v == null ? null : onChange((c) => c.set(s.key, v)),
        );
      } else {
        editor = s.readOnly != null
            ? Text('${value ?? '-'}')
            : _TextEditor(
                value: '${value ?? ''}',
                onSubmit: (text) {
                  final n = int.tryParse(text.trim());
                  if (n != null) onChange((c) => c.set(s.key, n));
                },
              );
      }
    }
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: Row(
        children: [
          SizedBox(
            width: 260,
            child: Tooltip(
              message: s.readOnly == null ? s.key : '${s.key}: read-only, ${s.readOnly}',
              child: Text(
                plainLabel(s.label),
                style: s.readOnly == null ? null : TextStyle(color: theme.disabledColor),
              ),
            ),
          ),
          Expanded(
            child: Align(alignment: Alignment.centerLeft, child: editor),
          ),
        ],
      ),
    );
  }

  static int? _tryNumber(Configuration c, String key) {
    try {
      return c.get(key);
    } catch (_) {
      return null;
    }
  }

  static String _tryText(Configuration c, String key) {
    try {
      return c.getText(key);
    } catch (_) {
      return '';
    }
  }
}

class _TextEditor extends StatefulWidget {
  const _TextEditor({required this.value, required this.onSubmit, this.width = 220});
  final String value;
  final void Function(String text) onSubmit;
  final double width;

  @override
  State<_TextEditor> createState() => _TextEditorState();
}

class _TextEditorState extends State<_TextEditor> {
  late final controller = TextEditingController(text: widget.value);
  final focus = FocusNode();

  @override
  void initState() {
    super.initState();
    focus.addListener(() {
      if (!focus.hasFocus && controller.text != widget.value) widget.onSubmit(controller.text);
    });
  }

  @override
  void didUpdateWidget(_TextEditor old) {
    super.didUpdateWidget(old);
    if (!focus.hasFocus && controller.text != widget.value) controller.text = widget.value;
  }

  @override
  void dispose() {
    controller.dispose();
    focus.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => SizedBox(
    width: widget.width,
    child: TextField(
      controller: controller,
      focusNode: focus,
      decoration: const InputDecoration(isDense: true),
      onSubmitted: widget.onSubmit,
    ),
  );
}
