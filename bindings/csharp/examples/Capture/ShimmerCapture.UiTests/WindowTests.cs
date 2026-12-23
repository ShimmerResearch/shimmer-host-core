// Shimmer Capture's window, rendered headless and driven against the recorded sensor: it connects,
// streams and plots, and each view opens on the connected device. Each is saved as a picture under
// the test's output (Views/), to look at.

using System;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Headless;
using Avalonia.Headless.XUnit;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Threading;
using Avalonia.VisualTree;
using ShimmerCapture;
using Xunit;

[assembly: AvaloniaTestApplication(typeof(ShimmerCapture.UiTests.TestApp))]

namespace ShimmerCapture.UiTests
{
    public static class TestApp
    {
        public static AppBuilder BuildAvaloniaApp() =>
            AppBuilder.Configure<App>().UseSkia().WithInterFont().UseHeadless(new AvaloniaHeadlessPlatformOptions { UseHeadlessDrawing = false });
    }

    public class WindowTests
    {
        private static readonly string Pictures = Path.Combine(AppContext.BaseDirectory, "Views");

        private static string Repository
        {
            get
            {
                var dir = AppContext.BaseDirectory;
                while (dir != null && !File.Exists(Path.Combine(dir, "Cargo.toml"))) dir = Path.GetDirectoryName(dir);
                return dir ?? throw new DirectoryNotFoundException("the repository's root");
            }
        }

        /// <summary>Lets the window run for a while: the dispatcher's timers, the device's replies.</summary>
        private static async Task Run(double seconds)
        {
            var end = DateTime.UtcNow.AddSeconds(seconds);
            while (DateTime.UtcNow < end)
            {
                Dispatcher.UIThread.RunJobs();
                await Task.Delay(20);
            }
            Dispatcher.UIThread.RunJobs();
        }

        private static async Task<bool> Until(double seconds, Func<bool> condition)
        {
            var end = DateTime.UtcNow.AddSeconds(seconds);
            while (DateTime.UtcNow < end && !condition()) await Run(0.05);
            return condition();
        }

        private static void Save(Window w, string name)
        {
            Directory.CreateDirectory(Pictures);
            Dispatcher.UIThread.RunJobs();
            using var frame = w.CaptureRenderedFrame();
            frame?.Save(Path.Combine(Pictures, name + ".png"));
        }

        [AvaloniaFact]
        public async Task TheWindowConnectsStreamsPlotsAndOpensEveryView()
        {
            var folder = Path.Combine(Path.GetTempPath(), "capture-ui-" + Guid.NewGuid());
            var model = new CaptureModel(folder);
            var window = new MainWindow(model) { Width = 1360, Height = 900 };
            window.Show();
            await Run(0.5);
            Save(window, "1-start");

            var device = model.Connect(Target.Recorded);
            Assert.True(await Until(30, () => device.Figures().Ready), "the handshake");
            await Run(0.5);
            Save(window, "2-connected");

            await device.ReadClockAsync();
            await device.ReadBluetoothModuleAsync();
            await device.StartStreamingAsync();
            model.StartRecording(device);
            await Run(3);
            Save(window, "3-streaming");
            window.ShowTab(1);
            await Run(1);
            Save(window, "4-plot");
            Assert.True(device.Figures().Samples > 50, $"{device.Figures().Samples} samples");
            device.StopRecording();
            await device.StopStreamingAsync();
            window.ShowTab(2);
            await Run(1);
            Save(window, "5-reception");
            window.ShowTab(3);
            await Run(0.5);
            Save(window, "6-log");
            window.ShowTab(0);

            await device.FactoryTestAsync(2);
            await Run(0.5);
            // The Bluetooth module by the library's label, in the device's details and beside its command.
            var shown = window.GetVisualDescendants().OfType<TextBlock>().Select(t => t.Text ?? "").ToList();
            Assert.Contains(shown, t => t.StartsWith("Module: IF820 v1.4.16.16", StringComparison.Ordinal));
            Assert.Contains(shown, t => t.Contains(" \u00b7 Bluetooth module IF820 v1.4.16.16\n"));
            Assert.DoesNotContain(shown, t => t.StartsWith("Module: CYW20820", StringComparison.Ordinal) || t.Contains("Bluetooth module CYW20820"));
            var views = new (string Name, Window View)[]
            {
                ("7-configure", new ConfigureWindow(device)),
                ("8-calibration", new CalibrationWindow(device)),
                ("9-names", new NamesWindow(device)),
                ("10-sd-card", new SdCardWindow(model, device)),
                ("11-module", new ModuleWindow(device)),
                ("12-report", new ReportWindow(device)),
                ("13-event-markers-and-audio", new MarkersWindow(model, device)),
            };
            foreach (var (name, view) in views)
            {
                view.Show(window);
                await Run(name == "9-names" ? 2 : 0.6);
                if (view is SdCardWindow)
                {
                    // Down to the recorded session and its two files downloaded, with Consensys backup
                    // layout: the view says the session's two event files stay on the card.
                    var card = model.SdCardFor(device);
                    Assert.Null(await card.OpenAsync());
                    const string session = "data/DefaultTrial_1790927000/Shimmer_2F31-000";
                    foreach (var path in new[] { "data", "data/DefaultTrial_1790927000", session }) Assert.Null(await card.OpenFolderAsync(path));
                    foreach (var e in card.Entries) card.Selected.Add(session + "/" + e.Name);
                    Assert.Null(await card.DownloadAsync(Path.Combine(folder, "SD card")));
                    await Run(0.6);
                    Assert.Contains(view.GetVisualDescendants().OfType<TextBlock>(),
                        t => (t.Text ?? "").EndsWith("2 file(s) written beside them left on the card (Consensys backup layout).", StringComparison.Ordinal));
                }
                if (view is MarkersWindow)
                {
                    // The markers on: the inputs' state, then a press and its release, listed the newest first.
                    Assert.True(await device.SetEventStreamAsync(true));
                    Assert.True(await Until(5, () => device.Figures().Markers >= 3), "the three markers");
                    Assert.True(await device.ReadEventStatusAsync());
                    Assert.True(await device.ReadAudioStatusAsync());
                    await Run(0.6);
                    var list = view.GetVisualDescendants().OfType<ListBox>().Single();
                    Assert.Equal(3, list.ItemCount);
                    Assert.EndsWith("Button released", (string)list.Items[0]!);
                    var texts = view.GetVisualDescendants().OfType<TextBlock>().Select(t => t.Text ?? "").ToList();
                    Assert.Contains("The firmware has the event markers: yes. It records audio: yes.", texts);
                    Assert.Contains("3 listed, the newest first; 0 lost on the link", texts);
                    Assert.Contains(texts, t => t.StartsWith("inputs 0x03, streaming", StringComparison.Ordinal));
                    Assert.Contains(texts, t => t.StartsWith("mode ", StringComparison.Ordinal));
                    Assert.True(await device.SetEventStreamAsync(false));
                    var save = view.GetVisualDescendants().OfType<Button>().Single(b => b.Content as string == "Save as CSV");
                    Assert.True(save.IsEnabled, "Save as CSV, with records listed");
                    Assert.Single(view.GetVisualDescendants().OfType<Button>(), b => b.Content as string == "Open a file...");

                    // An event file opened: its header shown, its records in place of the list.
                    var bytes = Convert.FromHexString(File.ReadLines(Path.Combine(Repository, "conformance", "traces", "logandstream/file_records_event_files.trace"))
                        .First(l => l.StartsWith("call\t", StringComparison.Ordinal)).Split('\t')[2]);
                    var file = Path.Combine(folder, "000");
                    Directory.CreateDirectory(folder);
                    File.WriteAllBytes(file, bytes);
                    device.OpenFile(file);
                    await Run(0.6);
                    texts = view.GetVisualDescendants().OfType<TextBlock>().Select(t => t.Text ?? "").ToList();
                    Assert.Contains("17 listed from the event file 000, the newest first", texts);
                    Assert.Contains(texts, t => t.StartsWith("000\nversion: 1\n", StringComparison.Ordinal));
                    Assert.Equal(17, list.ItemCount);
                    save.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
                    await Run(0.4);
                    Assert.Single(Directory.GetFiles(folder, "events_file_*.csv"));
                }
                if (view is NamesWindow)
                {
                    // The record read as the view opens: the platform that wrote it.
                    Assert.Contains("Written by: Shimmer3R", view.GetVisualDescendants().OfType<TextBlock>().Select(t => t.Text ?? ""));
                }
                if (view is ModuleWindow module)
                {
                    // The module by its label, and an image chosen: its name, its size and its CRC-32.
                    module.Choose(new ModuleImage("if820.bin", Enumerable.Range(0, 1300).Select(i => (byte)((i * 7 + 3) & 0xFF)).ToArray()));
                    await Run(0.3);
                    var texts = view.GetVisualDescendants().OfType<TextBlock>().Select(t => t.Text ?? "").ToList();
                    Assert.Contains("Module: IF820 v1.4.16.16", texts);
                    Assert.Contains("if820.bin, 1.3 KB, CRC-32 5d8caf24", texts);
                    Assert.True(view.GetVisualDescendants().OfType<Button>().Single(b => b.Content as string == "Update").IsEnabled, "Update, with an image chosen");
                }
                Save(view, name);
                view.Close();
            }
            var f = device.Figures();
            Assert.True(f.Errors == 0, f.LastError);
            await device.DisconnectAsync();
            window.Close();
        }

        [AvaloniaFact]
        public async Task ThePlotDrawsTheEventMarkers()
        {
            // A panel over 10 s, with a press, its release 0.25 s later (too close for its label), and a
            // TTL edge: dashed lines in their inputs' colours.
            var plot = new PlotControl
            {
                WindowSeconds = 10,
                Panels = new[] { new PanelData(PlotPanel.Gyro, new[] { new PlotLine("Gyro_X", "deg/s", Enumerable.Range(0, 100).Select(i => (i / 10.0, Math.Sin(i / 5.0))).ToList()) }) },
                Markers = new[]
                {
                    new PlotMarker(2, "Button pressed", 0), new PlotMarker(2.25, "Button released", 0), new PlotMarker(7, "TTL input high", 1),
                },
            };
            var w = new Window { Width = 900, Height = 300, Content = plot };
            w.Show();
            await Run(0.3);
            Save(w, "15-plot-markers");
            w.Close();
        }

        [AvaloniaFact]
        public async Task WriteAsksBeforeAnAudioRecordingThatKeepsRawAudio()
        {
            var folder = Path.Combine(Path.GetTempPath(), "capture-ui-" + Guid.NewGuid());
            var model = new CaptureModel(folder);
            var window = new MainWindow(model) { Width = 1360, Height = 900 };
            window.Show();
            var device = model.Connect(Target.Recorded);
            Assert.True(await Until(30, () => device.Figures().Ready && device.Figures().Audio == true), "the handshake and the probes");
            var view = new ConfigureWindow(device);
            view.Show(window);
            await Run(0.6);

            // Audio Recording, listed by the library since the device records audio, set to raw audio.
            const string raw = "Raw audio only (records speech)";
            var mode = view.GetVisualDescendants().OfType<ComboBox>()
                .Single(c => c.ItemsSource is System.Collections.Generic.IEnumerable<string> labels && labels.Contains(raw));
            mode.SelectedIndex = ((System.Collections.Generic.IEnumerable<string>)mode.ItemsSource!).ToList().IndexOf(raw);
            await Run(0.6);

            async Task<Window> Write()
            {
                var write = view.GetVisualDescendants().OfType<Button>().Single(b => b.Content as string == "Write");
                write.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
                Assert.True(await Until(5, () => view.OwnedWindows.Count == 1), "the question");
                return view.OwnedWindows[0];
            }
            async Task Answer(Window question, string answer)
            {
                Save(question, "14-raw-audio-question");
                Assert.Contains(question.GetVisualDescendants().OfType<TextBlock>(), t => t.Text == Configure.SpeechQuestion);
                question.GetVisualDescendants().OfType<Button>().Single(b => b.Content as string == answer).RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
                Assert.True(await Until(5, () => view.OwnedWindows.Count == 0), "the question closed");
                await Run(0.6);
            }

            // No: nothing is written, and the edit stays.
            await Answer(await Write(), "Cancel");
            var f = device.Figures();
            Assert.Equal(0, f.ConfigurationWrites);
            Assert.StartsWith("not written", f.ConfigurationResult);
            Assert.Contains(view.GetVisualDescendants().OfType<TextBlock>(), t => (t.Text ?? "").Contains("Last write: not written"));
            Assert.Contains(view.GetVisualDescendants().OfType<ComboBox>(), c => c.SelectedItem as string == raw);

            // Yes: written.
            await Answer(await Write(), "Write");
            Assert.True(await Until(10, () => device.Figures().ConfigurationWrites == 1), "the write");
            Assert.True(device.Figures().Errors == 0, device.Figures().LastError);
            view.Close();
            await device.DisconnectAsync();
            window.Close();
        }

        [AvaloniaFact]
        public async Task TheConfigurationEditorIsBuiltAgainAfterEachChange()
        {
            var folder = Path.Combine(Path.GetTempPath(), "capture-ui-" + Guid.NewGuid());
            var model = new CaptureModel(folder);
            var window = new MainWindow(model) { Width = 1360, Height = 900 };
            window.Show();
            var device = model.Connect(Target.Recorded);
            Assert.True(await Until(30, () => device.Figures().Ready), "the handshake");
            var view = new ConfigureWindow(device);
            view.Show(window);
            await Run(0.6);

            // Each change builds the editor again, its notes line kept: twice, so that the line is
            // moved out of a section it was put in by a rebuild as well as by the first build.
            for (var change = 0; change < 2; change++)
            {
                var box = view.GetVisualDescendants().OfType<CheckBox>().First();
                var was = box.IsChecked == true;
                box.IsChecked = !was;
                await Run(0.6);
                var again = view.GetVisualDescendants().OfType<CheckBox>().First();
                Assert.NotSame(box, again);
                Assert.Equal(!was, again.IsChecked == true);
            }
            view.Close();
            await device.DisconnectAsync();
            window.Close();
        }

        [AvaloniaFact]
        public async Task TheExgCardShowsOnAnExgBoard()
        {
            var folder = Path.Combine(Path.GetTempPath(), "capture-ui-" + Guid.NewGuid());
            var model = new CaptureModel(folder);
            var window = new MainWindow(model) { Width = 1360, Height = 900 };
            window.Show();
            var device = model.Connect(Target.Recorded);
            Assert.True(await Until(30, () => device.Figures().Ready && device.Figures().Audio != null && device.Figures().EventChannel != null), "the handshake and the probes");
            var view = new ConfigureWindow(device);
            view.Show(window);
            await Run(0.6);
            T[] Tagged<T>(string prefix) where T : Control =>
                view.GetVisualDescendants().OfType<T>().Where(c => c.Tag is string t && t.StartsWith(prefix, StringComparison.Ordinal)).ToArray();

            // The recording's GSR+ board: no card, its ExG sensors held with the library's reason, the TCXO held.
            Assert.Empty(Tagged<RadioButton>("exg-mode:"));
            Assert.Contains(Tagged<CheckBox>("held:"), b => (string)b.Tag! == "held:ecg" && !b.IsEnabled && ToolTip.GetTip(b) is string why && why.Length > 0);
            Assert.Contains(view.GetVisualDescendants().OfType<TextBlock>(), t => (t.Text ?? "").StartsWith("TCXO: ", StringComparison.Ordinal));

            // Taken as an SR47 board's: the card, Off chosen, gain and resolution up front, the rest under Advanced.
            Assert.True(view.UseExgBoardForTest());
            await Run(0.6);
            var modes = Tagged<RadioButton>("exg-mode:");
            Assert.Equal(new[] { "", "ecg", "emg", "exg_test", "exg_respiration", "exg_three_unipolar" }, modes.Select(r => ((string)r.Tag!).Substring(9)));
            Assert.True(modes[0].IsChecked);
            Assert.DoesNotContain(Tagged<CheckBox>("held:"), b => ((string)b.Tag!).Substring(5) is "ecg" or "emg");
            var expander = view.GetVisualDescendants().OfType<Expander>().Single();
            Assert.False(expander.IsExpanded);
            expander.IsExpanded = true;
            await Run(0.3);

            // The test signal: 0x15 in CH1SET and CH2SET, gain 1.
            Tagged<RadioButton>("exg-mode:exg_test").Single().IsChecked = true;
            await Run(0.6);
            Assert.Contains(view.GetVisualDescendants().OfType<TextBlock>(), t => t.Text == "The chips hold: Test signal.");
            var bank = Tagged<TextBox>("exg-bank:1").Single();
            Assert.Equal(("15", "15"), (bank.Text!.Split(' ')[3], bank.Text.Split(' ')[4]));
            ComboBox[] GainBoxes() => view.GetVisualDescendants().OfType<ComboBox>().Where(c => c.Name == "setting:exg_gain").ToArray();
            string? Gain() => GainBoxes().Single().SelectedItem as string;
            Assert.Equal("1", Gain());

            // Chip 1's bank edited to gain 6; then a bank that is not hex, refused.
            var v = bank.Text.Split(' ');
            v[3] = v[4] = "05";
            bank.Text = string.Join(" ", v);
            bank.RaiseEvent(new KeyEventArgs { RoutedEvent = InputElement.KeyDownEvent, Key = Key.Enter });
            await Run(0.6);
            Assert.Equal("6", Gain());
            Assert.True(view.GetVisualDescendants().OfType<Expander>().Single().IsExpanded, "Advanced stays open");
            var chip2 = Tagged<TextBox>("exg-bank:2").Single();
            var was = chip2.Text;
            chip2.Text = "zz";
            chip2.RaiseEvent(new KeyEventArgs { RoutedEvent = InputElement.KeyDownEvent, Key = Key.Enter });
            await Run(0.6);
            Assert.Equal(was, Tagged<TextBox>("exg-bank:2").Single().Text);
            Assert.Contains(view.GetVisualDescendants().OfType<TextBlock>(), t => (t.Text ?? "").StartsWith("Refused: chip 2's registers take 10 bytes of hex", StringComparison.Ordinal));
            Save(view, "15-exg-card");
            Assert.Equal(0, device.Figures().ConfigurationWrites);
            view.Close();
            await device.DisconnectAsync();
            window.Close();
        }
        [AvaloniaFact]
        public async Task TheBannerShowsAReconnectWithCancel()
        {
            // The recorded sensor's link dropped, and its next tries refused: the banner says the link
            // dropped, with Cancel; Disconnect reads Cancel; and the sensor comes back by itself.
            var model = new CaptureModel(Path.Combine(Path.GetTempPath(), "capture-ui-" + Guid.NewGuid()))
            {
                ReconnectPolicy = new ShimmerResearch.HostCore.ReconnectPolicy { InitialDelayMs = 600, RetryDelayMs = 600, BackoffFactor = 1, MaxDelayMs = 600 },
            };
            var window = new MainWindow(model) { Width = 1360, Height = 900 };
            window.Show();
            Assert.True(window.AutoReconnectBox.IsChecked, "the setting, on by default");
            var device = model.Connect(Target.Recorded);
            Assert.True(await Until(30, () => device.Figures().Ready), "the handshake");
            await Run(0.3);
            Assert.Null(window.ReconnectBanner);
            Assert.Equal("Disconnect", window.ConnectText);

            model.RefuseRecorded(2);
            Assert.True(model.DropRecorded());
            Assert.True(await Until(5, () => window.ReconnectBanner != null), "the banner");
            Assert.StartsWith("The link dropped. ", window.ReconnectBanner);
            Assert.Equal("Cancel", window.ConnectText);
            Assert.True(window.ReconnectCancel.IsEffectivelyVisible, "the banner's Cancel");
            Save(window, "16-reconnecting");
            Assert.True(await Until(30, () => window.ReconnectBanner == null && model.Selected != device && model.Selected?.Figures().Ready == true), "the sensor back");
            await Run(0.3);
            Assert.Equal("Disconnect", window.ConnectText);

            // The banner's Cancel ends the next reconnect for good; the setting's box turns it off.
            model.RefuseRecorded(1000);
            Assert.True(model.DropRecorded());
            Assert.True(await Until(5, () => window.ReconnectBanner != null), "the banner again");
            window.ReconnectCancel.RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            Assert.True(await Until(10, () => window.ReconnectBanner == null && !model.IsReconnecting(Target.Recorded.Id)), "cancelled");
            await Run(0.3);
            Assert.Equal("Connect", window.ConnectText);
            window.AutoReconnectBox.IsChecked = false;
            Assert.False(model.ReconnectAutomatically);
            window.Close();
        }
        [AvaloniaFact]
        public async Task TheConfigurationEditorReadsFromTheDeviceAndSavesAndLoadsAnImage()
        {
            var folder = Path.Combine(Path.GetTempPath(), "capture-ui-" + Guid.NewGuid());
            Directory.CreateDirectory(folder);
            var model = new CaptureModel(folder);
            var window = new MainWindow(model) { Width = 1360, Height = 900 };
            window.Show();
            var device = model.Connect(Target.Recorded);
            Assert.True(await Until(30, () => device.Figures().Ready && device.Figures().Audio != null && device.Figures().EventChannel != null && !device.Figures().Busy),
                "the handshake and the probes");
            var view = new ConfigureWindow(device);
            view.Show(window);
            await Run(0.6);
            Button Named(string text) => view.GetVisualDescendants().OfType<Button>().Single(b => b.Content as string == text);
            bool Says(string start) => view.GetVisualDescendants().OfType<TextBlock>().Any(t => (t.Text ?? "").Contains(start));
            foreach (var name in new[] { "Read from device", "Save .bin...", "Load .bin..." }) Assert.True(Named(name).IsEnabled, name);

            // With no edit, Read from device asks nothing, and says what it found.
            Named("Read from device").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            Assert.True(await Until(10, () => device.Figures().ConfigurationRead != null && Says("Read from the device: ")), "the read");
            Assert.Empty(view.OwnedWindows);

            // With an edit not written, it asks first: Cancel keeps the edit and reads nothing.
            var box = view.GetVisualDescendants().OfType<CheckBox>().First(b => b.IsEnabled);
            var was = box.IsChecked == true;
            box.IsChecked = !was;
            await Run(0.6);
            var before = device.Figures().ConfigurationRead;
            async Task Ask(string answer)
            {
                Named("Read from device").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
                Assert.True(await Until(5, () => view.OwnedWindows.Count == 1), "the question");
                var question = view.OwnedWindows[0];
                Assert.Contains(question.GetVisualDescendants().OfType<TextBlock>(), t => (t.Text ?? "").EndsWith("Reading from the device discards them. Read?", StringComparison.Ordinal));
                Save(question, "17-read-from-device-question");
                question.GetVisualDescendants().OfType<Button>().Single(b => b.Content as string == answer).RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
                Assert.True(await Until(5, () => view.OwnedWindows.Count == 0), "the question closed");
                await Run(0.6);
            }
            await Ask("Cancel");
            Assert.Same(before, device.Figures().ConfigurationRead);
            Assert.Equal(!was, view.GetVisualDescendants().OfType<CheckBox>().First(b => b.IsEnabled).IsChecked == true);

            // Save .bin: the edit as it stands. Then Read: the edit is the device's again.
            var image = Path.Combine(folder, device.ConfigurationImageName());
            Assert.Null(view.SaveImage(image));
            var saved = File.ReadAllBytes(image);
            Assert.Equal(device.DeviceConfiguration().Length, saved.Length);
            Assert.NotEqual(device.DeviceConfiguration(), saved);
            await Ask("Read");
            Assert.True(await Until(10, () => !ReferenceEquals(before, device.Figures().ConfigurationRead)), "the second read");
            await Run(0.6);
            Assert.Equal(was, view.GetVisualDescendants().OfType<CheckBox>().First(b => b.IsEnabled).IsChecked == true);

            // Load .bin: a file of another length is refused, saying so; the image saved takes the edit's place, and nothing is written.
            var wrong = Path.Combine(folder, "wrong.bin");
            File.WriteAllBytes(wrong, saved.Take(100).ToArray());
            Assert.EndsWith("it is not a configuration image for this sensor", view.LoadImage(wrong));
            Assert.Null(view.LoadImage(image));
            await Run(0.6);
            Assert.True(Says("Loaded " + Path.GetFileName(image) + " in place of the edit."));
            Assert.Equal(!was, view.GetVisualDescendants().OfType<CheckBox>().First(b => b.IsEnabled).IsChecked == true);
            Assert.Equal(0, device.Figures().ConfigurationWrites);
            Save(view, "18-configuration-image-loaded");

            // Write: the image reaches the device, and the read-back is compared with what was written.
            Named("Write").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            Assert.True(await Until(10, () => device.Figures().ConfigurationWrites == 1 && device.Figures().ReadBack != null), "the write");
            await Run(0.6);
            Assert.True(Says("Verified: the configuration read back matches what was written"));
            Assert.True(device.Figures().Errors == 0, device.Figures().LastError);
            view.Close();
            await device.DisconnectAsync();
            window.Close();
        }
    }
}
