// The chosen device's other views (bindings/CAPTURE.md): the configuration editor, the calibration
// view, the event markers and audio, the SD card, the names, the Bluetooth module's update, and the
// factory test's report. Each is a window over the device; the library does the work.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Threading;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.LogAndStream;

namespace ShimmerCapture
{
    /// <summary>A window over one device, refreshed while it is open.</summary>
    internal abstract class DeviceWindow : Window
    {
        private readonly DispatcherTimer _timer;

        protected DeviceWindow(Device device, string title, double width, double height)
        {
            Device = device;
            Title = $"{title}: {device.Target.Name}";
            Width = width;
            Height = height;
            WindowStartupLocation = WindowStartupLocation.CenterOwner;
            _timer = new DispatcherTimer(TimeSpan.FromMilliseconds(250), DispatcherPriority.Background, (_, _) => Tick());
            Opened += (_, _) => _timer.Start();
            Closed += (_, _) => _timer.Stop();
        }

        protected Device Device { get; }

        protected virtual void Tick() { }

        /// <summary>The window's content: a body that scrolls, over a row of buttons.</summary>
        protected void Frame(Control body, params Control[] buttons)
        {
            var bar = Ui.Row(buttons);
            bar.HorizontalAlignment = HorizontalAlignment.Right;
            bar.Margin = new Thickness(0, 10, 0, 0);
            var dock = new DockPanel { Margin = new Thickness(14) };
            DockPanel.SetDock(bar, Dock.Bottom);
            dock.Children.Add(bar);
            dock.Children.Add(new ScrollViewer { Content = body });
            Content = dock;
        }

        protected async Task Act(Func<Task<string?>> action)
        {
            var problem = await action();
            if (problem != null) await Ui.Ask(this, Title ?? "", problem);
        }
    }

    // --- The configuration editor ---------------------------------------------------------------------

    internal sealed class ConfigureWindow : DeviceWindow
    {
        private readonly StackPanel _body = new StackPanel { Spacing = 10 };
        private readonly TextBlock _notes = Ui.Label("", 12, brush: Ui.Muted, wrap: true);
        private readonly TextBlock _result = Ui.Label("", 12, wrap: true);
        private readonly Button _write;
        private readonly Button _read;
        private readonly Button _save;
        private readonly Button _load;
        private Configuration? _config;
        private (int Writes, int Probes) _taken = (-1, -1);
        private bool _writing;
        private int _generation;
        private bool _advancedOpen;
        // The identity a bank edit takes the edit again with: the device's, or the board a test took it as.
        private DeviceIdentity? _identity;

        public ConfigureWindow(Device device) : base(device, "Configure", 720, 820)
        {
            _write = Ui.Button("Write", async () =>
            {
                if (_config == null) return;
                _writing = true;
                _result.Text = "Writing...";
                // An Audio Recording that keeps raw audio, where the device's own does not: asked first.
                var written = await Device.WriteConfigurationAsync(_config,
                    question => Ui.Ask(this, "Raw audio records speech", question, "Write", "Cancel"));
                _writing = false;
                if (written)
                {
                    Take();
                }
                else
                {
                    // Not written: the edit stays, as the firmware's checks left it.
                    Rebuild();
                    ShowResult();
                }
            });
            _read = Ui.Button("Read from device", () => _ = ReadFromDevice());
            _save = Ui.Button("Save .bin...", async () =>
            {
                if (_config == null) return;
                var path = await Ui.SavePath(this, Device.ConfigurationImageName());
                if (path != null) await Act(() => Task.FromResult(SaveImage(path)));
            });
            _load = Ui.Button("Load .bin...", async () =>
            {
                var path = await Ui.PickFile(this, "A configuration image");
                if (path != null) await Act(() => Task.FromResult(LoadImage(path)));
            });
            Frame(_body, _read, _save, _load, Ui.Button("Revert", Take), Ui.Button("Close", Close), _write);
            Closed += (_, _) => _config?.Dispose();
            Take();
        }

        /// <summary>
        /// Read from device: the configuration read again from the sensor, in place of the app's copy,
        /// saying which bytes differ. With an edit not written, it asks first, and reads nothing on a no.
        /// </summary>
        internal async Task ReadFromDevice()
        {
            if (_config == null || _writing) return;
            var question = Configure.UnsavedQuestion(Configure.ChangedBytes(_config.Bytes, Device.DeviceConfiguration()));
            if (question != null && !await Ui.Ask(this, "Read from device", question, "Read", "Cancel")) return;
            _writing = true;
            _result.Text = "Reading...";
            var verdict = await Device.ReadConfigurationAsync();
            _writing = false;
            // The edit is taken from what was read; one that could not be read leaves the edit as it was.
            if (verdict != null) Take();
            else _result.Text = "The configuration was not read: " + (Device.Figures().LastError ?? "see the log");
        }

        /// <summary>Save .bin: the edit's bytes as they stand. Its problem, or null.</summary>
        internal string? SaveImage(string path)
        {
            if (_config == null) return "The device's configuration is not read yet.";
            try { Device.SaveConfigurationImage(path, _config.Bytes); }
            catch (Exception e) when (e is IOException || e is UnauthorizedAccessException) { return e.Message; }
            _notes.Text = $"Saved the edit as {Path.GetFileName(path)}.";
            return null;
        }

        /// <summary>Load .bin: the file in place of the edit, written only by Write; one of another length refused. Its problem, or null.</summary>
        internal string? LoadImage(string path)
        {
            Configuration loaded;
            try { loaded = Device.LoadConfigurationImage(path); }
            catch (Exception e) when (e is InvalidOperationException || e is IOException || e is UnauthorizedAccessException)
            {
                return $"{Path.GetFileName(path)} was not loaded: {e.Message}";
            }
            _config?.Dispose();
            _config = loaded;
            _identity = null;
            _notes.Text = $"Loaded {Path.GetFileName(path)} in place of the edit. Nothing reaches the device until Write.";
            Rebuild();
            return null;
        }

        /// <summary>The device's configuration afresh: on opening, on Revert, after every write.</summary>
        private void Take()
        {
            _config?.Dispose();
            _config = Device.EditConfiguration();
            _identity = null;
            var f = Device.Figures();
            _taken = (f.ConfigurationWrites, f.Probes);
            _notes.Text = "";
            ShowResult();
            Rebuild();
        }

        /// <summary>How many bytes the firmware's checks changed of the last edit written, and how the last write ended.</summary>
        private void ShowResult()
        {
            var f = Device.Figures();
            _result.Text = string.Join(" ", new[]
            {
                f.FirmwareChecksChanged == null ? "" : $"The firmware's checks changed {f.FirmwareChecksChanged} byte(s) of the edit.",
                f.ConfigurationResult == null ? "" : $"Last write: {f.ConfigurationResult}",
                // The write's read-back against what was written, and the last Read from device.
                f.ReadBack?.Text ?? "",
                f.ConfigurationRead?.Text ?? "",
            }.Where(t => t.Length > 0));
            Ui.Tint(_result, f.ReadBack?.Tone == Tone.Error || f.ConfigurationRead?.Tone == Tone.Error ? Ui.Bad : null);
        }

        protected override void Tick()
        {
            var f = Device.Figures();
            _write.IsEnabled = _config != null && f.Ready && !_writing;
            _read.IsEnabled = _config != null && f.Ready && !_writing;
            _save.IsEnabled = _config != null;
            _load.IsEnabled = _config != null && !_writing;
            // A write from elsewhere (the sampling rate) changes the device's configuration, and what the
            // probes find decides which settings it has: take it again.
            if (!_writing && (f.ConfigurationWrites, f.Probes) != _taken) Take();
        }

        private void Rebuild()
        {
            _generation++;
            _body.Children.Clear();
            // The notes line is kept between rebuilds: out of the section it was in, to go in the new one.
            (_notes.Parent as Panel)?.Children.Remove(_notes);
            var c = _config;
            if (c == null)
            {
                _body.Children.Add(Ui.Label("The device's configuration is not read yet.", brush: Ui.Muted));
                return;
            }
            // On an ExG board the ExG card shows the ExG modes and settings in place of their checkboxes.
            var card = ExgCard.Shown(c);
            var sensors = new WrapPanel();
            foreach (var key in c.Sensors)
            {
                if (card && ExgCard.IsExgSensor(key)) continue;
                var box = new CheckBox { Content = Configure.SensorName(key), IsChecked = c.SensorEnabled(key), Margin = new Thickness(0, 0, 14, 0), MinWidth = 210 };
                box.IsCheckedChanged += (_, _) => Change(() =>
                {
                    var notes = c.SetSensorEnabled(key, box.IsChecked == true);
                    return notes.Count == 0 ? "" : "Also changed: " + string.Join("; ", notes);
                });
                sensors.Children.Add(box);
            }
            // What the board does not carry, held with the library's reason.
            foreach (var held in Configure.HeldSensors(c))
            {
                var box = new CheckBox { Content = held.Name, IsChecked = false, IsEnabled = false, Foreground = Ui.Muted, Margin = new Thickness(0, 0, 14, 0), MinWidth = 210, Tag = "held:" + held.Key };
                ToolTip.SetTip(box, held.Why);
                sensors.Children.Add(box);
            }
            _body.Children.Add(Ui.Section("Sensors", sensors, _notes));
            if (card) _body.Children.Add(ExgSection(c));

            var problems = c.Problems;
            if (problems.Count > 0) _body.Children.Add(Ui.Label("As it stands: " + string.Join("; ", problems), 12, brush: Ui.Warn, wrap: true));
            // Each enabled sensor's own rate against the sampling rate; whether a slower one is a fault is in the problems.
            var rates = c.RateRows;
            if (rates.Count > 0)
            {
                var hz = c.SamplingRate;
                _body.Children.Add(Ui.Column(2, rates.Select(r => (Control)Ui.Label(Configure.RateText(r, hz), 12, brush: r.Covers ? Ui.Muted : Ui.Warn, wrap: true)).ToArray()));
            }

            // The settings: on an ExG board the card has the ExG ones. Then those the library holds back, and why.
            var section = Ui.Section("Settings", SettingsGrid(c, c.Settings.Where(s => !ExgCard.OnCard(c, s.Key))));
            var heldSettings = Configure.HeldSettings(c);
            if (heldSettings.Count > 0)
                ((Panel)section.Child!).Children.Add(Ui.Column(2, heldSettings.Select(h => (Control)Ui.Label($"{h.Name}: {h.Why}", 12, brush: Ui.Muted, wrap: true)).ToArray()));
            _body.Children.Add(section);
            _body.Children.Add(Ui.Label($"This edit changes {Configure.ChangedBytes(c.Bytes, Device.DeviceConfiguration())} byte(s) of the device's configuration. " +
                "Nothing reaches the device until Write, which first makes the firmware's own checks on the edit (what the device would correct), " +
                "then writes the ExG registers if they changed, then the configuration, read back and compared with what was written. It asks before writing an Audio Recording that keeps raw audio, " +
                "which records speech. The device refuses a write while it is logging.", 11, brush: Ui.Muted, wrap: true));
            _body.Children.Add(_result);
        }

        /// <summary>Settings as a grid of labels and their editors.</summary>
        private Grid SettingsGrid(Configuration c, IEnumerable<Setting> settings)
        {
            var grid = new Grid { ColumnDefinitions = new ColumnDefinitions("260,*"), Margin = new Thickness(0, 4) };
            var row = 0;
            foreach (var s in settings)
            {
                grid.RowDefinitions.Add(new RowDefinition(GridLength.Auto));
                var label = Ui.Label(Configure.PlainLabel(s.Label), 12, wrap: true);
                Grid.SetRow(label, row);
                grid.Children.Add(label);
                var editor = Editor(c, s);
                editor.Margin = new Thickness(0, 3);
                // Its name, for the UI tests: a choice keeps its options in its Tag.
                editor.Name = "setting:" + s.Key;
                Grid.SetRow(editor, row);
                Grid.SetColumn(editor, 1);
                grid.Children.Add(editor);
                row++;
            }
            return grid;
        }

        /// <summary>
        /// The ExG card (bindings/CAPTURE.md, "The ExG card"): Off and the board's modes, what the chips
        /// hold, the gain and resolution, the rest of the library's ExG settings folded, and the two
        /// chips' register banks. Every value is the edit's, so the card, the sensors and the banks agree.
        /// </summary>
        private Border ExgSection(Configuration c)
        {
            var current = c.ExgMode;
            var modes = new WrapPanel();
            foreach (var m in ExgCard.Choices(c))
            {
                var radio = new RadioButton { Content = m.Label, GroupName = "exgMode", IsChecked = m.At == current, Margin = new Thickness(0, 0, 14, 0), Tag = "exg-mode:" + m.Sensor };
                radio.IsCheckedChanged += (_, _) =>
                {
                    if (radio.IsChecked != true || c.ExgMode == m.At) return;
                    Change(() =>
                    {
                        var notes = c.SetExgMode(m.At);
                        return notes.Count == 0 ? "" : "Also changed: " + string.Join("; ", notes);
                    });
                };
                modes.Children.Add(radio);
            }
            var holds = Ui.Label(ExgCard.Holds(c), 12, brush: Ui.Muted, wrap: true);
            holds.Tag = "exg-holds:" + ExgCard.HoldsSensor(c);

            var banks = new Grid { ColumnDefinitions = new ColumnDefinitions("260,*"), RowDefinitions = new RowDefinitions("Auto,Auto"), Margin = new Thickness(0, 4) };
            for (var chip = 0; chip < 2; chip++)
            {
                var label = Ui.Label($"Chip {chip + 1} registers (bytes {10 + chip * 10}-{19 + chip * 10})", 12);
                Grid.SetRow(label, chip);
                banks.Children.Add(label);
                var box = BankEditor(c, chip);
                Grid.SetRow(box, chip);
                Grid.SetColumn(box, 1);
                banks.Children.Add(box);
            }
            var advanced = new Expander
            {
                Header = "Advanced",
                IsExpanded = _advancedOpen,
                HorizontalAlignment = HorizontalAlignment.Stretch,
                Content = Ui.Column(6, SettingsGrid(c, ExgCard.AdvancedSettings(c)), banks),
            };
            advanced.Expanded += (_, _) => _advancedOpen = true;
            advanced.Collapsed += (_, _) => _advancedOpen = false;
            return Ui.Section("ECG/EMG (ExG)", modes, holds, SettingsGrid(c, ExgCard.FrontSettings(c)), advanced);
        }

        /// <summary>One chip's 10 register bytes as hex, editable: an edit sets them in the edit itself.</summary>
        private TextBox BankEditor(Configuration c, int chip)
        {
            var shown = ExgCard.BankHex(c.Bytes, chip);
            var box = new TextBox { Text = shown, FontFamily = Ui.Mono, MinWidth = 260, HorizontalAlignment = HorizontalAlignment.Left, Tag = $"exg-bank:{chip + 1}" };
            var generation = _generation;
            void Apply()
            {
                // A box the last rebuild took away (it loses its focus on the way out) changes nothing.
                if (generation != _generation || (box.Text ?? "") == shown) return;
                var text = box.Text ?? "";
                Change(() =>
                {
                    if (_config == null) return "Refused: no configuration to edit";
                    try { ExgCard.SetBank(_config, chip, text); }
                    catch (ArgumentException) { return $"Refused: chip {chip + 1}'s registers take {ExgCard.BankFormat}"; }
                    return "";
                });
            }
            box.LostFocus += (_, _) => Apply();
            box.KeyDown += (_, e) => { if (e.Key == Key.Enter) Apply(); };
            return box;
        }

        /// <summary>
        /// For the UI tests: the edit taken as an SR47 (ECG/EMG/Resp) board's, which the recorded sensor
        /// is not, so the ExG card shows. Nothing is written.
        /// </summary>
        internal bool UseExgBoardForTest()
        {
            var id = Device.Identity();
            if (_config == null || id == null) return false;
            _identity = id with { ExpansionBoardId = 47, ExpansionBoardRevision = 8, ExpansionBoardSpecial = 1 };
            var f = Device.Figures();
            var next = new Configuration(_config.Bytes, _identity);
            if (f.EventChannel == true) next.SetEventChannel(true);
            if (f.Audio == true) next.SetAudio(true);
            _config.Dispose();
            _config = next;
            Rebuild();
            return true;
        }

        private Control Editor(Configuration c, Setting s)
        {
            if (s.ReadOnly != null)
                return Ui.Label((s.IsText ? c.GetText(s.Key) : Value(c, s)) + $"  ({s.ReadOnly})", 12, brush: Ui.Muted, wrap: true);
            if (s.IsText)
            {
                var box = new TextBox { Text = c.GetText(s.Key), MinWidth = 220, HorizontalAlignment = HorizontalAlignment.Left };
                void Apply() { if (box.Text != c.GetText(s.Key)) Change(() => { c.SetText(s.Key, box.Text ?? ""); return ""; }); }
                box.LostFocus += (_, _) => Apply();
                box.KeyDown += (_, e) => { if (e.Key == Key.Enter) Apply(); };
                return box;
            }
            var value = c.Get(s.Key);
            if (s.Options.Count > 0)
            {
                var options = s.Options.ToList();
                if (options.All(o => o.Value != value)) options.Add(new SettingOption(value, $"{value} (not an option)"));
                var combo = Ui.Choice(options, o => o.Label, options.FindIndex(o => o.Value == value));
                combo.HorizontalAlignment = HorizontalAlignment.Left;
                combo.SelectionChanged += (_, _) =>
                {
                    var chosen = Ui.Chosen<SettingOption>(combo);
                    if (chosen.Value != c.Get(s.Key)) Change(() => { c.Set(s.Key, chosen.Value); return ""; });
                };
                return combo;
            }
            var number = new TextBox { Text = value.ToString(CultureInfo.InvariantCulture), MinWidth = 120, HorizontalAlignment = HorizontalAlignment.Left };
            void ApplyNumber()
            {
                if (long.TryParse(number.Text, NumberStyles.Integer, CultureInfo.InvariantCulture, out var v) && v != c.Get(s.Key))
                    Change(() => { c.Set(s.Key, v); return ""; });
            }
            number.LostFocus += (_, _) => ApplyNumber();
            number.KeyDown += (_, e) => { if (e.Key == Key.Enter) ApplyNumber(); };
            return number;
        }

        private static string Value(Configuration c, Setting s)
        {
            var v = c.Get(s.Key);
            return s.Options.FirstOrDefault(o => o.Value == v)?.Label ?? v.ToString(CultureInfo.InvariantCulture);
        }

        /// <summary>One change: what else it did, or why it was refused; then the settings afresh, as a change can change them.</summary>
        private void Change(Func<string> change)
        {
            string notes;
            try { notes = change(); }
            catch (ShimmerRefusedException e) { notes = "Refused: " + e.Message; }
            Dispatcher.UIThread.Post(() =>
            {
                Rebuild();
                _notes.Text = notes;
            });
        }
    }

    // --- The calibration view ---------------------------------------------------------------------------

    internal sealed class CalibrationWindow : DeviceWindow
    {
        private readonly ComboBox _sensor = new ComboBox { MinWidth = 220 };
        private readonly ComboBox _range = new ComboBox { MinWidth = 220 };
        private readonly TextBox[] _fields = Enumerable.Range(0, 15).Select(_ => new TextBox { Width = 110, FontFamily = Ui.Mono }).ToArray();
        private readonly TextBlock _about = Ui.Label("", 12, brush: Ui.Muted, wrap: true);
        private readonly TextBlock _warning = Ui.Label("", 12, brush: Ui.Warn, wrap: true);
        private readonly TextBlock _result = Ui.Label("", 12, wrap: true);
        private readonly Button _write;
        private IReadOnlyList<Calibration> _calibrations = Array.Empty<Calibration>();
        private List<string> _sensors = new List<string>();
        private List<Calibration> _ranges = new List<Calibration>();
        private int _writes;
        private bool _writing;

        public CalibrationWindow(Device device) : base(device, "Calibration", 620, 560)
        {
            _write = Ui.Button("Write", async () =>
            {
                var c = Chosen;
                var values = Values();
                if (c == null || values == null) { _result.Text = "Every value must be a number."; return; }
                _writing = true;
                _result.Text = "Writing...";
                await Device.WriteCalibrationAsync(c, new CalibrationValues(values.Take(3).ToArray(), values.Skip(3).Take(3).ToArray(), values.Skip(6).ToArray()));
                _writing = false;
                _result.Text = Device.Figures().ConfigurationResult ?? "";
                Take();
            });
            _sensor.SelectionChanged += (_, _) => ShowRanges();
            _range.SelectionChanged += (_, _) => ShowValues();

            var fields = new Grid { ColumnDefinitions = new ColumnDefinitions("110,Auto,Auto,Auto"), RowDefinitions = new RowDefinitions("Auto,Auto,Auto,Auto,Auto") };
            string[] rows = { "Offset", "Sensitivity", "Alignment", "", "" };
            for (var r = 0; r < 5; r++)
            {
                var label = Ui.Label(rows[r], 12);
                Grid.SetRow(label, r);
                fields.Children.Add(label);
                for (var c = 0; c < 3; c++)
                {
                    var box = _fields[r * 3 + c];
                    box.Margin = new Thickness(0, 2, 6, 2);
                    Grid.SetRow(box, r);
                    Grid.SetColumn(box, c + 1);
                    fields.Children.Add(box);
                }
            }
            var body = Ui.Column(10,
                _warning, Ui.Row(Ui.Label("Sensor"), _sensor), Ui.Row(Ui.Label("Range"), _range), fields, _about,
                Ui.Label("An offset per axis (raw counts), a sensitivity per axis (counts per unit) and the alignment, row by row. Write rounds them to " +
                    "what the device stores, as the Java driver does. The device rebuilds its calibrations from its configuration when one is written, " +
                    "so write a calibration after a configuration, not before. The device refuses a write while it is logging.", 11, brush: Ui.Muted, wrap: true),
                _result);
            Frame(body,
                Ui.Button("Put the defaults in", () => { if (Chosen != null) Fill(Chosen.Defaults.Values); }),
                Ui.Button("Revert", ShowValues), Ui.Button("Close", Close), _write);
            Take();
        }

        private Calibration? Chosen => _range.SelectedIndex >= 0 && _range.SelectedIndex < _ranges.Count ? _ranges[_range.SelectedIndex] : null;

        /// <summary>The calibrations afresh, keeping the sensor and range chosen.</summary>
        private void Take()
        {
            var sensor = _sensor.SelectedIndex >= 0 && _sensor.SelectedIndex < _sensors.Count ? _sensors[_sensor.SelectedIndex] : null;
            var range = Chosen?.Range;
            _calibrations = Device.Calibrations();
            // The library's warning of a pre-2025 default calibration: the values are shown and used as stored.
            var stale = Configure.StaleWarning(Device.CalibrationWarnings());
            _warning.Text = stale?.Message ?? "";
            _warning.IsVisible = stale != null;
            _writes = Device.Figures().ConfigurationWrites;
            _sensors = _calibrations.Select(c => c.Sensor).Distinct().ToList();
            _sensor.ItemsSource = _sensors.Select(Configure.SensorName).ToList();
            _sensor.SelectedIndex = Math.Max(0, sensor == null ? 0 : _sensors.IndexOf(sensor));
            if (range != null) _range.SelectedIndex = Math.Max(0, _ranges.FindIndex(c => c.Range == range));
            if (_calibrations.Count == 0) _about.Text = "The device's calibrations are not read yet.";
        }

        private void ShowRanges()
        {
            if (_sensor.SelectedIndex < 0 || _sensor.SelectedIndex >= _sensors.Count) return;
            var sensor = _sensors[_sensor.SelectedIndex];
            _ranges = _calibrations.Where(c => c.Sensor == sensor).ToList();
            long? inUse = null;
            if (Configure.RangeSettings.TryGetValue(sensor, out var setting))
            {
                using var config = Device.EditConfiguration();
                try { inUse = config?.Get(setting); } catch (ShimmerRefusedException) { }
            }
            _range.ItemsSource = _ranges.Select(c => c.RangeLabel + (c.Range == inUse ? "  (in use)" : "")).ToList();
            _range.SelectedIndex = Math.Max(0, _ranges.FindIndex(c => c.Range == inUse));
        }

        private void ShowValues()
        {
            var c = Chosen;
            if (c == null) return;
            Fill(c.InForce.Values);
            _about.Text = c.Own
                ? $"The device's own, from {Configure.CalibrationSourceText(c.Source)}" + (c.CalibratedAtMs > 0 ? $", calibrated {DateTimeOffset.FromUnixTimeMilliseconds((long)c.CalibratedAtMs).ToLocalTime():yyyy-MM-dd HH:mm}" : "")
                : "The defaults: the device was never calibrated at this range" + (c.Source == CalibrationSource.None ? "" : $" (in part, from {Configure.CalibrationSourceText(c.Source)})");
        }

        private void Fill(double[] values)
        {
            for (var i = 0; i < 15; i++) _fields[i].Text = values[i].ToString("R", CultureInfo.InvariantCulture);
        }

        private double[]? Values()
        {
            var values = new double[15];
            for (var i = 0; i < 15; i++)
                if (!double.TryParse(_fields[i].Text, NumberStyles.Float, CultureInfo.InvariantCulture, out values[i])) return null;
            return values;
        }

        protected override void Tick()
        {
            var f = Device.Figures();
            _write.IsEnabled = Chosen != null && f.Ready && !_writing;
            if (!_writing && f.ConfigurationWrites != _writes) Take();
        }
    }

    // --- Event markers and audio recording ----------------------------------------------------------------

    internal sealed class MarkersWindow : DeviceWindow
    {
        private readonly CaptureModel _model;
        private readonly TextBlock _has = Ui.Label("", 13, wrap: true);
        private readonly TextBlock _stream = Ui.Label("", 12, wrap: true);
        private readonly TextBlock _count = Ui.Label("", 12, brush: Ui.Muted);
        private readonly ListBox _list = new ListBox { FontFamily = Ui.Mono, FontSize = 11, Height = 240 };
        private readonly TextBlock _eventStatus = Ui.Label("", 12, wrap: true);
        private readonly TextBlock _audioStatus = Ui.Label("", 12, wrap: true);
        private readonly Button _on;
        private readonly Button _off;
        private readonly Button _readEvents;
        private readonly Button _readAudio;
        private readonly Button _save;
        private readonly TextBlock _opened = Ui.Label("No file opened.", 11, brush: Ui.Muted, wrap: true);
        private string _shown = "";

        public MarkersWindow(CaptureModel model, Device device) : base(device, "Event markers and audio", 660, 900)
        {
            _model = model;
            _opened.FontFamily = Ui.Mono;
            _on = Ui.Button("Event markers on", () => _ = Device.SetEventStreamAsync(true));
            _off = Ui.Button("Event markers off", () => _ = Device.SetEventStreamAsync(false));
            _readEvents = Ui.Button("Read event status", () => _ = Device.ReadEventStatusAsync());
            _readAudio = Ui.Button("Read audio status", () => _ = Device.ReadAudioStatusAsync());
            // Every record since the list was last emptied, where a recording is saved.
            _save = Ui.Button("Save as CSV", async () =>
            {
                try { Device.SaveMarkers(_model.RecordingFolder); }
                catch (Exception e) { await Ui.Ask(this, "Event markers", e.Message); }
            });
            var open = Ui.Button("Open a file...", async () =>
            {
                var path = await Ui.PickFile(this, "An event file, a WAV or a fingerprint file (.AFP)");
                if (path != null) Device.OpenFile(path);
            });
            // The list's columns, over it: as a marker's line is laid out.
            var columns = Ui.Label($"{"seq",5}  {"seconds",14}    what", 11, brush: Ui.Muted);
            columns.FontFamily = Ui.Mono;
            var body = Ui.Column(10, _has,
                Ui.Label("A Shimmer3R on LogAndStream v1.01.026 or later records the user button's presses and the TTL input's edges, each with its own time, " +
                    "and its microphone, beside its data while it logs to its SD card. Their settings are in Configure..., where the device has them: " +
                    "Button Mode, What Else Starts Logging and Record TTL Input; Audio Recording and Sound Level.", 11, brush: Ui.Muted, wrap: true),
                Ui.Section("Event markers", Ui.Wrap(_on, _off), _stream,
                    Ui.Row(_count, Ui.Button("Clear", Device.ClearMarkers), _save),
                    columns, _list,
                    Ui.Label("On, the device sends every button and TTL record on this connection, in any state, until they are turned off or the link drops: " +
                        "the inputs' state first. The time is the device's clock's. A gap in the sequence numbers is records the link lost.", 11, brush: Ui.Muted, wrap: true)),
                Ui.Section("Event status", Ui.Wrap(_readEvents), _eventStatus),
                Ui.Section("Audio status", Ui.Wrap(_readAudio), _audioStatus),
                Ui.Section("A file from this computer", Ui.Wrap(open), _opened,
                    Ui.Label("One copied off the card or downloaded with its session: an event file (events/<trial>/<session>/<NNN>), whose records replace the list " +
                        "until a live record arrives; a WAV (.WAV) or a fingerprint file (.AFP), whose header is shown. Each is read by the library.", 11, brush: Ui.Muted, wrap: true)));
            Frame(body, Ui.Button("Close", Close));
        }

        protected override void Tick()
        {
            var f = Device.Figures();
            // The markers on and off, and each status, only where its probe said yes.
            _on.IsEnabled = f.Ready && f.EventChannel == true;
            _off.IsEnabled = f.Ready && f.EventChannel == true;
            _readEvents.IsEnabled = f.Ready && f.EventChannel == true;
            _readAudio.IsEnabled = f.Ready && f.Audio == true;
            _has.Text = $"The firmware has the event markers: {Text.Asked(f.EventChannel)}. It records audio: {Text.Asked(f.Audio)}.";
            _stream.Text = (f.EventStream == null ? "Not turned on." : f.EventStream.Value ? "On." : "Off.") +
                (f.EventStreamResult == null ? "" : $" {f.EventStreamResult}");
            var file = Device.MarkersFile();
            _count.Text = file == null ? $"{f.Markers} listed, the newest first; {f.MarkersLost} lost on the link" : $"{f.Markers} listed from the event file {file}, the newest first";
            _save.IsEnabled = f.Markers > 0;
            var opened = Device.Opened();
            if (opened != null) _opened.Text = string.Join("\n", opened.Summary());
            _eventStatus.Text = f.EventStatus ?? (f.EventChannel == true ? "Not read." : "The firmware has not said it has the event markers.");
            _audioStatus.Text = f.AudioStatus ?? (f.Audio == true ? "Not read." : "The firmware has not said it records audio.");
            var markers = Device.Markers();
            var shown = file + "|" + (markers.Count == 0 ? "" : $"{markers.Count}:{markers[0].Sequence}:{markers[0].Seconds}");
            if (shown == _shown) return;
            _shown = shown;
            _list.ItemsSource = markers.Select(m => m.Line).ToList();
        }
    }

    // --- The SD card ------------------------------------------------------------------------------------

    internal sealed class SdCardWindow : DeviceWindow
    {
        private readonly CaptureModel _model;
        private readonly SdCard _card;
        private readonly TextBlock _free = Ui.Label("", 12, brush: Ui.Muted);
        private readonly StackPanel _path = Ui.Row();
        private readonly StackPanel _entries = new StackPanel { Spacing = 2 };
        private readonly TextBlock _progress = Ui.Label("", 12, wrap: true);
        private readonly CheckBox _consensys = new CheckBox { Content = "Consensys backup layout", IsChecked = true };
        private readonly List<(Control Control, Func<bool> Enabled)> _buttons = new List<(Control, Func<bool>)>();
        private string _shown = "";

        public SdCardWindow(CaptureModel model, Device device) : base(device, "SD card", 940, 640)
        {
            _model = model;
            _card = model.SdCardFor(device);
            _consensys.IsChecked = _card.Consensys;
            _consensys.IsCheckedChanged += (_, _) => _card.Consensys = _consensys.IsChecked == true;
            Button Do(string text, Func<bool> enabled, Func<Task<string?>> action)
            {
                var b = Ui.Button(text, () => _ = Act(action));
                _buttons.Add((b, enabled));
                return b;
            }
            var abort = Ui.Button("Abort", _card.Abort);
            _buttons.Add((abort, () => _card.Progress != null));
            var body = Ui.Column(8,
                Ui.Row(Do("Read the card", () => !_card.Busy && Device.Ready, _card.OpenAsync), _free),
                _path, new Border { Child = _entries, MinHeight = 200 }, _progress,
                Ui.Label($"Downloads go to {Folder}. LogAndStream v1.01.011 or later on a Shimmer3R, and not while streaming, logging or docked; " +
                    "a file is verified once it is whole and the library reads it as a logged file. The files written beside a data file (events/, audio/) go with it " +
                    "without Consensys backup layout, each verified by its kind's reader; with it, they stay on the card.", 11, brush: Ui.Muted, wrap: true));
            Frame(body,
                Enabled(_consensys, () => !_card.Busy),
                Do("Download selected", () => !_card.Busy && _card.Selected.Count > 0, () => _card.DownloadAsync(Folder)),
                Do("Resume", () => !_card.Busy && _card.Resumable, _card.ResumeAsync),
                abort,
                Do("Delete verified from the card", () => !_card.Busy && (_card.Run?.Verified.Count ?? 0) > 0, async () =>
                {
                    var n = _card.Run?.Verified.Count ?? 0;
                    if (!await Ui.Ask(this, "Delete from the card", $"Delete the {n} verified file(s) from the card, and the folders they leave empty? They are in {Folder}.", "Delete", "Cancel"))
                        return null;
                    return await _card.DeleteVerifiedAsync();
                }),
                Ui.Button("Close", Close));
        }

        private string Folder => Path.Combine(_model.RecordingFolder, "SD card");

        private T Enabled<T>(T c, Func<bool> enabled) where T : Control
        {
            _buttons.Add((c, enabled));
            return c;
        }

        protected override void Tick()
        {
            foreach (var (c, enabled) in _buttons) c.IsEnabled = enabled();
            var free = _card.Free;
            _free.Text = free == null ? "" : $"{Text.Bytes((long)free[0] * 1024)} free of {Text.Bytes((long)free[1] * 1024)}";
            var p = _card.Progress;
            var r = _card.Run;
            _progress.Text = p != null
                ? $"File {p.Index + 1} of {p.Count}: {p.Path}, {Text.Bytes(p.Done)} of {Text.Bytes(p.Total)}, {Text.Bytes((long)p.BytesPerSecond)}/s" +
                  (double.IsNaN(p.SecondsLeft) ? "" : $", {p.SecondsLeft:0} s left")
                : r == null ? "" : r.Summary;
            var shown = _card.At + "|" + string.Join(",", _card.Entries.Select(e => e.Name)) + "|" + string.Join(",", _card.Selected) + "|" + string.Join(",", r?.Verified ?? new List<string>()) + _card.Busy;
            if (shown == _shown) return;
            _shown = shown;
            ShowFolder();
        }

        private void ShowFolder()
        {
            _path.Children.Clear();
            _path.Children.Add(Link("card", "/"));
            if (_card.At != "/")
            {
                var parts = _card.At.Split('/');
                for (var i = 0; i < parts.Length; i++)
                {
                    _path.Children.Add(Ui.Label("/", brush: Ui.Muted));
                    _path.Children.Add(Link(parts[i], string.Join("/", parts.Take(i + 1))));
                }
            }
            _entries.Children.Clear();
            if (_card.Free != null && _card.Entries.Count == 0) _entries.Children.Add(Ui.Label("This folder is empty.", brush: Ui.Muted));
            foreach (var e in _card.Entries)
            {
                var path = SdCard.Child(_card.At, e.Name);
                var tick = new CheckBox { IsChecked = _card.Selected.Contains(path), IsEnabled = !e.NameTruncated && !_card.Busy, Margin = new Thickness(0, 0, 4, 0) };
                tick.IsCheckedChanged += (_, _) => { if (tick.IsChecked == true) _card.Selected.Add(path); else _card.Selected.Remove(path); };
                Control name = e.Directory && !e.NameTruncated ? Link(e.Name + "/", path) : Ui.Label(e.Name + (e.NameTruncated ? " (cut at 64 characters)" : ""));
                name.Width = 340;
                var when = e.ModifiedMs > 0 ? DateTimeOffset.FromUnixTimeMilliseconds(e.ModifiedMs).ToLocalTime().ToString("yyyy-MM-dd HH:mm:ss", CultureInfo.InvariantCulture) : "";
                var verified = _card.Run?.Verified.Contains(path) == true ? Ui.Label("verified", 11, brush: Ui.Good) : Ui.Label("");
                _entries.Children.Add(Ui.Row(tick, name, new TextBlock { Text = e.Directory ? "" : Text.Bytes(e.Size), Width = 90, VerticalAlignment = VerticalAlignment.Center },
                    Ui.Label(when, 12, brush: Ui.Muted), verified));
            }
        }

        private Button Link(string text, string path)
        {
            var b = Ui.Button(text, () => _ = Act(() => _card.OpenFolderAsync(path)));
            b.Padding = new Thickness(4, 1);
            b.Background = Brushes.Transparent;
            b.IsEnabled = !_card.Busy;
            return b;
        }
    }

    // --- The names --------------------------------------------------------------------------------------

    internal sealed class NamesWindow : DeviceWindow
    {
        private static readonly string[] Labels = { "Bluetooth Classic", "BLE", "USB product", "USB manufacturer" };
        private readonly NamesCard _card;
        private readonly TextBox[] _fields = NamesCard.Fields.Select(_ => new TextBox { Width = 260 }).ToArray();
        private readonly TextBlock[] _checks = NamesCard.Fields.Select(_ => Ui.Label("", 11, brush: Ui.Muted)).ToArray();
        private readonly TextBlock _state = Ui.Label("", 12, wrap: true);
        private readonly TextBlock _writtenBy = Ui.Label("", 12, brush: Ui.Muted, wrap: true);
        private readonly TextBlock _result = Ui.Label("", 12, wrap: true);
        private readonly Button _write;
        private readonly Button[] _others;

        public NamesWindow(Device device) : base(device, "Names", 600, 520)
        {
            _card = new NamesCard(device);
            var rows = new StackPanel { Spacing = 8 };
            for (var i = 0; i < _fields.Length; i++)
            {
                var index = i;
                _fields[i].TextChanged += (_, _) => Typed();
                rows.Children.Add(Ui.Column(2, Ui.Row(new TextBlock { Text = Labels[i], Width = 140, VerticalAlignment = VerticalAlignment.Center }, _fields[i]), _checks[index]));
            }
            _write = Ui.Button("Write", () => _ = Act(_card.WriteAsync));
            _others = new[]
            {
                Ui.Button("Read", () => _ = Act(_card.ReadAsync)),
                Ui.Button("Restore the stock names", () => _ = Act(_card.RestoreStockAsync)),
                Ui.Button("Reboot on disconnect", () => _ = Act(_card.ArmRebootAsync)),
            };
            var body = Ui.Column(10, _state, _writtenBy, rows, _result,
                Ui.Label("The names the device advertises over Bluetooth Classic and BLE and presents over USB. It takes new names at its next Bluetooth start: " +
                    "arm the reboot on disconnect to have it restart when the link drops. The device refuses a write while it is logging.", 11, brush: Ui.Muted, wrap: true));
            Frame(body, _others[0], _others[1], _others[2], Ui.Button("Close", Close), _write);
            Opened += (_, _) => _ = Act(_card.ReadAsync);
        }

        private bool _filling;

        private void Typed()
        {
            if (_filling) return;
            _card.Typed = new Names(_fields[0].Text ?? "", _fields[1].Text ?? "", _fields[2].Text ?? "", _fields[3].Text ?? "");
        }

        protected override void Tick()
        {
            var ready = Device.Ready;
            _write.IsEnabled = ready && !_card.Busy && _card.Writable;
            foreach (var b in _others) b.IsEnabled = ready && !_card.Busy;
            var typed = _card.Typed;
            if (!_fields[0].IsFocused && !_fields[1].IsFocused && !_fields[2].IsFocused && !_fields[3].IsFocused)
            {
                _filling = true;
                for (var i = 0; i < 4; i++) if (_fields[i].Text != typed[NamesCard.Fields[i]]) _fields[i].Text = typed[NamesCard.Fields[i]];
                _filling = false;
            }
            for (var i = 0; i < 4; i++)
            {
                var (limit, problem, preview) = _card.Check(NamesCard.Fields[i]);
                _checks[i].Text = $"up to {limit} · " + (problem ?? $"shows as {preview}");
                Ui.Tint(_checks[i], problem == null ? Ui.Muted : Ui.Bad);
            }
            var record = _card.Record;
            _state.Text = _card.Busy ? "Working..." : record == null ? "Not read yet." :
                _card.Stock ? "The stock names." : record.Valid ? "The device's own names." : "Not valid: the device uses its stock names.";
            // The platform that wrote the record, once one is read, valid or not.
            _writtenBy.Text = _card.WrittenBy ?? "";
            _writtenBy.IsVisible = _card.WrittenBy != null;
            _result.Text = _card.Result == null ? "" : _card.Result.Value.Message;
            Ui.Tint(_result, _card.Result?.Complete == false ? Ui.Warn : null);
        }
    }

    // --- The Bluetooth module's update --------------------------------------------------------------------

    internal sealed class ModuleWindow : DeviceWindow
    {
        private readonly TextBlock _module = Ui.Label("", 12, wrap: true);
        private readonly TextBlock _file = Ui.Label("No image chosen.", 12, brush: Ui.Muted, wrap: true);
        private readonly TextBlock _progress = Ui.Label("", 12, wrap: true);
        private readonly Button _update;
        private readonly Button _cancel;
        private readonly Button _choose;
        private ModuleImage? _image;

        public ModuleWindow(Device device) : base(device, "Bluetooth module", 560, 380)
        {
            _choose = Ui.Button("Choose the image...", async () =>
            {
                var path = await Ui.PickFile(this, "The IF820 image");
                try { Choose(path == null ? null : ModuleImage.Read(path)); }
                catch (Exception e) when (e is IOException || e is UnauthorizedAccessException) { await Ui.Ask(this, "Bluetooth module", e.Message); }
            });
            _update = Ui.Button("Update", async () =>
            {
                var image = _image;
                if (image == null) return;
                if (!await Ui.Ask(this, "Update the Bluetooth module", $"Update {Device.Target.Name}'s Bluetooth module with {image.Name}? " +
                        "Once the module has taken it, it restarts, which ends the session: connect again to read its new version.", "Update", "Cancel"))
                    return;
                try { await Device.UpdateModuleAsync(image.Bytes); }
                catch (Exception e) { await Ui.Ask(this, "Bluetooth module", e.Message); }
            });
            _cancel = Ui.Button("Cancel the update", Device.CancelModuleUpdate);
            var body = Ui.Column(10, _module, Ui.Row(_choose, _file), _progress,
                Ui.Label("A Shimmer3R on LogAndStream v1.01.022 or later, over BLE, with an image you choose: nothing is bundled. Cancel stops it before the image " +
                    "is verified, and the module keeps its firmware; after that it runs to its end.", 11, brush: Ui.Muted, wrap: true));
            Frame(body, _cancel, Ui.Button("Close", Close), _update);
        }

        /// <summary>Takes the image chosen, or none: its name, its size and its CRC-32 beside the button, and its bytes for the update.</summary>
        internal void Choose(ModuleImage? image)
        {
            _image = image;
            _file.Text = image == null ? "No image chosen." : image.Line;
        }

        protected override void Tick()
        {
            var f = Device.Figures();
            var blocked = f.UpdatingModule ? null : Device.ModuleUpdateBlocked();
            _module.Text = $"Module: {f.BluetoothModuleLabel ?? "not read (Read Bluetooth module)"}" + (blocked == null ? "" : $"\nNot now: {blocked}");
            _update.IsEnabled = _image != null && !f.UpdatingModule && blocked == null;
            _choose.IsEnabled = !f.UpdatingModule;
            _cancel.IsEnabled = f.UpdatingModule;
            var r = f.ModuleResult;
            _progress.Text = f.UpdatingModule
                ? $"{Text.Bytes(f.ModuleSent)} of {Text.Bytes(f.ModuleTotal)} taken · {f.ModuleStatus}"
                : r == null ? "" : (r.Complete ? "Taken: " : r.Cancelled ? "Cancelled: " : "Not updated: ") + r.Message +
                  $" ({Text.Bytes(r.Bytes)}, CRC-32 0x{r.Crc32:X8}, {r.Chunk}-byte writes, {r.DurationMs / 1000.0:0.0} s)";
        }
    }

    // --- The factory test's report ------------------------------------------------------------------------

    internal sealed class ReportWindow : DeviceWindow
    {
        public ReportWindow(Device device) : base(device, "Factory test", 760, 640)
        {
            var f = device.Figures();
            var r = f.FactoryTest;
            var report = r?.Report ?? "";
            var lines = new SelectableTextBlock { FontFamily = Ui.Mono, FontSize = 12, Inlines = new Avalonia.Controls.Documents.InlineCollection() };
            foreach (var line in report.Replace("\r\n", "\n").Split('\n'))
            {
                var brush = line.Contains("FAIL") ? Ui.Bad : line.Contains("WARNING") ? Ui.Warn : line.Contains("PASS") ? Ui.Good : null;
                var run = new Avalonia.Controls.Documents.Run(line + "\n");
                if (brush != null) run.Foreground = brush;
                lines.Inlines!.Add(run);
            }
            var body = Ui.Column(8, Ui.Label(r == null ? "No factory test has run." : Text.FactoryTestSummary(r), 14, true), lines);
            Frame(body,
                Ui.Button("Copy", () => _ = Ui.Copy(this, report)),
                Ui.Button("Save...", async () =>
                {
                    if (f.FactoryTestAt == null) return;
                    await Ui.Save(this, Files.DeviceFileName("shimmer-factory-test", device.Target.Name, f.FactoryTestAt.Value, "txt"), report);
                }),
                Ui.Button("Done", Close));
        }
    }
}
