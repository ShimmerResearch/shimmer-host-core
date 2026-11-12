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
            var views = new (string Name, Window View)[]
            {
                ("7-configure", new ConfigureWindow(device)),
                ("8-calibration", new CalibrationWindow(device)),
                ("9-names", new NamesWindow(device)),
                ("10-sd-card", new SdCardWindow(model, device)),
                ("11-module", new ModuleWindow(device)),
                ("12-report", new ReportWindow(device)),
            };
            foreach (var (name, view) in views)
            {
                view.Show(window);
                await Run(name == "9-names" ? 2 : 0.6);
                if (view is SdCardWindow)
                {
                    var card = model.SdCardFor(device);
                    Assert.Null(await card.OpenAsync());
                    await Run(0.6);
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
    }
}
