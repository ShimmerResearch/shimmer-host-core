using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Channels;
using System.Threading.Tasks;
using ShimmerResearch.LogAndStream;

if (args.Length is < 1 or > 2 || (args.Length == 2 && args[1] != "--write"))
{
    Console.Error.WriteLine("Usage: CSharpUsbHil <USB serial port> [--write]");
    return 2;
}

try
{
    await using var bench = new UsbBench(args[0]);
    await bench.Open();
    Console.WriteLine($"READY: hardware {bench.Protocol.DeviceIdentity?.HardwareVersion}, configuration {bench.Protocol.ConfigurationBytes.Length} bytes");
    await bench.Request(() => bench.Protocol.ReadBattery(), DockRequest.ReadBattery);
    await bench.Request(() => bench.Protocol.ReadRealTimeClock(), DockRequest.ReadRealTimeClock);
    await bench.Request(() => bench.Protocol.ReadBluetoothModuleVersion(), DockRequest.ReadBluetoothModuleVersion);
    await bench.Request(() => bench.Protocol.ReadConfiguration(), DockRequest.ReadConfiguration);
    Console.WriteLine("USB reads passed");
    if (args.Length == 2)
    {
        const string key = "rtc_error_leds";
        var original = bench.Protocol.ConfigurationBytes;
        using var config = bench.Protocol.EditConfiguration() ?? throw new Exception("No editable configuration");
        var old = config.Get(key);
        if (old is not (0 or 1)) throw new Exception("Unexpected RTC Error LEDs setting");
        config.Set(key, 1 - old);
        var edited = config.Bytes;
        if (UsbBench.Differences(original, edited).Count != 1) throw new Exception("Edit changed more than one byte");
        try
        {
            await bench.Request(() => bench.Protocol.WriteConfiguration(edited), DockRequest.WriteConfiguration);
            bench.Verify(edited, 1 - old);
            Console.WriteLine("Temporary setting read back");
        }
        finally
        {
            await bench.Request(() => bench.Protocol.WriteConfiguration(original), DockRequest.WriteConfiguration);
            bench.Verify(original, old);
            Console.WriteLine("Original setting restored");
        }
        await bench.Request(() => bench.Protocol.ReadConfiguration(), DockRequest.ReadConfiguration);
        bench.Verify(original, old);
        Console.WriteLine("Fresh configuration read verified");
    }
    return 0;
}
catch (Exception error)
{
    Console.Error.WriteLine($"FAIL: {error.Message}");
    return 1;
}

sealed class UsbBench : IAsyncDisposable
{
    readonly SerialLink link;
    readonly Channel<byte[]> incoming = System.Threading.Channels.Channel.CreateUnbounded<byte[]>();
    readonly List<Event> events = new();
    public DockProtocol Protocol { get; } = new();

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
        await RunUntil(() => events.Skip(before).Any(e => e.Dock?.Request == request), 15);
        var result = events.Skip(before).Last(e => e.Dock?.Request == request).Dock!;
        Console.WriteLine($"{request}: {result.Outcome}; {result.Message}");
        if (!result.Complete) throw new Exception($"{request}: {result.Message}");
    }

    async Task Apply(Output output)
    {
        foreach (var bytes in output.Writes) await link.WriteAsync(bytes);
        events.AddRange(output.Events);
        foreach (var e in output.Events)
            if (e.Type == EventType.Error) throw new Exception(e.Message);
    }

    async Task RunUntil(Func<bool> done, int seconds)
    {
        var end = DateTime.UtcNow.AddSeconds(seconds);
        while (!done())
        {
            if (DateTime.UtcNow >= end) throw new TimeoutException("USB response timed out");
            while (incoming.Reader.TryRead(out var bytes)) await Apply(Protocol.Receive(bytes));
            var deadline = Protocol.NextDeadline;
            if (deadline is not null && Library.MonotonicMs() >= deadline) await Apply(Protocol.Tick());
            if (Protocol.State == State.Failed) throw new Exception("USB protocol failed");
            await Task.Delay(10);
        }
    }

    public void Verify(byte[] expected, long value)
    {
        if (Differences(expected, Protocol.ConfigurationBytes).Count != 0) throw new Exception("Configuration read-back differs");
        using var config = Protocol.EditConfiguration() ?? throw new Exception("No configuration after write");
        if (config.Get("rtc_error_leds") != value) throw new Exception("RTC Error LEDs read-back differs");
    }

    public static List<int> Differences(byte[] expected, byte[] actual)
    {
        if (expected.Length != actual.Length) return new List<int> { -1 };
        return Enumerable.Range(0, expected.Length)
            .Where(i => ((expected[i] ^ actual[i]) & (i == 230 ? 0xFE : 0xFF)) != 0).ToList();
    }

    public async ValueTask DisposeAsync()
    {
        await link.CloseAsync();
        Protocol.Dispose();
    }
}
