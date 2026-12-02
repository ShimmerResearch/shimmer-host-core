// Shimmer Capture on the C# binding (bindings/CAPTURE.md), on Avalonia: the window, or --check.
//
//   ShimmerCapture                          the window
//   ShimmerCapture --check recorded         the check against the recorded sensor, every command
//   ShimmerCapture --check COM5 /dev/cu.X   the check on real units over Bluetooth Classic, leaving
//                                           out what changes them

using System;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using Avalonia;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Styling;
using Avalonia.Themes.Fluent;

namespace ShimmerCapture
{
    public static class Program
    {
        [STAThread]
        public static int Main(string[] args)
        {
#if WINDOWS
            // Windows' own Bluetooth stack: the scan, and each BLE device's link.
            var ble = new ShimmerResearch.HostCore.Ble.WinRtBle();
            Target.Ble = ble;
            CaptureModel.BleScan = duration => ble.ScanAsync(duration);
#endif
            if (args.Length > 0 && args[0] == "--check") return Check(args.Skip(1).ToArray()).GetAwaiter().GetResult();
            BuildAvaloniaApp().StartWithClassicDesktopLifetime(args);
            return 0;
        }

        public static AppBuilder BuildAvaloniaApp() =>
            AppBuilder.Configure<App>().UsePlatformDetect().WithInterFont().LogToTrace();

        /// <summary>The check on each device named: "recorded", a serial port, or (on Windows) a BLE address. 0 if nothing failed.</summary>
        private static async Task<int> Check(string[] names)
        {
            if (names.Length == 0) names = new[] { "recorded" };
            var failed = 0;
            foreach (var name in names)
            {
                var target = name == "recorded" ? Target.Recorded
                    : System.Text.RegularExpressions.Regex.IsMatch(name, "^([0-9A-Fa-f]{2}:){5}[0-9A-Fa-f]{2}$") ? new Target(name, Transport.Ble, name)
                    : new Target(Path.GetFileName(name), Transport.Classic, name);
                var folder = Path.Combine(CaptureModel.DefaultFolder(), "check");
                Console.WriteLine($"== {target.Name} ({target.Transport}), files in {folder}");
                var problems = await CaptureCheck.RunAsync(target, folder, changes: target.Transport == Transport.Recorded, say: Console.WriteLine);
                Console.WriteLine(problems.Count == 0 ? "== passed" : $"== {problems.Count} failed:\n  " + string.Join("\n  ", problems));
                failed += problems.Count;
            }
            return failed == 0 ? 0 : 1;
        }
    }

    public sealed class App : Application
    {
        public override void Initialize()
        {
            Styles.Add(new FluentTheme());
            RequestedThemeVariant = ThemeVariant.Default;
            Name = "Shimmer Capture";
        }

        public override void OnFrameworkInitializationCompleted()
        {
            if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop) desktop.MainWindow = new MainWindow(new CaptureModel(settingsFile: CaptureModel.DefaultSettingsFile()));
            base.OnFrameworkInitializationCompleted();
        }
    }
}
