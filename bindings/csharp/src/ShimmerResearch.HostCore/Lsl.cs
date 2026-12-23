using System;
using System.Collections.Generic;
using ShimmerResearch.HostCore.Interop;

namespace ShimmerResearch.HostCore
{
    /// <summary>One channel of an LSL <see cref="StreamDescription"/> (C ABI 51).</summary>
    /// <param name="Index">The channel's column in a LogAndStreamProtocol's <c>Channels</c>: the calibrated one of this name.</param>
    /// <param name="Label">The channel's name, the Java driver's.</param>
    /// <param name="Unit">Its unit; "no_units" for none (the outlet leaves it out of the metadata, as Consensys does).</param>
    /// <param name="Type">Its type: the GUI label of its sensor, as Consensys types it ("Low-Noise Accelerometer", "Gyroscope", "Battery Voltage", "GSR", "ECG", "Ext A7").</param>
    public sealed record StreamChannel(int Index, string Label, string Unit, string Type);

    /// <summary>
    /// The Lab Streaming Layer stream a connected device becomes (C ABI 51): its calibrated
    /// channels but the timing and host-side ones, named <c>Shimmer_XXXX</c> from the last four digits
    /// of its MAC address and typed <c>Sensor_Data</c> as Consensys names its streams, with the MAC as
    /// <see cref="SourceId"/>. Each channel has its label, unit and type; <see cref="Acquisition"/> is
    /// <c>desc/acquisition</c>'s fields in order: manufacturer, model, serial_number (the MAC) and the
    /// firmware.
    /// </summary>
    /// <remarks>
    /// The rules are the library's, so that every host publishes the same stream. Dispose it when
    /// done; an open <see cref="LslOutlet"/> does not depend on it.
    /// </remarks>
    public sealed class StreamDescription : IDisposable
    {
        private readonly StreamDescriptionHandle _d;

        // A native handle is for one call at a time (docs/ARCHITECTURE.md): opening an outlet takes this, and so does Dispose.
        internal readonly object Gate = new();

        // A family's describe call makes one (LogAndStream.LslStream.Describe).
        internal StreamDescription(StreamDescriptionHandle d)
        {
            _d = d;
            Name = Utf8.Read(Native.shimmer_host_core_stream_description_name(d)) ?? "";
            Type = Utf8.Read(Native.shimmer_host_core_stream_description_type(d)) ?? "";
            SourceId = Utf8.Read(Native.shimmer_host_core_stream_description_source_id(d)) ?? "";
            NominalRate = Native.shimmer_host_core_stream_description_nominal_rate(d);
            var channels = new StreamChannel[Native.shimmer_host_core_stream_description_channel_count(d)];
            for (uint i = 0; i < channels.Length; i++)
                channels[i] = new StreamChannel(
                    Native.shimmer_host_core_stream_description_channel_index(d, i),
                    Utf8.Read(Native.shimmer_host_core_stream_description_channel_label(d, i)) ?? "",
                    Utf8.Read(Native.shimmer_host_core_stream_description_channel_unit(d, i)) ?? "",
                    Utf8.Read(Native.shimmer_host_core_stream_description_channel_type(d, i)) ?? "");
            Channels = channels;
            var acquisition = new KeyValuePair<string, string>[Native.shimmer_host_core_stream_description_acquisition_count(d)];
            for (uint i = 0; i < acquisition.Length; i++)
                acquisition[i] = new KeyValuePair<string, string>(
                    Utf8.Read(Native.shimmer_host_core_stream_description_acquisition_key(d, i)) ?? "",
                    Utf8.Read(Native.shimmer_host_core_stream_description_acquisition_value(d, i)) ?? "");
            Acquisition = acquisition;
        }

        /// <summary>The stream's name, e.g. "Shimmer_2F31".</summary>
        public string Name { get; }

        /// <summary>The stream's type, "Sensor_Data" unless given.</summary>
        public string Type { get; }

        /// <summary>The device's MAC address, upper case with no separators (the name where there is none).</summary>
        public string SourceId { get; }

        /// <summary>The stream's nominal sampling rate, in Hz.</summary>
        public double NominalRate { get; }

        public IReadOnlyList<StreamChannel> Channels { get; }

        /// <summary><c>desc/acquisition</c>'s fields, in order.</summary>
        public IReadOnlyList<KeyValuePair<string, string>> Acquisition { get; }

        internal StreamDescriptionHandle NativeHandle
        {
            get
            {
                if (_d.IsClosed) throw new ObjectDisposedException(nameof(StreamDescription));
                return _d;
            }
        }

        public void Dispose() { lock (Gate) _d.Dispose(); }
    }

    /// <summary>
    /// A stream's clock (C ABI 51): each sample's time on the device's clock, in seconds (the calibrated
    /// <c>Timestamp</c> channel is in milliseconds: divide by 1000) mapped to the host's, from when it arrived. The lower envelope of
    /// the arrival delays gives the line, and the device's drift against the host is fitted from blocks
    /// at least 10 s apart once they span 30 s. A stamp is never after its sample arrived (to within
    /// floating-point rounding). The one delay it cannot see is the link's shortest: every stamp is late
    /// by it, so two links differ by a constant.
    /// </summary>
    /// <remarks>One per stream. Its members take turns (one thread at a time, and <c>Dispose</c> waits for a call in progress), so a callback and a shutdown may share it. All times are seconds. Dispose it when done.</remarks>
    public sealed class StreamClock : IDisposable
    {
        private readonly StreamClockHandle _c;
        private readonly object _gate = new();

        /// <summary>
        /// The defaults, which the bench runs used: blocks of 1 s, a window of 60 s, a drift fitted from
        /// blocks 10 s apart once they span 30 s and never beyond 500 ppm, a line rising at most 1 ms a
        /// second.
        /// </summary>
        public StreamClock()
        {
            Library.EnsureLoaded();
            _c = Native.shimmer_host_core_stream_clock_new();
            if (_c.IsInvalid) throw new OutOfMemoryException("the shimmer-host-core library could not make a stream clock");
        }

        /// <summary>
        /// The host's own settings. <paramref name="maxDrift"/> is a fraction (500e-6 is 500 ppm) and
        /// <paramref name="slew"/> seconds per second, <paramref name="warmupS"/> the device time a host holds a stream's first samples
        /// for (<see cref="WarmedUp"/>); those three may be 0, the others must be positive.
        /// </summary>
        /// <exception cref="ArgumentException">For a setting that is not.</exception>
        public StreamClock(double windowS, double blockS, double minBaselineS, double fitSpanS, double maxDrift, double slew, double warmupS)
        {
            Library.EnsureLoaded();
            _c = Native.shimmer_host_core_stream_clock_new_with_params(windowS, blockS, minBaselineS, fitSpanS, maxDrift, slew, warmupS);
            if (_c.IsInvalid)
                throw new ArgumentException("a clock's settings are positive numbers (drift, slew and warm-up may be 0) that can fit: a block no longer than the window and at most 1000 to it, a fit span and two blocks no longer than the window, a baseline no longer than the span, a drift below 1");
        }

        /// <summary>
        /// A sample's time on the host's clock: <paramref name="deviceS"/> its time on the device's
        /// clock, <paramref name="arrivalS"/> when it arrived, on the host's. Never after
        /// <paramref name="arrivalS"/>, to within rounding. A device time more than a second before the
        /// last starts the clock afresh. NaN if either time is not finite, or the two are too far apart to keep the delay between them (nothing is learned from it).
        /// </summary>
        public double Stamp(double deviceS, double arrivalS)
        {
            lock (_gate) return Native.shimmer_host_core_stream_clock_stamp(Clock, deviceS, arrivalS);
        }

        /// <summary>
        /// The LSL clock offset in milliseconds, 0 by default: taken off every stamp, to remove a link's
        /// constant delay (the device's own latency, which the clock cannot see), measured against a
        /// reference. It moves stamps earlier only, so a stamp is still never after its sample arrived; the fit
        /// is untouched and a reset keeps it. ArgumentOutOfRangeException unless it is finite and
        /// from 0 to 10000.
        /// </summary>
        public double ClockOffsetMs
        {
            get { lock (_gate) return Native.shimmer_host_core_stream_clock_latency(Clock) * 1000.0; }
            set
            {
                lock (_gate)
                {
                    if (Native.shimmer_host_core_stream_clock_set_latency(Clock, value / 1000.0) != 0)
                        throw new ArgumentOutOfRangeException(nameof(value), "an LSL clock offset is a finite number of milliseconds from 0 to 10000");
                }
            }
        }

        /// <summary>What the last stamp added to the device's time (the clock offset taken off), in seconds; NaN before the first.</summary>
        public double Offset { get { lock (_gate) return Native.shimmer_host_core_stream_clock_offset(Clock); } }

        /// <summary>The device's clock against the host's, as fitted, in ppm (positive when the device's runs slow); 0 until the fit.</summary>
        public double DriftPpm { get { lock (_gate) return Native.shimmer_host_core_stream_clock_drift_ppm(Clock); } }

        /// <summary>
        /// The warm-up rule for an outlet: while this is false after a <see cref="Stamp"/>, hold the
        /// sample (its values, device time and arrival) instead of pushing it. The stamp that makes it
        /// true releases every sample held, that one included, each at its device time plus
        /// <see cref="Offset"/> as it is then, or at its arrival if that is sooner (the offset can have
        /// risen since: after a long gap, or with a warm-up of about five seconds or more). After that,
        /// push each at its own stamp. True once the warm-up (1 s of device time by default) has been
        /// stamped since the first sample or the last reset, always for a warm-up of 0. A device clock
        /// that goes back by more than a second from the highest time stamped since the last reset (small steps
        /// back add up) starts the clock afresh, and the warm-up with it.
        /// </summary>
        public bool WarmedUp { get { lock (_gate) return Native.shimmer_host_core_stream_clock_warmed_up(Clock) == 1; } }

        /// <summary>Forgets every sample: the next starts the clock.</summary>
        public void Reset() { lock (_gate) Native.shimmer_host_core_stream_clock_reset(Clock); }

        private StreamClockHandle Clock
        {
            get
            {
                if (_c.IsClosed) throw new ObjectDisposedException(nameof(StreamClock));
                return _c;
            }
        }

        public void Dispose() { lock (_gate) _c.Dispose(); }
    }

    /// <summary>
    /// An open LSL outlet for a <see cref="StreamDescription"/> (C ABI 51): float32
    /// channels, each with its label, unit (left out for "no_units") and type, and
    /// <c>desc/acquisition</c>. The stream is announced on the network from construction.
    /// </summary>
    /// <remarks>
    /// The outlet is liblsl's, in the shimmer-host-core library, and exists only in a library built
    /// with its <c>lsl-outlet</c> feature (<see cref="IsAvailable"/>). Its members take turns (one thread at a time,
    /// and <c>Dispose</c> waits for a call in progress), so a streaming callback and a shutdown may share it. Dispose it when done.
    /// </remarks>
    public sealed class LslOutlet : IDisposable
    {
        private readonly LslOutletHandle _o;
        private readonly object _gate = new();
        private readonly int _channels;

        /// <exception cref="NotSupportedException">Where the library was built without liblsl.</exception>
        /// <exception cref="InvalidOperationException">If liblsl refuses the stream.</exception>
        public LslOutlet(StreamDescription description)
        {
            if (description is null) throw new ArgumentNullException(nameof(description));
            if (!IsAvailable)
                throw new NotSupportedException("this shimmer-host-core library was built without LSL (the lsl-outlet feature)");
            _channels = description.Channels.Count;
            // Opening reads the description through its native handle: two threads opening from one description take turns.
            lock (description.Gate) _o = Native.shimmer_host_core_lsl_outlet_open(description.NativeHandle);
            if (_o.IsInvalid) throw new InvalidOperationException("liblsl refused the stream");
        }

        /// <summary>Whether the library can open an outlet.</summary>
        public static bool IsAvailable
        {
            get
            {
                Library.EnsureLoaded();
                return Native.shimmer_host_core_lsl_outlet_available() == 1;
            }
        }

        /// <summary>
        /// liblsl's clock in seconds, the one an outlet's timestamps are on. NaN in a library built
        /// without the <c>lsl-outlet</c> feature.
        /// </summary>
        public static double LocalClock()
        {
            Library.EnsureLoaded();
            return Native.shimmer_host_core_lsl_local_clock();
        }

        /// <summary>
        /// One sample: a value for each channel of the stream, in its order, stamped
        /// <paramref name="timestamp"/> on liblsl's clock (<see cref="LocalClock"/>), or 0 for "now".
        /// </summary>
        /// <exception cref="ArgumentException">For the wrong number of values, or a timestamp that is not a finite number or is -1 (liblsl replaces it with one deduced from the last sample).</exception>
        public void Push(double[] values, double timestamp = 0.0)
        {
            if (values is null) throw new ArgumentNullException(nameof(values));
            int code;
            lock (_gate)
            {
                if (_o.IsClosed) throw new ObjectDisposedException(nameof(LslOutlet));
                code = Native.shimmer_host_core_lsl_outlet_push(_o, values, (uint)values.Length, timestamp);
            }
            if (code == -2)
                throw new ArgumentException($"the stream has {_channels} channels, not {values.Length}", nameof(values));
            if (code == -1)
                throw new ArgumentException("the timestamp is not a finite number, or is -1, which liblsl replaces with one deduced from the last sample", nameof(timestamp));
            if (code != 0)
                throw new InvalidOperationException($"liblsl refused the sample ({code})");
        }

        /// <summary>Whether an inlet is connected to the stream.</summary>
        public bool HasConsumers { get { lock (_gate) return !_o.IsClosed && Native.shimmer_host_core_lsl_outlet_has_consumers(_o) == 1; } }

        /// <summary>Closes the stream.</summary>
        public void Dispose() { lock (_gate) _o.Dispose(); }
    }
}
