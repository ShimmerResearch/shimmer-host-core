// One link to the unit, through the binding's ShimmerSession: what hil/host.py does for the Python
// binding. The session runs the protocol (bytes in, writes out, ticks at the deadlines); this keeps
// what the checks need from its events and samples.

using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.Ble;
using ShimmerResearch.HostCore.LogAndStream;

namespace ShimmerHil
{
    public sealed class Host : IAsyncDisposable
    {
        private readonly object _gate = new();
        private readonly List<Event> _events = new();
        private readonly Action<string> _say;
        private StreamRecord? _stream;
        private int _ts = -1;
        private int _tsMs = -1;
        private int[]? _accel;

        private Host(ShimmerSession session, Action<string> say)
        {
            Session = session;
            _say = say;
            session.EventReceived += OnEvent;
            session.Sample += OnSample;
            session.Ended += why => say($"the session ended: {why}");
        }

        public ShimmerSession Session { get; }

        /// <summary>What closing the link said, if it did not close cleanly.</summary>
        public string? CloseProblem { get; private set; }

        /// <summary>"shimmer3r" or "shimmer3", from the handshake's hardware version (10 is a Shimmer3R).</summary>
        public string Platform => Session.DeviceIdentity?.HardwareVersion == 10 ? "shimmer3r" : "shimmer3";

        /// <summary>The stream under way, if one is: what arrived before a stop that failed.</summary>
        public StreamRecord? PartialStream { get { lock (_gate) return _stream; } }

        public int EventCount { get { lock (_gate) return _events.Count; } }

        public List<Event> EventsFrom(int index) { lock (_gate) return _events.Skip(index).ToList(); }

        /// <summary>
        /// A fresh link and session, through the handshake. A link that does not open is tried again after a
        /// pause, as the Python host does: Windows can hold a closed link for a few seconds, and a Shimmer
        /// takes one link at a time.
        /// </summary>
        public static async Task<Host> OpenAsync(Target target, IBleCentral? ble, Action<string> say, int attempts = 3, double retryAfterS = 3)
        {
            for (var attempt = 1; ; attempt++)
            {
                var host = new Host(new ShimmerSession(target.CreateLink(ble, m => say($"link: {m}"))), say);
                try
                {
                    await host.Session.OpenAsync().ConfigureAwait(false);
                    host.Index();
                    say($"READY: {host.Session.Identity}");
                    return host;
                }
                catch (ShimmerSessionException e) when (e.InnerException != null && attempt < attempts)
                {
                    await host.DisposeAsync().ConfigureAwait(false);
                    say($"the link did not open ({e.Message}); again in {retryAfterS:0.#} s");
                    await Task.Delay(TimeSpan.FromSeconds(retryAfterS)).ConfigureAwait(false);
                }
                catch
                {
                    await host.DisposeAsync().ConfigureAwait(false);
                    throw;
                }
            }
        }

        private void Index()
        {
            var ts = Session.ChannelIndex("Timestamp", Format.Raw);
            var tsMs = Session.ChannelIndex("Timestamp", Format.Calibrated);
            var names = Session.Channels.Select(c => c.Name).ToHashSet();
            int[]? accel = null;
            foreach (var kind in new[] { "LN", "WR" })
            {
                var axes = new[] { "X", "Y", "Z" }.Select(a => $"Accel_{kind}_{a}").ToArray();
                if (axes.All(names.Contains))
                {
                    accel = axes.Select(a => Session.ChannelIndex(a, Format.Calibrated)).ToArray();
                    break;
                }
            }
            lock (_gate)
            {
                _ts = ts;
                _tsMs = tsMs;
                _accel = accel;
            }
        }

        private void OnEvent(Event e)
        {
            lock (_gate) _events.Add(e);
            if (e.Type is EventType.Error or EventType.Discarded or EventType.Battery or EventType.Status or EventType.LinkLost)
                _say($"{e.Type}: {e.Message}");
        }

        private void OnSample(IReadOnlyList<double> values)
        {
            var now = Library.MonotonicMs() / 1000.0;
            lock (_gate)
            {
                if (_stream == null || _ts < 0) return;
                _stream.Ticks.Add(values[_ts]);
                _stream.Arrived.Add(now);
                if (_accel != null) _stream.Accel.Add((values[_accel[0]], values[_accel[1]], values[_accel[2]]));
                if (_tsMs >= 0) _stream.CalibratedMs.Add(values[_tsMs]);
            }
        }

        /// <summary>Streams for <paramref name="seconds"/>; <paramref name="midway"/>, if given, is awaited halfway through.</summary>
        public async Task<StreamRecord> StreamForAsync(double seconds, Func<Task>? midway = null)
        {
            lock (_gate) _stream = new StreamRecord(Session.SamplingRate);
            await Session.StartStreamingAsync().ConfigureAwait(false);
            if (midway == null)
            {
                await Task.Delay(TimeSpan.FromSeconds(seconds)).ConfigureAwait(false);
            }
            else
            {
                await Task.Delay(TimeSpan.FromSeconds(seconds / 2)).ConfigureAwait(false);
                await midway().ConfigureAwait(false);
                await Task.Delay(TimeSpan.FromSeconds(seconds / 2)).ConfigureAwait(false);
            }
            await Session.StopStreamingAsync().ConfigureAwait(false);
            lock (_gate)
            {
                var stream = _stream!;
                _stream = null;
                return stream;
            }
        }

        /// <summary>Stops a stream and closes the link, whatever state the session reached: a link left open holds the unit.</summary>
        public async ValueTask DisposeAsync()
        {
            try
            {
                await Session.CloseAsync().ConfigureAwait(false);
            }
            catch (Exception e)
            {
                CloseProblem = e.Message;
                _say($"while closing the link: {e.Message}");
            }
        }
    }
}
