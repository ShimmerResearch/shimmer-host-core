// Shimmer Capture's window (bindings/CAPTURE.md): the devices to connect; a row of figures per
// device; the chosen device, its figures and its commands; the plot, the Reception chart and the
// event log. It reads the model four times a second; the model and the devices do the work.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.Threading;
using ShimmerResearch.HostCore;

namespace ShimmerCapture
{
    public sealed class MainWindow : Window
    {
        private readonly CaptureModel _m;
        private readonly DispatcherTimer _refresh;
        private readonly DispatcherTimer _second;

        // The devices to connect.
        private readonly StackPanel _targets = new StackPanel { Spacing = 4 };
        private readonly TextBlock _findStatus = Ui.Label("", 11, brush: Ui.Muted, wrap: true);
        private string _targetsShown = "";

        // A row per device.
        private readonly Grid _table = new Grid();
        private string _tableShape = "";

        // The chosen device.
        private readonly TextBlock _title = Ui.Label("", 16, true);
        private readonly TextBlock _subtitle = Ui.Label("", 12, brush: Ui.Muted, wrap: true);
        private readonly TextBlock _details = Ui.Label("", 12, wrap: true);
        private readonly Button _connect;
        // The automatic reconnect's banner, with Cancel, and its setting.
        private readonly TextBlock _reconnectText = Ui.Label("", 12, wrap: true);
        private readonly Border _reconnectBanner;
        private readonly Button _reconnectCancel;
        private readonly CheckBox _autoReconnect = new CheckBox { Content = Ui.Label(Reconnecting.Setting, 12, wrap: true) };
        private readonly List<(Control Control, Func<DeviceFigures, bool> Enabled)> _commands = new List<(Control, Func<DeviceFigures, bool>)>();
        private readonly TextBlock _streamText = Ui.Label("", 12, brush: Ui.Muted);
        private readonly TextBlock _configText = Ui.Label("", 12, brush: Ui.Muted, wrap: true);
        private readonly TextBlock _loggingText = Ui.Label("", 12, brush: Ui.Muted);
        private readonly TextBlock _clockText = Ui.Label("", 12, brush: Ui.Muted, wrap: true);
        private readonly TextBlock _ledText = Ui.Label("", 12, brush: Ui.Muted);
        private readonly TextBlock _moduleText = Ui.Label("", 12, brush: Ui.Muted, wrap: true);
        private readonly TextBlock _dataRateText = Ui.Label("", 12, brush: Ui.Muted, wrap: true);
        private readonly TextBlock _factoryText = Ui.Label("", 12, brush: Ui.Muted, wrap: true);
        private readonly TextBlock _driftText = Ui.Label("", 12, brush: Ui.Muted, wrap: true);
        private readonly TextBlock _folderText = Ui.Label("", 11, brush: Ui.Muted);
        private readonly Button _record;
        private readonly Button _drift;
        private readonly ComboBox _rate = Ui.Choice(CaptureModel.SamplingRates, r => $"{r} Hz", 0);
        private readonly ComboBox _testSeconds = Ui.Choice(CaptureModel.DataRateSeconds, s => $"{s} s");
        private readonly ComboBox _suite = Ui.Choice(Enumerable.Range(0, Text.FactoryTestSuites.Length), i => Text.FactoryTestSuites[i], 2);
        private readonly ComboBox _driftSeconds = Ui.Choice(CaptureModel.DriftSeconds, s => $"every {s} s");

        // The plot, the Reception chart, the log.
        private readonly TabControl _tabs = new TabControl();
        private readonly PlotControl _plot = new PlotControl();
        private readonly ComboBox _plotWindow = Ui.Choice(new[] { 5.0, 10.0, 30.0 }, s => $"{s} s", 1);
        private readonly ComboBox _plotValues = Ui.Choice(new[] { false, true }, raw => raw ? "Raw" : "Calibrated");
        private readonly ReceptionChart _reception = new ReceptionChart();
        private readonly ListBox _log = new ListBox { FontFamily = Ui.Mono, FontSize = 11 };
        private readonly ComboBox _logLevel = Ui.Choice(new[] { LogLevel.Info, LogLevel.Warning, LogLevel.Error }, l => l switch
        {
            LogLevel.Info => "Everything",
            LogLevel.Warning => "Warnings and errors",
            _ => "Errors",
        });
        private int _logShown = -1;

        public MainWindow(CaptureModel model)
        {
            _m = model;
            Title = "Shimmer Capture";
            Width = 1360;
            Height = 900;
            MinWidth = 900;
            MinHeight = 600;

            _connect = Ui.Button("Connect", () =>
            {
                var t = _m.ChosenTarget;
                var d = _m.Selected;
                // While the device reconnects, the button reads Cancel and ends the reconnect.
                if (_m.CancelReconnect(_m.Chosen)) return;
                if (d != null && !d.Figures().Ended) _ = d.DisconnectAsync();
                else if (t != null) _m.Connect(t);
            });
            _reconnectCancel = Ui.Button("Cancel", () => { _m.CancelReconnect(_m.Chosen); Refresh(); });
            _reconnectBanner = new Border
            {
                Child = Ui.Row(_reconnectText, _reconnectCancel),
                Padding = new Thickness(10, 6),
                CornerRadius = new CornerRadius(6),
                Background = new SolidColorBrush(Color.FromArgb(0x30, 0xD9, 0x8A, 0x1C)),
                IsVisible = false,
            };
            _autoReconnect.IsChecked = _m.ReconnectAutomatically;
            _autoReconnect.IsCheckedChanged += (_, _) => _m.ReconnectAutomatically = _autoReconnect.IsChecked == true;
            _record = Ui.Button("Record to CSV", () =>
            {
                var d = _m.Selected;
                if (d == null) return;
                if (d.Figures().RecordingNow) d.StopRecording();
                else _m.StartRecording(d);
            });
            _drift = Ui.Button("Start", () =>
            {
                var d = _m.Selected;
                if (d == null) return;
                if (d.Figures().MeasuringDrift) d.StopDrift();
                else d.StartDrift(Ui.Chosen<double>(_driftSeconds));
            });

            Content = Layout();
            _m.Logged += _ => Dispatcher.UIThread.Post(RefreshLog);
            _refresh = new DispatcherTimer(TimeSpan.FromMilliseconds(250), DispatcherPriority.Background, (_, _) => Refresh());
            _second = new DispatcherTimer(TimeSpan.FromSeconds(1), DispatcherPriority.Background, (_, _) => _m.EndWindows());
            _refresh.Start();
            _second.Start();
            Closing += (_, _) => _m.DisconnectAll();
            Refresh();
        }

        // --- Layout --------------------------------------------------------------------------------

        private Control Layout()
        {
            var left = new DockPanel { Width = 270, Margin = new Thickness(12) };
            var top = Ui.Column(8,
                Ui.Label("Devices", 15, true),
                Ui.Label("The recorded sensor needs no hardware. BLE: scan for the Shimmers in range. Bluetooth Classic: pair a Shimmer with this computer, then list its serial ports.", 11, brush: Ui.Muted, wrap: true),
                CaptureModel.BleScan == null
                    ? Ui.Label("BLE is in the C# binding on Windows only.", 11, brush: Ui.Muted, wrap: true)
                    : Ui.Button("Scan BLE", async () => { var scan = _m.ScanBleAsync(); Refresh(); await scan; Refresh(); }),
                Ui.Button("List Classic ports", () => { _m.ListClassic(); Refresh(); }),
                _findStatus,
                _autoReconnect);
            DockPanel.SetDock(top, Dock.Top);
            left.Children.Add(top);
            var all = Ui.Column(6,
                Ui.Label("All devices", 12, true, Ui.Muted),
                Ui.Wrap(Ui.Button("Start all", _m.StartAll), Ui.Button("Stop all", _m.StopAll),
                    Ui.Button("Disconnect all", _m.DisconnectAll), Ui.Button("Remove ended", () => { _m.RemoveEnded(); Refresh(); })),
                Ui.Button("Copy summary", () => _ = Ui.Copy(this, _m.Summary())));
            DockPanel.SetDock(all, Dock.Bottom);
            left.Children.Add(all);
            left.Children.Add(new ScrollViewer { Content = _targets, Margin = new Thickness(0, 12) });

            var tableBox = new Border
            {
                Child = new ScrollViewer { Content = _table, HorizontalScrollBarVisibility = ScrollBarVisibility.Auto, VerticalScrollBarVisibility = ScrollBarVisibility.Auto },
                MaxHeight = 170,
                Margin = new Thickness(0, 0, 0, 10),
            };

            _tabs.ItemsSource = new[]
            {
                new TabItem { Header = "Device", Content = new ScrollViewer { Content = DevicePanel() } },
                new TabItem { Header = "Plot", Content = PlotPanel() },
                new TabItem { Header = "Reception", Content = _reception },
                new TabItem { Header = "Log", Content = LogPanel() },
            };

            var right = new DockPanel { Margin = new Thickness(0, 12, 12, 12) };
            DockPanel.SetDock(tableBox, Dock.Top);
            right.Children.Add(tableBox);
            right.Children.Add(_tabs);

            var root = new DockPanel();
            DockPanel.SetDock(left, Dock.Left);
            root.Children.Add(left);
            root.Children.Add(right);
            return root;
        }

        /// <summary>A command button for the chosen device, enabled while <paramref name="enabled"/> holds of its figures.</summary>
        private Button Command(string text, Func<DeviceFigures, bool> enabled, Func<Device, Task> run)
        {
            var b = Ui.Button(text, () => { var d = _m.Selected; if (d != null) _ = run(d); });
            _commands.Add((b, enabled));
            return b;
        }

        private Control Enabled(Control c, Func<DeviceFigures, bool> enabled)
        {
            _commands.Add((c, enabled));
            return c;
        }

        private static bool ReadyOrStreaming(DeviceFigures f) => f.Ready || f.Streaming;

        private Control DevicePanel()
        {
            var header = Ui.Column(4, _title, _subtitle, _reconnectBanner, Ui.Row(_connect,
                Command("Configure...", ReadyOrStreaming, d => Open(new ConfigureWindow(d))),
                Command("Calibration...", ReadyOrStreaming, d => Open(new CalibrationWindow(d))),
                Command("Event markers and audio...", ReadyOrStreaming, d => Open(new MarkersWindow(_m, d))),
                Command("SD card...", f => f.Ready, d => Open(new SdCardWindow(_m, d))),
                Command("Names...", f => f.Ready, d => Open(new NamesWindow(d))),
                Command("Module...", f => f.Ready || f.UpdatingModule, d => Open(new ModuleWindow(d)))), _details);

            var stream = Ui.Section("Stream",
                Ui.Wrap(Command("Start", f => f.Ready, d => d.StartStreamingAsync()), Command("Stop", f => f.Streaming, d => d.StopStreamingAsync()),
                    Enabled(_record, f => f.Streaming), Command("Read battery", ReadyOrStreaming, d => d.ReadBatteryAsync()),
                    Command("Read status", ReadyOrStreaming, d => d.ReadStatusAsync())),
                _streamText,
                Ui.Row(Ui.Label("Recordings in"), _folderText, Ui.Button("Change...", async () =>
                {
                    var folder = await Ui.PickFolder(this, "Where recordings go");
                    if (folder != null) _m.RecordingFolder = folder;
                })));
            var config = Ui.Section("Sampling rate",
                Ui.Wrap(Enabled(_rate, f => f.Ready), Command("Write", f => f.Ready, d => d.SetSamplingRateAsync(Ui.Chosen<double>(_rate)))),
                _configText);
            var logging = Ui.Section("SD logging",
                Ui.Wrap(Command("Start logging", f => f.Ready, d => d.StartLoggingAsync()), Command("Stop logging", f => f.Ready, d => d.StopLoggingAsync()),
                    Command("Update SD configuration file", f => f.Ready, d => d.UpdateSdLogConfigAsync())),
                _loggingText);
            var clock = Ui.Section("Clock, LED and Bluetooth module",
                Ui.Wrap(Command("Read clock", f => f.Ready, d => d.ReadClockAsync()), Command("Set clock from this computer", f => f.Ready, d => d.SetClockAsync())),
                _clockText,
                Ui.Wrap(Command("Toggle red LED", ReadyOrStreaming, d => d.ToggleLedAsync()), _ledText),
                Ui.Wrap(Command("Read Bluetooth module", f => f.Ready, d => d.ReadBluetoothModuleAsync())),
                _moduleText);
            var tests = Ui.Section("Tests",
                Ui.Wrap(Ui.Label("Data-rate test (throughput)"), Enabled(_testSeconds, f => f.Ready), Command("Run", f => f.Ready, d => d.DataRateTestAsync(Ui.Chosen<int>(_testSeconds)))),
                _dataRateText,
                Ui.Wrap(Ui.Label("Factory self-test"), Enabled(_suite, f => f.Ready), Command("Run", f => f.Ready, d => d.FactoryTestAsync(Ui.Chosen<int>(_suite))),
                    Command("Report...", f => f.FactoryTest != null, d => Open(new ReportWindow(d)))),
                _factoryText);
            var drift = Ui.Section("Clock drift",
                Ui.Wrap(Enabled(_driftSeconds, f => f.Ready && !f.MeasuringDrift), Enabled(_drift, f => f.Ready || f.MeasuringDrift),
                    Command("Save CSV", f => f.Drift != null && f.Drift.Samples.Count > 0, async d =>
                    {
                        try { await Saved(d.SaveDrift(_m.RecordingFolder)); }
                        catch (Exception e) { await Ui.Ask(this, "Clock drift", e.Message); }
                    })),
                _driftText);

            var grid = new Grid { ColumnDefinitions = new ColumnDefinitions("*,*"), RowDefinitions = new RowDefinitions("Auto,Auto,Auto"), Margin = new Thickness(0, 8, 0, 0) };
            void Put(Control c, int row, int col) { Grid.SetRow(c, row); Grid.SetColumn(c, col); c.Margin = new Thickness(0, 0, col == 0 ? 8 : 0, 8); grid.Children.Add(c); }
            Put(stream, 0, 0); Put(config, 0, 1);
            Put(logging, 1, 0); Put(clock, 1, 1);
            Put(tests, 2, 0); Put(drift, 2, 1);
            return Ui.Column(6, header, grid);
        }

        private Control PlotPanel()
        {
            var bar = Ui.Row(Ui.Label("Window"), _plotWindow, _plotValues, Ui.Button("Clear", () => _m.Selected?.ClearPlot()));
            bar.Margin = new Thickness(0, 6, 0, 6);
            var p = new DockPanel();
            DockPanel.SetDock(bar, Dock.Top);
            p.Children.Add(bar);
            p.Children.Add(_plot);
            return p;
        }

        private Control LogPanel()
        {
            _logLevel.SelectionChanged += (_, _) => { _logShown = -1; RefreshLog(); };
            var bar = Ui.Row(_logLevel, Ui.Button("Save...", async () =>
            {
                var path = await Ui.Save(this, $"shimmer-capture-log-{DateTime.Now:yyyy-MM-ddTHH-mm-ss}.txt", _m.LogText(Ui.Chosen<LogLevel>(_logLevel)));
                if (path != null) _m.Say(LogLevel.Info, $"saved the log to {path}");
            }), Ui.Button("Copy summary", () => _ = Ui.Copy(this, _m.Summary())));
            bar.Margin = new Thickness(0, 6, 0, 6);
            var p = new DockPanel();
            DockPanel.SetDock(bar, Dock.Top);
            p.Children.Add(bar);
            p.Children.Add(_log);
            return p;
        }

        private Task Open(Window w)
        {
            w.Show(this);
            return Task.CompletedTask;
        }

        private async Task Saved(string path) => await Ui.Ask(this, "Saved", $"Saved {Path.GetFileName(path)} in {Path.GetDirectoryName(path)}.");

        // --- Refreshing ----------------------------------------------------------------------------

        private void Refresh()
        {
            RefreshTargets();
            RefreshTable();
            RefreshDevice();
            if (_tabs.SelectedIndex == 1) RefreshPlot();
            if (_tabs.SelectedIndex == 2) RefreshReception();
        }

        private void RefreshTargets()
        {
            var targets = _m.Targets;
            var shown = string.Join("|", targets.Select(t => $"{t.Id}:{_m.DeviceFor(t.Id)?.Figures().State}:{_m.DeviceFor(t.Id)?.Figures().Ended}:{t.Id == _m.Chosen}:{_m.IsReconnecting(t.Id)}"));
            _findStatus.Text = _m.FindStatus;
            if (shown == _targetsShown) return;
            _targetsShown = shown;
            _targets.Children.Clear();
            foreach (var t in targets)
            {
                var d = _m.DeviceFor(t.Id);
                var f = d?.Figures();
                var state = f == null ? "" : _m.IsReconnecting(t.Id) ? "reconnecting" : f.Ended ? "ended" : f.Connecting ? "connecting" : f.State == null ? "" : Text.StateName(f.State.Value);
                var row = new Border
                {
                    Padding = new Thickness(8, 6),
                    CornerRadius = new CornerRadius(5),
                    Background = t.Id == _m.Chosen ? new SolidColorBrush(Color.FromArgb(0x30, 0x2F, 0x6F, 0xD0)) : Brushes.Transparent,
                    Child = Ui.Column(2, Ui.Label(t.Name, 13, true), Ui.Label($"{t.Transport}{(t.Address.Length > 0 ? ", " + t.Address : "")}{(state.Length > 0 ? " · " + state : "")}", 11, brush: Ui.Muted)),
                    Cursor = new Cursor(StandardCursorType.Hand),
                };
                row.PointerPressed += (_, e) =>
                {
                    _m.Chosen = t.Id;
                    if (e.ClickCount == 2 && (d == null || d.Figures().Ended) && !_m.IsReconnecting(t.Id)) _m.Connect(t);
                    Refresh();
                };
                _targets.Children.Add(row);
            }
        }

        private static readonly string[] Columns =
        {
            "Device", "Link", "State", "Rate Hz", "Rx /s", "Samples", "Missing", "Reception", "PRR", "Delay ms",
            "Last sample", "Battery", "Link lost", "Errors", "Data rate", "Hardware / firmware",
        };

        private void RefreshTable()
        {
            var devices = _m.Devices;
            var shape = string.Join("|", devices.Select(d => d.Id)) + _m.Chosen;
            if (shape != _tableShape)
            {
                _tableShape = shape;
                _table.Children.Clear();
                _table.ColumnDefinitions.Clear();
                _table.RowDefinitions.Clear();
                foreach (var _ in Columns) _table.ColumnDefinitions.Add(new ColumnDefinition(GridLength.Auto));
                for (var r = 0; r <= devices.Count; r++) _table.RowDefinitions.Add(new RowDefinition(GridLength.Auto));
                for (var c = 0; c < Columns.Length; c++) Cell(0, c, Ui.Label(Columns[c], 11, true, Ui.Muted));
                for (var r = 0; r < devices.Count; r++)
                {
                    var d = devices[r];
                    var background = new Border
                    {
                        Background = d.Target.Id == _m.Chosen ? new SolidColorBrush(Color.FromArgb(0x30, 0x2F, 0x6F, 0xD0)) : Brushes.Transparent,
                        CornerRadius = new CornerRadius(4),
                    };
                    background.PointerPressed += (_, _) => { _m.Chosen = d.Target.Id; Refresh(); };
                    Grid.SetRow(background, r + 1);
                    Grid.SetColumnSpan(background, Columns.Length);
                    _table.Children.Add(background);
                    for (var c = 0; c < Columns.Length; c++)
                    {
                        var cell = Ui.Label("", 12);
                        cell.IsHitTestVisible = false;
                        cell.MaxWidth = c == Columns.Length - 1 ? 420 : 200;
                        Cell(r + 1, c, cell);
                    }
                }
            }
            var labels = _table.Children.OfType<TextBlock>().ToList();
            for (var r = 0; r < devices.Count; r++)
            {
                var f = devices[r].Figures();
                var values = new[]
                {
                    f.Name, f.Link, _m.IsReconnecting(devices[r].Target.Id) ? "reconnecting" : f.Ended ? "ended" : f.Connecting ? "connecting" : f.State == null ? "-" : Text.StateName(f.State.Value),
                    Text.Number(f.RateHz, 1), Text.Number(f.RxPerSecond, 1), f.Samples.ToString(CultureInfo.InvariantCulture),
                    f.Missing.ToString(CultureInfo.InvariantCulture), Text.Number(f.Reception, 2) + " %", Text.Number(f.Prr, 1) + " %",
                    $"{Text.Number(f.DelayMs, 0)} / {Text.Number(f.WorstDelayMs, 0)}",
                    f.SinceLastMs == null ? "-" : (f.Stalled ? "stalled " : "") + Text.Number(f.SinceLastMs.Value / 1000, 1) + " s",
                    double.IsNaN(f.Battery) ? "-" : Text.Number(f.Battery, 0) + " %", f.LinkLost.ToString(CultureInfo.InvariantCulture),
                    f.Errors == 0 ? "0" : $"{f.Errors}: {f.LastError}", f.DataRate ?? "-", f.Hardware ?? "-",
                };
                for (var c = 0; c < Columns.Length; c++)
                {
                    var label = labels[Columns.Length + r * Columns.Length + c];
                    label.Text = values[c];
                    Ui.Tint(label, c == 10 && f.Stalled || c == 13 && f.Errors > 0 ? Ui.Bad : null);
                }
            }
        }

        private void Cell(int row, int col, Control c)
        {
            c.Margin = new Thickness(6, 3, 10, 3);
            Grid.SetRow(c, row);
            Grid.SetColumn(c, col);
            _table.Children.Add(c);
        }

        private void RefreshDevice()
        {
            var t = _m.ChosenTarget;
            var d = _m.Selected;
            var f = d?.Figures() ?? new DeviceFigures { Ended = true };
            _title.Text = t?.Name ?? "Choose a device";
            _subtitle.Text = d == null ? (t == null ? "" : "Not connected.") : $"{f.Link} · {(_m.IsReconnecting(_m.Chosen) ? "reconnecting" : f.Ended ? "ended" : f.Connecting ? "connecting" : f.State == null ? "-" : Text.StateName(f.State.Value))}" +
                (f.Hardware == null ? "" : $" · {f.Hardware}");
            // The banner, while the chosen device reconnects: Disconnect reads Cancel for the whole of it.
            var banner = _m.ReconnectBanner(_m.Chosen);
            _reconnectBanner.IsVisible = banner != null;
            _reconnectText.Text = banner ?? "";
            _connect.Content = banner != null ? "Cancel" : d != null && !f.Ended ? "Disconnect" : "Connect";
            _connect.IsEnabled = t != null && (banner != null || !f.Connecting);
            foreach (var (control, enabled) in _commands) control.IsEnabled = d != null && !f.Ended && !f.UpdatingModule && enabled(f);
            if (d == null) { _details.Text = ""; return; }

            var b = f.BatteryDetail;
            var s = f.Status;
            _details.Text = string.Join("\n", new[]
            {
                "MAC " + (f.MacAddress ?? "-") + (f.BluetoothModuleLabel == null ? "" : $" · Bluetooth module {f.BluetoothModuleLabel}"),
                b == null ? $"Battery {Text.Number(f.Battery, 0)} %" : $"Battery {Text.Number(b.Volts, 2)} V, {Text.Number(b.Percent, 0)} %, charger 0x{b.ChargerStatus:X2} ({Charger(b.ChargerStatus)})",
                s == null ? $"Status: {f.StatusText ?? "-"}" :
                    $"Status: docked {On(s.Docked)}, sensing {On(s.Sensing)}, RTC set {On(s.RtcSet)}, SD logging {On(s.SdLogging)}, streaming {On(s.Streaming)}, " +
                    $"SD card {On(s.SdPresent)}, SD error {On(s.SdError)}, red LED {On(s.RedLedOn)}, USB {(s.UsbPluggedIn == null ? "-" : On(s.UsbPluggedIn.Value))}" +
                    // The recorder's two flags, where the firmware records audio.
                    (f.Audio == true ? $", recording audio {Text.Flag(s.AudioRecording)}, audio fault {Text.Flag(s.AudioFault)}" : ""),
                $"Event markers: {Text.Asked(f.EventChannel)} · audio recording: {Text.Asked(f.Audio)}" +
                    (f.EventStream == true ? $" · event markers on, {f.Markers} listed" : ""),
                f.LastError == null ? "" : $"Last error: {f.LastError}",
            }.Where(l => l.Length > 0));

            _record.Content = f.RecordingNow ? $"Stop recording ({f.RecordedRows})" : "Record to CSV";
            _streamText.Text = $"{f.Samples} samples, {f.Missing} missing, Rx {Text.Number(f.RxPerSecond, 1)} /s" +
                (f.Recording == null ? "" : $" · {Path.GetFileName(f.Recording)}, {f.RecordedRows} rows");
            _folderText.Text = _m.RecordingFolder;
            _configText.Text = $"Now {Text.Number(f.RateHz, 1)} Hz" + (f.ConfigurationResult == null ? "" : $" · {f.ConfigurationResult}");
            _loggingText.Text = "SD logging " + (s == null ? "-" : s.SdLogging ? "on" : "off") + ": the device logs only if it can, which its status says";
            _clockText.Text = f.Clock == null ? "Not read." :
                $"{DateTimeOffset.FromUnixTimeMilliseconds((long)f.Clock.DeviceMs).ToLocalTime():yyyy-MM-dd HH:mm:ss.fff} here, {ClockDrift.Difference(f.Clock.OffsetMs)} from this computer's (round trip {Text.Number(f.Clock.RoundTripMs, 0)} ms)";
            _ledText.Text = "Red LED " + (s == null ? "-" : s.RedLedOn ? "on" : "off");
            _moduleText.Text = f.BluetoothModuleLabel == null ? "" : $"Module: {f.BluetoothModuleLabel}" +
                (f.UpdatingModule ? $" · updating: {f.ModuleSent} of {f.ModuleTotal} bytes, {f.ModuleStatus}" : f.ModuleResult == null ? "" : $" · last update: {f.ModuleResult.Message}");
            _dataRateText.Text = f.DataRate == null ? "" : $"{f.DataRate}" + (f.DataRateSteadyKiBs == null ? "" : $", steady {Text.Number(f.DataRateSteadyKiBs.Value, 2)} KiB/s from 1 s") +
                (f.DataRateMessage == null ? "" : $"\n{f.DataRateMessage}");
            _factoryText.Text = f.State == State.FactoryTesting ? "Running: the device answers nothing else until its report ends." :
                f.FactoryTest == null ? "" : $"{Text.FactoryTestSummary(f.FactoryTest)}, at {f.FactoryTestAt:HH:mm:ss}";
            _drift.Content = f.MeasuringDrift ? "Stop" : "Start";
            var drift = f.Drift;
            _driftText.Text = drift == null ? "" :
                $"{drift.Samples.Count} samples over {Text.Number(drift.Seconds, 0)} s: " +
                (double.IsNaN(drift.Slope) ? "3 are needed" : $"{Text.Number(drift.Slope * 1e6, 2)} ppm, {Text.Number(drift.Slope * 86400, 3)} s a day") +
                (f.MeasuringDrift ? " · measuring" : "");
        }

        private static string On(bool b) => b ? "yes" : "no";

        private static string Charger(int status) => status switch
        {
            0xC0 => "suspended",
            0x40 => "fully charged",
            0x80 => "charging",
            0x00 => "bad battery",
            _ => "?",
        };

        private void RefreshPlot()
        {
            var d = _m.Selected;
            _plot.WindowSeconds = Ui.Chosen<double>(_plotWindow);
            _plot.Panels = d == null ? Array.Empty<PanelData>() : d.PlotData(_plot.WindowSeconds, Ui.Chosen<bool>(_plotValues));
            _plot.Markers = d == null ? Array.Empty<PlotMarker>() : d.PlotMarkers(_plot.WindowSeconds);
            _plot.Empty = d == null ? "Choose a connected device." : "Start a stream to plot it.";
            _plot.InvalidateVisual();
        }

        private void RefreshReception()
        {
            _reception.Series = _m.Devices.Select(d => (d.Target.Name, _m.Reception(d))).ToList();
            _reception.InvalidateVisual();
        }

        private void RefreshLog()
        {
            var minimum = Ui.Chosen<LogLevel>(_logLevel);
            var entries = _m.Log.Where(e => e.Level >= minimum).ToList();
            if (entries.Count == _logShown) return;
            _logShown = entries.Count;
            _log.ItemsSource = entries.Select(e => Ui.Label(e.Line, 11, brush: e.Level == LogLevel.Error ? Ui.Bad : e.Level == LogLevel.Warning ? Ui.Warn : null, wrap: true)).ToList();
            if (entries.Count > 0) _log.ScrollIntoView(entries.Count - 1);
        }

        /// <summary>For the UI tests: what the reconnect banner says, null while it is hidden; and what the connect button reads.</summary>
        internal string? ReconnectBanner => _reconnectBanner.IsVisible ? _reconnectText.Text : null;

        internal string ConnectText => _connect.Content as string ?? "";

        internal Button ReconnectCancel => _reconnectCancel;

        internal CheckBox AutoReconnectBox => _autoReconnect;

        /// <summary>Shows a tab: 0 the device, 1 the plot, 2 the Reception chart, 3 the log.</summary>
        internal void ShowTab(int index)
        {
            _tabs.SelectedIndex = index;
            Refresh();
        }

        protected override void OnClosed(EventArgs e)
        {
            _refresh.Stop();
            _second.Stop();
            base.OnClosed(e);
        }
    }
}
