// The configuration editor's ExG card and the rest of what it shows beside the library's settings
// (bindings/CAPTURE.md, "The configuration" and "The ExG card"): Off and the board's ExG modes, what
// the chips hold, the gain and resolution up front and the rest of the ExG settings under Advanced,
// the two chips' register banks as hex; the sensors and settings the library holds, with why; and
// each enabled sensor's rate against the stream's. Every value is the library's, read from and
// written to the same `Configuration` as the rest of the editor.

import 'package:shimmer_host_core/logandstream.dart';
import 'package:shimmer_host_core/shimmer_host_core.dart';

import 'configure.dart';

/// The ExG modes a unit holds but the card does not offer to pick: they show only while held.
/// Custom alone: three unipolar inputs are offered, as Consensys's ECG/EMG tile offers them.
const exgHeldOnly = {'exg_custom'};

/// The ExG settings the card shows up front; the rest are folded under Advanced.
const exgFront = ['exg_gain', 'exg_resolution'];

/// Whether a sensor is one of the ExG chips' (the card's, on an ExG board).
bool isExgSensor(String key) => key == 'ecg' || key == 'emg' || key.startsWith('exg_');

/// Whether the configuration shows the ExG card: its board has ExG (`exgModes` is not empty).
bool showsExgCard(Configuration c) => c.exgModes.isNotEmpty;

/// One choice of the card's mode: Off ([index] -1, no sensor) or one of the board's `exgModes`.
final class ExgChoice {
  const ExgChoice(this.sensor, this.label, this.index);

  /// The mode's sensor key; empty for Off.
  final String sensor;
  final String label;

  /// Its index in `exgModes`, for `setExgMode`; -1 for Off.
  final int index;
}

/// The card's choices: Off, then each of the board's modes in the library's order; custom only
/// while the chips hold it, since the card does not offer it.
List<ExgChoice> exgChoices(Configuration c) {
  final int current = c.exgMode;
  final List<ExgMode> modes = c.exgModes;
  return [
    const ExgChoice('', 'Off', -1),
    for (var i = 0; i < modes.length; i++) ExgChoice(modes[i].sensor, modes[i].label, i),
  ].where((ExgChoice m) => !exgHeldOnly.contains(m.sensor) || m.index == current).toList();
}

/// What the card says the chips hold ("The chips hold: ECG."), then each ExG mode the library holds
/// on this board with its reason.
String exgHolds(Configuration c) {
  final List<ExgMode> modes = c.exgModes;
  final int current = c.exgMode;
  final String holds = current >= 0 && current < modes.length ? modes[current].label : 'Off';
  final held = StringBuffer();
  for (final String key in c.sensors) {
    if (!isExgSensor(key) || modes.any((ExgMode m) => m.sensor == key)) continue;
    final String? why = c.sensorUnavailable(key);
    if (why != null) held.write(' ${sensorName(key)}: $why');
  }
  return 'The chips hold: $holds.$held';
}

/// The library's ExG settings for the card: the gain and resolution up front, in that order, and the
/// rest as the library lists them, for Advanced.
({List<Setting> front, List<Setting> advanced}) exgSettings(Configuration c) {
  final List<Setting> all = c.settings.where((Setting s) => s.key.startsWith('exg_')).toList();
  return (
    front: [
      for (final String key in exgFront) ...all.where((Setting s) => s.key == key),
    ],
    advanced: all.where((Setting s) => !exgFront.contains(s.key)).toList(),
  );
}

/// The settings the editor's list shows: all the library's, less the ExG ones where the card shows them.
List<Setting> listedSettings(Configuration c) {
  final bool card = showsExgCard(c);
  return c.settings.where((Setting s) => !(card && s.key.startsWith('exg_'))).toList();
}

/// The sensors the editor shows as switches: all the library's, less the ExG ones where the card
/// shows them.
List<String> listedSensors(Configuration c) {
  final bool card = showsExgCard(c);
  return c.sensors.where((String k) => !(card && isExgSensor(k))).toList();
}

/// Chip [chip]'s (0 or 1) 10 register bytes in the configuration (bytes 10-19, then 20-29), as hex:
/// "02 a0 10 40 40 2d 00 00 02 03". Empty for bytes too short to hold them.
String exgBankHex(List<int> bytes, int chip) {
  final int start = 10 + chip * 10;
  if ((chip != 0 && chip != 1) || bytes.length < start + 10) return '';
  return bytes.sublist(start, start + 10).map((int b) => b.toRadixString(16).padLeft(2, '0')).join(' ');
}

/// A bank edit refused: the text is not 10 bytes of hex, or there is nothing to edit.
final class ExgBankRefused implements Exception {
  const ExgBankRefused(this.reason);
  final String reason;

  @override
  String toString() => reason;
}

/// A bank's text as its 10 bytes: hex, with or without "0x", separated by anything that is not hex.
/// Throws [ExgBankRefused] for anything else.
List<int> parseExgBank(String text) {
  final List<String> parts = text
      .replaceAll(RegExp('0x', caseSensitive: false), '')
      .replaceAll(RegExp('[^0-9a-fA-F]'), ' ')
      .trim()
      .split(RegExp(r'\s+'))
      .where((String h) => h.isNotEmpty)
      .toList();
  if (parts.length != 10 || parts.any((String h) => h.length > 2)) {
    throw const ExgBankRefused('10 bytes of hex, such as 02 a0 10 40 40 2d 00 00 02 03');
  }
  return [for (final String h in parts) int.parse(h, radix: 16)];
}

/// Chip [chip]'s register bank set from hex: a new configuration from [c]'s bytes with those 10
/// replaced, for the device [device] (the edit's identity), with the event channel's and audio's
/// settings where the device has said it has them. [c] is left as it was; a refused edit throws.
Configuration editExgBank(
  Configuration c,
  int chip,
  String text,
  DeviceIdentity device, {
  bool? eventChannel,
  bool? audio,
}) {
  final List<int> bank = parseExgBank(text);
  final List<int> bytes = List<int>.of(c.bytes);
  final int start = 10 + chip * 10;
  if ((chip != 0 && chip != 1) || bytes.length < start + 10) {
    throw const ExgBankRefused('no ExG registers to edit');
  }
  bytes.setRange(start, start + 10, bank);
  final next = Configuration(bytes, device);
  try {
    if (eventChannel == true) next.setEventChannel(true);
    if (audio == true) next.setAudio(true);
  } catch (_) {
    next.dispose();
    rethrow;
  }
  return next;
}

/// The sensors in the layout's groups, in order (as the TypeScript app groups them), so that a
/// sensor the board lacks is still shown, held with the library's reason.
const sensorLayout = [
  'accel_ln', 'accel_wr', 'alt_accel', 'gyro', 'mag', 'alt_mag', //
  'pressure', 'battery', //
  'gsr', 'ppg', 'bridge_amp', 'resistance_amp', 'skin_temperature_probe', //
  'ecg', 'emg', 'exg_test', 'exg_respiration', 'exg_three_unipolar', 'exg_custom', //
  'ext_exp_adc_a7', 'ext_exp_adc_a6', 'ext_exp_adc_a15', //
  'int_exp_adc_a1', 'int_exp_adc_a12', 'int_exp_adc_a13', 'int_exp_adc_a14',
];

/// A sensor or setting the library holds on this configuration, with why.
typedef HeldItem = ({String key, String name, String why});

/// The sensors of the layout this configuration does not offer, each with the library's reason
/// (`sensorUnavailable`); the ExG ones left to the card where it shows.
List<HeldItem> heldSensors(Configuration c) {
  final Set<String> have = c.sensors.toSet();
  final bool card = showsExgCard(c);
  return [
    for (final String key in sensorLayout)
      if (!have.contains(key) && !(card && isExgSensor(key)))
        (key: key, name: sensorName(key), why: c.sensorUnavailable(key) ?? 'not on this device'),
  ];
}

/// The settings a form shows as held when the library says why (`settingGate`), with the names they
/// would have: the event channel's, the audio ones and the TCXO.
const gatedSettings = [
  (key: 'button_mode', name: 'Button mode'),
  (key: 'log_triggers', name: 'What else starts logging'),
  (key: 'ttl_input', name: 'Record TTL input'),
  (key: 'audio_mode', name: 'Audio recording'),
  (key: 'sound_level', name: 'Sound level'),
  (key: 'tcxo', name: 'TCXO'),
];

/// The gated settings this configuration does not offer, each with the library's reason.
List<HeldItem> heldSettings(Configuration c) {
  final Set<String> offered = c.settings.map((Setting s) => s.key).toSet();
  final out = <HeldItem>[];
  for (final g in gatedSettings) {
    if (offered.contains(g.key)) continue;
    final String? why = c.settingGate(g.key);
    if (why != null) out.add((key: g.key, name: g.name, why: why));
  }
  return out;
}

/// A rate as JavaScript prints it: 256, 51.2.
String hzText(double hz) => hz.isFinite && hz == hz.roundToDouble() ? hz.toStringAsFixed(0) : '$hz';

/// One of the library's rate rows, in words: "Gyroscope: 256 Hz, keeps up with the 51.2 Hz stream".
String rateRowText(RateRow r, double samplingRate) =>
    '${sensorName(r.sensor)}: ${hzText(r.hz)} Hz, ${r.covers ? 'keeps up with' : 'slower than'} the '
    '${hzText(samplingRate)} Hz stream';
