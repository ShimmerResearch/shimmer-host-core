// BleLink and its update channel to bindings/HOST.md's rules, over a stand-in for a Shimmer's GATT
// server whose serial characteristic carries the recorded Shimmer3R's bytes (RecordedSensor), and
// whose OTA service answers as a healthy IF820: the serial service found among those offered, a
// discovery retried, writes cut to the MTU, onLost once and never after close, a whole session over
// it, the module updated (and a stalled link dropped and reconnected), one update per device.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using ShimmerResearch.LogAndStream;
using ShimmerResearch.LogAndStream.Ble;
using Xunit;

namespace ShimmerResearch.LogAndStream.Tests
{
    public class BleTests
    {
        private static string Trace(string name) => File.ReadAllText(Path.Combine(TraceReplayTests.Root, "conformance", "traces", name + ".trace"));

        private static FakeShimmer Shimmer3R(params string[] traces) =>
            new FakeShimmer(new RecordedSensor((traces.Length == 0 ? new[] { "if820_shimmer3r_v1_01_022", "shimmer3r_session" } : traces).Select(Trace)));

        private static byte[] Image(int n) => Enumerable.Range(0, n).Select(i => (byte)((i * 7 + 3) & 0xFF)).ToArray();

        private static async Task<T> Within<T>(Task<T> task, int ms = 20000)
        {
            if (await Task.WhenAny(task, Task.Delay(ms)) != task) throw new TimeoutException($"not done within {ms} ms");
            return await task;
        }

        [Fact]
        public async Task AWholeSessionRunsOverTheLinkTheSerialServiceFoundAmongThoseOffered()
        {
            using var shimmer = Shimmer3R();
            var link = new BleLink(shimmer, "E7:47:AA:7D:2F:31", "Shimmer3R-2F31-BLE");
            Assert.Equal("BLE", link.Description);
            await using var session = new ShimmerSession(link);
            var samples = 0;
            session.Sample += _ => Interlocked.Increment(ref samples);
            await Within(session.OpenAsync().ContinueWith(t => { t.GetAwaiter().GetResult(); return true; }));
            Assert.Equal(GattProfile.Shimmer3R, link.Profile);
            Assert.Equal("BLE, MTU 247", link.Description);
            Assert.Equal(ShimmerGatt.Shimmer3RMaxWrite, link.WriteSize);
            Assert.Equal(1, shimmer.FlowSubscriptions);
            await session.StartStreamingAsync();
            await Task.Delay(1000);
            Assert.True(samples > 20, $"{samples} samples in 1 s");
            await session.StopStreamingAsync();
            Assert.Equal(State.Ready, session.State);
        }

        [Fact]
        public async Task AShimmer3IsReachedThroughItsTransparentUart()
        {
            using var shimmer = Shimmer3R();
            shimmer.Shimmer3 = true;
            var link = new BleLink(shimmer, "00:06:66:00:3E:36");
            await link.OpenAsync(_ => { }, _ => { });
            Assert.Equal(GattProfile.Shimmer3, link.Profile);
            Assert.Equal(0, shimmer.FlowSubscriptions);
            await link.WriteAsync(new byte[] { 0x3F });
            Assert.Equal(ShimmerGatt.Shimmer3Write, shimmer.SerialWrites.Single().Characteristic);
            await link.CloseAsync();
        }

        [Fact]
        public async Task AWriteIsCutToWhatTheLinkCarriesInOrder()
        {
            using var shimmer = Shimmer3R();
            shimmer.Shimmer3 = true;
            shimmer.Mtu = 23;
            var link = new BleLink(shimmer, "00:06:66:00:3E:36");
            await link.OpenAsync(_ => { }, _ => { });
            Assert.Equal(GattProfile.Shimmer3, link.Profile);
            Assert.Equal(20, link.WriteSize);
            var bytes = Enumerable.Range(0, 50).Select(i => (byte)i).ToArray();
            await link.WriteAsync(bytes);
            Assert.Equal(new[] { 20, 20, 10 }, shimmer.SerialWrites.Select(w => w.Bytes.Length));
            Assert.Equal(bytes, shimmer.SerialWrites.SelectMany(w => w.Bytes));
            Assert.All(shimmer.SerialWrites, w => Assert.False(w.WithResponse));
            await link.CloseAsync();
        }

        [Theory]
        [InlineData(517)]
        [InlineData(247)]
        [InlineData(23)]
        public async Task AShimmer3RWriteGoesInPiecesItsModuleTakesWhateverTheMtu(int mtu)
        {
            // The IF820's module firmware v1.4.16.16 never answers a write of 64 bytes or more.
            Assert.True(ShimmerGatt.Shimmer3RMaxWrite < 64);
            using var shimmer = Shimmer3R();
            shimmer.Mtu = mtu;
            var link = new BleLink(shimmer, "E7:47:AA:7D:2F:31");
            await link.OpenAsync(_ => { }, _ => { });
            Assert.Equal(GattProfile.Shimmer3R, link.Profile);
            Assert.Equal(ShimmerGatt.Shimmer3RMaxWrite, link.WriteSize);
            var setInfomem = new byte[132];
            setInfomem[0] = 0x8C;
            setInfomem[1] = 128;
            for (var i = 4; i < setInfomem.Length; i++) setInfomem[i] = (byte)i;
            await link.WriteAsync(setInfomem);
            Assert.Equal(new[] { 20, 20, 20, 20, 20, 20, 12 }, shimmer.SerialWrites.Select(w => w.Bytes.Length));
            Assert.Equal(setInfomem, shimmer.SerialWrites.SelectMany(w => w.Bytes));
            await link.CloseAsync();
        }

        [Fact]
        public async Task AShimmer3WriteGoesWholeWhereTheLinkCarriesIt()
        {
            using var shimmer = Shimmer3R();
            shimmer.Shimmer3 = true;
            var link = new BleLink(shimmer, "00:06:66:00:3E:36");
            await link.OpenAsync(_ => { }, _ => { });
            Assert.Equal(244, link.WriteSize);
            await link.WriteAsync(new byte[132]);
            Assert.Equal(new[] { 132 }, shimmer.SerialWrites.Select(w => w.Bytes.Length));
            await link.CloseAsync();
        }

        [Fact]
        public async Task ADiscoveryWithheldIsTriedAgainAndOneThatNeverComesGivesUpSayingWhy()
        {
            using var shimmer = Shimmer3R();
            shimmer.WithheldConnections = 2;
            var tried = new List<string>();
            var link = new BleLink(shimmer, "E7:47:AA:7D:2F:31", retryMs: 50, log: tried.Add);
            await link.OpenAsync(_ => { }, _ => { });
            Assert.Equal(3, shimmer.Connections);
            Assert.Equal(2, tried.Count);
            Assert.Equal(2, shimmer.Disconnections); // each failed attempt closed

            using var never = Shimmer3R();
            never.WithheldConnections = int.MaxValue;
            var gives = new BleLink(never, "E7:47:AA:7D:2F:31", openTimeoutMs: 300, retryMs: 50);
            var e = await Assert.ThrowsAsync<IOException>(() => gives.OpenAsync(_ => { }, _ => { }));
            Assert.Contains("neither serial service is offered", e.Message);
        }

        [Fact]
        public async Task OnLostComesOnceForALinkThatDropsAndNeverAfterClose()
        {
            using var shimmer = Shimmer3R();
            var link = new BleLink(shimmer, "E7:47:AA:7D:2F:31");
            var lost = new List<string>();
            await link.OpenAsync(_ => { }, why => { lock (lost) lost.Add(why); });
            shimmer.Current!.DropFromTheDevice();
            shimmer.Current!.DropFromTheDevice();
            await Task.Delay(50);
            lock (lost) Assert.Equal(new[] { "the BLE link was lost" }, lost);
            await Assert.ThrowsAsync<IOException>(() => link.WriteAsync(new byte[] { 1 }));

            using var other = Shimmer3R();
            var closed = new BleLink(other, "E7:47:AA:7D:2F:31");
            var lostAfterClose = 0;
            await closed.OpenAsync(_ => { }, _ => Interlocked.Increment(ref lostAfterClose));
            await closed.CloseAsync();
            await closed.CloseAsync();
            other.Current!.DropFromTheDevice();
            await Task.Delay(50);
            Assert.Equal(0, lostAfterClose);
            await Assert.ThrowsAsync<InvalidOperationException>(() => closed.OpenAsync(_ => { }, _ => { }));
        }

        [Fact]
        public async Task TheModuleIsUpdatedOverTheChannelEachWriteWithResponseAndTheSessionThenEnds()
        {
            using var shimmer = Shimmer3R();
            await using var session = new ShimmerSession(new BleLink(shimmer, "E7:47:AA:7D:2F:31"));
            string? ended = null;
            session.Ended += why => ended = why;
            await Within(session.OpenAsync().ContinueWith(t => { t.GetAwaiter().GetResult(); return true; }));
            var r = await Within(session.UpdateModuleAsync(Image(1300)));
            Assert.True(r.Complete, r.Message);
            Assert.Equal((512, If820Service.Plain), (r.Chunk, r.Service));
            Assert.Equal(Image(1300), shimmer.Received);
            Assert.All(shimmer.OtaWrites, w => Assert.True(w.WithResponse));
            await Task.Delay(300);
            Assert.Equal("the BLE link was lost", ended);
            Assert.Equal(0, shimmer.ControlPointSubscribers);
        }

        [Fact]
        public async Task ALinkThatStallsOnLargeWritesIsDroppedAndReconnectedAndTheUpdateFinishesAt63Bytes()
        {
            using var shimmer = Shimmer3R();
            shimmer.StallsOver = 63;
            await using var session = new ShimmerSession(new BleLink(shimmer, "E7:47:AA:7D:2F:31"));
            await Within(session.OpenAsync().ContinueWith(t => { t.GetAwaiter().GetResult(); return true; }));
            var r = await Within(session.UpdateModuleAsync(Image(300)), 40000);
            Assert.True(r.Complete, r.Message);
            Assert.Equal(63, r.Chunk);
            Assert.Equal(2, shimmer.Connections);
            Assert.Equal(Image(300), shimmer.Received);
            Assert.Equal(0, shimmer.ControlPointSubscribers);
        }

        [Fact]
        public async Task ADeviceWithoutTheServiceSaysSoAndOneUpdateRunsPerDevice()
        {
            using var plain = Shimmer3R();
            plain.HasOta = false;
            var link = new BleLink(plain, "C4:1C:09:39:9A:3F");
            await link.OpenAsync(_ => { }, _ => { });
            var e = await Assert.ThrowsAsync<UpdateChannelException>(() => link.ModuleUpdate()!.OpenAsync(_ => { }, () => { }));
            Assert.False(e.Transient);
            Assert.Contains("no Bluetooth module update service", e.Message);
            await link.CloseAsync();

            using var shimmer = Shimmer3R();
            var first = new BleLink(shimmer, "E7:47:AA:7D:2F:32");
            await first.OpenAsync(_ => { }, _ => { });
            var a = first.ModuleUpdate()!;
            Assert.Equal(If820Service.Plain, await a.OpenAsync(_ => { }, () => { }));
            var b = first.ModuleUpdate()!;
            var busy = await Assert.ThrowsAsync<UpdateChannelException>(() => b.OpenAsync(_ => { }, () => { }));
            Assert.False(busy.Transient);
            await a.CloseAsync();
            Assert.Equal(If820Service.Plain, await b.OpenAsync(_ => { }, () => { }));
            await b.CloseAsync();
            await first.CloseAsync();
        }

        // --- The stand-in ----------------------------------------------------------------------------

        /// <summary>A Shimmer's GATT server: its serial service carries a RecordedSensor's bytes; its OTA service answers as a healthy IF820.</summary>
        private sealed class FakeShimmer : IBleCentral, IDisposable
        {
            private readonly RecordedSensor _sensor;
            private readonly object _gate = new object();
            private readonly List<byte> _received = new List<byte>();
            private uint _size;

            public FakeShimmer(RecordedSensor sensor)
            {
                _sensor = sensor;
                _sensor.OpenAsync(bytes => Current?.Notify(Serial.Service, Serial.Notify, bytes), _ => { }).GetAwaiter().GetResult();
            }

            public bool Shimmer3 { get; set; }
            public int Mtu { get; set; } = 247;
            public bool HasOta { get; set; } = true;
            public int WithheldConnections { get; set; }
            /// <summary>Data writes longer than this never complete: a link that stalls on large writes.</summary>
            public int? StallsOver { get; set; }
            public int Connections { get; private set; }
            public int Disconnections { get; set; }
            public int FlowSubscriptions { get; set; }
            public FakeConnection? Current { get; private set; }
            public List<(Guid Characteristic, byte[] Bytes, bool WithResponse)> SerialWrites { get; } = new List<(Guid, byte[], bool)>();
            public List<(Guid Characteristic, byte[] Bytes, bool WithResponse)> OtaWrites { get; } = new List<(Guid, byte[], bool)>();
            public byte[] Received { get { lock (_gate) return _received.ToArray(); } }
            public int ControlPointSubscribers => Current?.Subscribed(ShimmerGatt.If820ControlPoint) ?? 0;

            public GattProfile Serial => Shimmer3 ? GattProfile.Shimmer3 : GattProfile.Shimmer3R;

            public Task<IBleConnection> ConnectAsync(string address, CancellationToken cancellationToken = default)
            {
                Connections++;
                var services = new List<Guid>();
                if (Connections > WithheldConnections) services.Add(Serial.Service);
                if (HasOta && !Shimmer3) services.Add(ShimmerGatt.If820UpdateService);
                Current = new FakeConnection(this, services);
                return Task.FromResult<IBleConnection>(Current);
            }

            public void Dispose() => _sensor.Dispose();

            internal Task Write(FakeConnection c, Guid service, Guid characteristic, byte[] value, bool withResponse)
            {
                if (service == Serial.Service)
                {
                    lock (_gate) SerialWrites.Add((characteristic, value, withResponse));
                    return _sensor.WriteAsync(value);
                }
                lock (_gate) OtaWrites.Add((characteristic, value, withResponse));
                if (characteristic == ShimmerGatt.If820Data)
                {
                    if (StallsOver != null && value.Length > StallsOver) return new TaskCompletionSource<bool>().Task;
                    lock (_gate) _received.AddRange(value);
                    return Task.Delay(2);
                }
                var command = value[0];
                int? status = 0;
                lock (_gate)
                {
                    if (command == 2) { _size = BitConverter.ToUInt32(value, 1); _received.Clear(); }
                    else if (command == 3) status = _received.Count == _size && Crc32(_received.ToArray()) == BitConverter.ToUInt32(value, 1) ? 0 : 3;
                    else if (command == 7) status = null;
                }
                if (status != null)
                {
                    _ = Task.Run(async () =>
                    {
                        await Task.Delay(5);
                        c.Notify(service, ShimmerGatt.If820ControlPoint, new[] { (byte)status.Value });
                        // The module restarts on its new image, dropping the link.
                        if (command == 3 && status == 0) { await Task.Delay(50); c.DropFromTheDevice(); }
                    });
                }
                return Task.Delay(2);
            }

            private static uint Crc32(byte[] bytes)
            {
                var crc = 0xFFFFFFFFu;
                foreach (var b in bytes)
                {
                    crc ^= b;
                    for (var k = 0; k < 8; k++) crc = (crc & 1) != 0 ? (crc >> 1) ^ 0xEDB88320u : crc >> 1;
                }
                return crc ^ 0xFFFFFFFFu;
            }
        }

        private sealed class FakeConnection : IBleConnection
        {
            private readonly FakeShimmer _shimmer;
            private readonly Dictionary<Guid, Action<byte[]>> _subscriptions = new Dictionary<Guid, Action<byte[]>>();
            private bool _connected = true;

            public FakeConnection(FakeShimmer shimmer, IReadOnlyCollection<Guid> services) { _shimmer = shimmer; Services = services; }

            public IReadOnlyCollection<Guid> Services { get; }
            public int Mtu => _shimmer.Mtu;
            public int MaxWriteWithoutResponse(Guid service, Guid characteristic) => 0;
            public bool IsConnected => _connected;
            public double? ConnectionIntervalMs => null;
            public event Action? Disconnected;

            public int Subscribed(Guid characteristic) { lock (_subscriptions) return _subscriptions.ContainsKey(characteristic) ? 1 : 0; }

            public Task SubscribeAsync(Guid service, Guid characteristic, Action<byte[]> onValue)
            {
                if (!Services.Contains(service)) return Task.FromException(new IOException("no such service"));
                if (characteristic == ShimmerGatt.Shimmer3RRxFlow) _shimmer.FlowSubscriptions++;
                lock (_subscriptions) _subscriptions[characteristic] = onValue;
                return Task.CompletedTask;
            }

            public Task UnsubscribeAsync(Guid service, Guid characteristic)
            {
                lock (_subscriptions) _subscriptions.Remove(characteristic);
                return Task.CompletedTask;
            }

            public Task WriteAsync(Guid service, Guid characteristic, byte[] value, bool withResponse) =>
                _connected ? _shimmer.Write(this, service, characteristic, value, withResponse) : Task.FromException(new IOException("not connected"));

            public Task DisconnectAsync()
            {
                if (_connected) _shimmer.Disconnections++;
                _connected = false;
                lock (_subscriptions) _subscriptions.Clear();
                return Task.CompletedTask;
            }

            public void Dispose() { }

            public void Notify(Guid service, Guid characteristic, byte[] value)
            {
                Action<byte[]>? on;
                lock (_subscriptions) _subscriptions.TryGetValue(characteristic, out on);
                if (_connected) on?.Invoke(value);
            }

            /// <summary>The device goes: out of range, or the module restarting.</summary>
            public void DropFromTheDevice()
            {
                if (!_connected) return;
                _connected = false;
                lock (_subscriptions) _subscriptions.Clear();
                Disconnected?.Invoke();
            }
        }
    }
}
