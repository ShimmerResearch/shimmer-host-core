// The HIL's USB items (hil/SPEC.md) through the C# binding's DockProtocol, over a serial port:
// usb.reads by default, and usb.config_write only with --write. Writes hil/out/<time>-csharp/report.json.
//
//     dotnet run --project hil/csharp-usb/CSharpUsbHil.csproj -- <USB serial port> [--write]
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text.Json;
using System.Threading.Channels;
using System.Threading.Tasks;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.LogAndStream;

if (args.Length is < 1 or > 2 || (args.Length == 2 && args[1] != "--write"))
{
    Console.Error.WriteLine("Usage: CSharpUsbHil <USB serial port> [--write]");
    return 2;
}
var port = args[0];
var write = args.Length == 2;
var started = DateTime.Now;
var results = new List<Dictionary<string, object?>>();
string? identity = null;
var platform = "";

void Record(string id, List<string> problems, string passNote)
{
    var status = problems.Count == 0 ? "pass" : "fail";
    var note = $"{port} usb: " + (problems.Count == 0 ? passNote : string.Join("; ", problems));
    Console.WriteLine($"{status.ToUpperInvariant(),-11} {id}  {note}");
    results.Add(new() { ["id"] = id, ["status"] = status, ["runs"] = 1, ["note"] = note.Length > 2000 ? note[..2000] : note });
}

// usb.reads: the handshake, then each read.
var reads = new List<string>();
UsbBench? bench = null;
try
{
    bench = new UsbBench(port);
    await bench.Open();
    identity = bench.Identity;
    platform = bench.Protocol.DeviceIdentity?.HardwareVersion == 10 ? "shimmer3r" : "shimmer3";
    Console.WriteLine($"READY: {identity}, configuration {bench.Protocol.ConfigurationBytes.Length} bytes");
    await bench.Request(() => bench.Protocol.ReadBattery(), DockRequest.ReadBattery);
    await bench.Request(() => bench.Protocol.ReadRealTimeClock(), DockRequest.ReadRealTimeClock);
    await bench.Request(() => bench.Protocol.ReadBluetoothModuleVersion(), DockRequest.ReadBluetoothModuleVersion);
    await bench.Request(() => bench.Protocol.ReadConfiguration(), DockRequest.ReadConfiguration);
}
catch (Exception error)
{
    reads.Add(error.Message);
}
Record("usb.reads", reads, "battery, clock, Bluetooth module and configuration read");

// usb.config_write, only with --write. The write and the restore each report their own failure.
if (write)
{
    var problems = new List<string>();
    if (reads.Count > 0 || bench is null)
        problems.Add("not run: usb.reads failed, so nothing was written");
    else
        bench = await WriteAndRestore(bench, problems);
    Record("usb.config_write", problems, "rtc_error_leds toggled, read back, restored, and read again on a fresh link");
}
if (bench is not null) await bench.DisposeAsync();

// The report: hil/SPEC.md's format.
var root = Path.GetFullPath(Path.Combine(Path.GetDirectoryName(SourceFile())!, "..", ".."));
var outDir = Path.Combine(root, "hil", "out", $"{started:yyyyMMdd-HHmmss}-csharp");
Directory.CreateDirectory(outDir);
string libraryVersion;
uint? abi = null;
try { libraryVersion = Library.Version; abi = Library.AbiVersion; } catch (Exception e) { libraryVersion = e.Message; }
var report = new Dictionary<string, object?>
{
    ["schema"] = "shimmer-host-core-hil-report/1",
    ["kind"] = "automated",
    ["binding"] = "csharp",
    ["subject"] = "shimmer-host-core: the C# binding's DockProtocol over USB",
    ["commit"] = Commit(root),
    ["library"] = new Dictionary<string, object?> { ["version"] = libraryVersion, ["abi"] = abi },
    ["os"] = RuntimeInformation.OSDescription,
    ["bench"] = "unnamed",
    ["operator"] = "",
    ["created"] = DateTime.UtcNow.ToString("yyyy-MM-ddTHH:mm:ssZ"),
    ["duration_s"] = (int)Math.Round((DateTime.Now - started).TotalSeconds),
    ["units"] = new[]
    {
        new Dictionary<string, object?> { ["name"] = port, ["platform"] = platform, ["transports"] = new[] { "usb" }, ["identity"] = identity },
    },
    ["results"] = results.OrderBy(r => (string)r["id"]!, StringComparer.Ordinal).ToList(),
};
var reportPath = Path.Combine(outDir, "report.json");
File.WriteAllText(reportPath, JsonSerializer.Serialize(report, new JsonSerializerOptions { WriteIndented = true }) + "\n");
Console.WriteLine($"report: {reportPath}");
return results.Any(r => (string)r["status"]! == "fail") ? 1 : 0;

// Toggles rtc_error_leds, reads it back, restores it whatever happened, and reads it again on a
// fresh link. Returns the bench left open, for the caller to close.
async Task<UsbBench> WriteAndRestore(UsbBench b, List<string> problems)
{
    const string key = "rtc_error_leds";
    var original = b.Protocol.ConfigurationBytes;
    long old;
    byte[] edited;
    using (var config = b.Protocol.EditConfiguration())
    {
        if (config is null)
        {
            problems.Add("no editable configuration");
            return b;
        }
        old = config.Get(key);
        if (old is not (0 or 1))
        {
            problems.Add($"{key} is {old}, not an on/off setting");
            return b;
        }
        config.Set(key, 1 - old);
        edited = config.Bytes;
    }
    if (UsbBench.WritableDifferences(original, edited).Count != 1)
    {
        problems.Add("the edit changed more than one byte");
        return b;
    }
    try
    {
        await b.Request(() => b.Protocol.WriteConfiguration(edited), DockRequest.WriteConfiguration);
        b.Verify(edited, 1 - old);
        Console.WriteLine("Temporary setting read back");
    }
    catch (Exception error)
    {
        problems.Add($"write: {error.Message}");
    }
    // The restore runs whatever the write did: firmware can store a write whose result is lost.
    try
    {
        if (b.Lost)
        {
            await b.DisposeAsync();
            b = new UsbBench(port);
            await b.Open();
        }
        await b.Request(() => b.Protocol.WriteConfiguration(original), DockRequest.WriteConfiguration);
        b.Verify(original, old);
        Console.WriteLine("Original setting restored");
    }
    catch (Exception error)
    {
        problems.Add($"restore: {error.Message}; check the unit's configuration by hand");
    }
    // A fresh link reads what the unit kept.
    try
    {
        await b.DisposeAsync();
        b = new UsbBench(port);
        await b.Open();
        b.Verify(original, old);
        Console.WriteLine("Fresh configuration read verified");
    }
    catch (Exception error)
    {
        problems.Add($"fresh read: {error.Message}");
    }
    return b;
}

static string SourceFile([CallerFilePath] string path = "") => path;

static string Commit(string root)
{
    string Git(params string[] a)
    {
        var info = new ProcessStartInfo("git") { RedirectStandardOutput = true, RedirectStandardError = true };
        info.ArgumentList.Add("-C");
        info.ArgumentList.Add(root);
        foreach (var x in a) info.ArgumentList.Add(x);
        using var p = Process.Start(info)!;
        var output = p.StandardOutput.ReadToEnd().Trim();
        p.WaitForExit();
        return p.ExitCode == 0 ? output : throw new Exception("git failed");
    }
    try
    {
        return Git("rev-parse", "HEAD") + (Git("status", "--porcelain", "--untracked-files=no") == "" ? "" : "+dirty");
    }
    catch
    {
        return "unknown";
    }
}

sealed class UsbBench : IAsyncDisposable
{
    readonly SerialLink link;
    readonly Channel<byte[]> incoming = System.Threading.Channels.Channel.CreateUnbounded<byte[]>();
    readonly List<Event> events = new();
    bool disposed;
    public DockProtocol Protocol { get; } = new();
    /// <summary>The library's INITIALISED text: the hardware and the firmware.</summary>
    public string? Identity { get; private set; }
    /// <summary>The link was lost: the link completed the incoming channel.</summary>
    public bool Lost => incoming.Reader.Completion.IsCompleted;

    public UsbBench(string port) => link = new SerialLink(port, "Shimmer USB");

    public async Task Open()
    {
        await link.OpenAsync(bytes => incoming.Writer.TryWrite(bytes), reason => incoming.Writer.TryComplete(new Exception(reason)));
        await Apply(Protocol.Connect());
        await RunUntil(() => Protocol.State == State.Ready, 15);
    }

    public async Task Request(Func<Output> call, DockRequest request)
    {
        var before = events.Count;
        await Apply(call());
        await RunUntil(() => events.Skip(before).Any(e => DockResult.Of(e)?.Request == request), 15);
        var result = DockResult.Of(events.Skip(before).Last(e => DockResult.Of(e)?.Request == request))!;
        Console.WriteLine($"{request}: {result.Outcome}; {result.Message}");
        if (!result.Complete) throw new Exception($"{request}: {result.Message}");
    }

    async Task Apply(Output output)
    {
        foreach (var bytes in output.Writes) await link.WriteAsync(bytes);
        events.AddRange(output.Events);
        foreach (var e in output.Events)
        {
            if (e.Type == EventType.Initialised) Identity = e.Message;
            if (e.Type == EventType.Error) throw new Exception(e.Message);
        }
    }

    async Task RunUntil(Func<bool> done, int seconds)
    {
        var end = DateTime.UtcNow.AddSeconds(seconds);
        while (!done())
        {
            while (incoming.Reader.TryRead(out var bytes)) await Apply(Protocol.Receive(bytes));
            if (done()) return;
            // A lost link completes the channel, with its reason: fail now, rather than wait out
            // the timeout.
            var completion = incoming.Reader.Completion;
            if (completion.IsCompleted)
            {
                var why = completion.Exception?.InnerException?.Message ?? "the port closed";
                throw new Exception($"the USB link was lost: {why}");
            }
            if (DateTime.UtcNow >= end) throw new TimeoutException($"no USB response in {seconds} s");
            var deadline = Protocol.NextDeadline;
            if (deadline is not null && Library.MonotonicMs() >= deadline) await Apply(Protocol.Tick());
            if (Protocol.State == State.Failed) throw new Exception("USB protocol failed");
            await Task.Delay(10);
        }
    }

    public void Verify(byte[] expected, long value)
    {
        var differ = WritableDifferences(expected, Protocol.ConfigurationBytes);
        if (differ.Count != 0) throw new Exception($"the read-back differs at byte(s) {string.Join(", ", differ)}");
        using var config = Protocol.EditConfiguration() ?? throw new Exception("no configuration after the write");
        var got = config.Get("rtc_error_leds");
        if (got != value) throw new Exception($"rtc_error_leds reads back {got}, not {value}");
    }

    /// <summary>The bytes that differ, leaving out the bit the firmware owns: hil/SPEC.md, the
    /// byte-230 rule. Bytes of another length differ as a whole: [-1].</summary>
    public static List<int> WritableDifferences(byte[] expected, byte[] actual)
    {
        if (expected.Length != actual.Length) return new List<int> { -1 };
        return Enumerable.Range(0, expected.Length)
            .Where(i => ((expected[i] ^ actual[i]) & (i == 230 ? 0xFE : 0xFF)) != 0).ToList();
    }

    public async ValueTask DisposeAsync()
    {
        if (disposed) return;
        disposed = true;
        try { await link.CloseAsync(); } catch (Exception e) { Console.Error.WriteLine($"while closing the link: {e.Message}"); }
        Protocol.Dispose();
    }
}
