// The HIL through the C# binding (README.md): the Python HIL's items, over BLE or Bluetooth Classic
// on Windows, on one unit. Prints PASS, FAIL or NOT_COVERED per item and writes
// hil/out/<time>-csharp/report.json, with a log per item in logs/. Exits 1 if an item failed, 2 for
// a usage error.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using ShimmerHil;
using ShimmerResearch.LogAndStream;
using ShimmerResearch.LogAndStream.Ble;
using static System.FormattableString;

CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;

Options options;
try
{
    options = Options.Parse(args);
}
catch (UsageException e)
{
    Console.Error.WriteLine($"{e.Message}\n{Options.Usage}");
    return 2;
}

var checkout = Report.Checkout(AppContext.BaseDirectory) ?? Directory.GetCurrentDirectory();
var started = DateTime.Now;
var startedUtc = DateTimeOffset.UtcNow;
var clock = System.Diagnostics.Stopwatch.StartNew();
var output = options.Out ?? Report.OutDirectory(checkout, started);
string libraryVersion;
uint abi;
try
{
    Library.EnsureLoaded();
    libraryVersion = Library.Version;
    abi = Library.AbiVersion;
}
catch (Exception e)
{
    Console.Error.WriteLine($"FAIL: the library: {e.Message}");
    return 1;
}
Console.WriteLine($"shimmer-logandstream {libraryVersion} (ABI {abi}), C# binding, {options.Transport}, unit {options.Unit}");

IBleCentral? ble = options.Transport == "ble" ? new WinRtBle() : null;
var report = new Report();
Target? target = null;
string? findProblem = null;
try
{
    target = await Targets.FindAsync(options, ble, m => Console.WriteLine($"  {m}"));
    Console.WriteLine($"  the unit: {target.Name} at {target.Address}");
}
catch (Exception e)
{
    findProblem = e.Message;
    Console.Error.WriteLine($"  {findProblem}");
}

var where = $"{options.Unit} {options.Transport}";
var first = true;
foreach (var item in Item.All)
{
    if (options.Items != null && !options.Items.Contains(item.Id)) continue;
    var why = item.NotRunBecause(options);
    if (why == null && target == null) why = $"the unit was not found: {findProblem}";
    if (why != null)
    {
        report.Record(item.Id, Status.NotCovered, $"{where}: {why}");
        Console.WriteLine($"\nNOT_COVERED  {item.Id}: {why}");
        continue;
    }
    if (!first) await System.Threading.Tasks.Task.Delay(TimeSpan.FromSeconds(options.SettleS));  // a unit takes a moment to accept the next link
    first = false;

    Console.WriteLine($"\n{item.Id} on {where}");
    var log = new List<string>();
    var itemClock = System.Diagnostics.Stopwatch.StartNew();
    void Say(string line)
    {
        lock (log) log.Add(Invariant($"{itemClock.Elapsed.TotalSeconds,8:F3}  {line}"));
        Console.WriteLine($"  {line}");
    }
    var run = new Run(options, target!, ble, Say);
    string status, note;
    try
    {
        var problems = await item.Body!(run);
        var notes = string.Join("; ", run.Notes);
        status = problems.Count == 0 ? Status.Pass : Status.Fail;
        note = problems.Count == 0 ? $"{where}: {notes}" : $"{where}: {string.Join("; ", problems)}{(notes.Length > 0 ? "; " + notes : "")}";
    }
    catch (Exception e)
    {
        var notes = string.Join("; ", run.Notes);
        status = Status.Fail;
        note = $"{where}: {e.Message}{(notes.Length > 0 ? "; " + notes : "")}";
    }
    report.Record(item.Id, status, note);
    Console.WriteLine($"  {status.ToUpperInvariant()}: {note}");
    var logs = Path.Combine(output, "logs");
    Directory.CreateDirectory(logs);
    string[] lines;
    lock (log) lines = log.ToArray();
    File.WriteAllText(Path.Combine(logs, $"{item.Id}-{Sanitise(options.Unit)}-{options.Transport}.log"), string.Join("\n", lines) + "\n");
}

var unit = new UnitInfo(options.Unit,
    Run.Platform ?? (options.Unit.StartsWith("Shimmer3R", StringComparison.OrdinalIgnoreCase) ? "shimmer3r" : "shimmer3"),
    Run.Mac ?? options.UnitMac ?? "", options.Transport, Run.Identity);
var libraryPath = Environment.GetEnvironmentVariable("SHIMMER_LOGANDSTREAM_LIBRARY");
if (string.IsNullOrEmpty(libraryPath))
{
    var built = Path.Combine(checkout, "target", "release", Library.FileName);
    libraryPath = File.Exists(built) ? built : null;
}
var json = report.ToJson(Report.Commit(checkout), libraryVersion, abi, libraryPath, options.Bench,
    Environment.GetEnvironmentVariable("USERNAME") ?? Environment.GetEnvironmentVariable("USER") ?? "",
    startedUtc, clock.Elapsed.TotalSeconds, unit);
Directory.CreateDirectory(output);
var path = Path.Combine(output, "report.json");
File.WriteAllText(path, Report.Text(json));

Console.WriteLine("\n======== shimmer-logandstream HIL (C#) ========");
foreach (var (id, status, _) in report.Results) Console.WriteLine($"{status.ToUpperInvariant(),-12} {id}");
Console.WriteLine($"report: {path}");
return report.Failed ? 1 : 0;

static string Sanitise(string name) => string.Concat(name.Select(c => char.IsLetterOrDigit(c) || c is '-' or '_' ? c : '_'));
