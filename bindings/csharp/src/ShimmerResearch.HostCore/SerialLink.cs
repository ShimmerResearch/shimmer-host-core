using System;
using System.IO;
using System.IO.Ports;
using System.Threading;
using System.Threading.Tasks;

namespace ShimmerResearch.HostCore
{
    /// <summary>
    /// A Shimmer3 or Shimmer3R over Bluetooth Classic: the serial port the operating system makes for a
    /// paired device (a COM port on Windows, <c>/dev/cu.&lt;name&gt;</c> on macOS, <c>/dev/rfcomm&lt;n&gt;</c> on
    /// Linux), as an <see cref="ILink"/>.
    /// </summary>
    /// <remarks>
    /// Both devices offer the serial port profile (SPP); pair the sensor with the computer first. The
    /// computer makes the Bluetooth connection as the port opens, so opening can take seconds, and
    /// fails if the sensor is off or holds another link. The protocol is the same as over BLE; only the
    /// bytes' path differs, and the library frames whatever chunks arrive.
    /// <code>
    /// await using var session = new ShimmerSession(new SerialLink("COM5"));
    /// await session.OpenAsync();
    /// </code>
    /// </remarks>
    public sealed class SerialLink : ILink
    {
        /// <summary>The baud rate is the serial port's, not the radio's: Bluetooth Classic ignores it.</summary>
        public const int BaudRate = 115200;

        /// <summary>Bluetooth Classic's serial port profile (SPP), which a Shimmer3 and a Shimmer3R both offer.</summary>
        public static readonly Guid SerialPortProfile = new Guid("00001101-0000-1000-8000-00805f9b34fb");

        private readonly Func<CancellationToken, Task<Stream>> _open;
        private readonly int _openTimeoutMs;
        private readonly object _gate = new object();
        private Stream? _stream;
        private bool _opened;
        private bool _closed;

        /// <summary>A serial port by its name, e.g. "COM5" or "/dev/cu.Shimmer3R-2F31".</summary>
        /// <param name="name">The device's name, for showing; the port's if not given.</param>
        /// <param name="openTimeoutMs">How long opening may take: the computer makes the Bluetooth connection then.</param>
        public SerialLink(string portName, string? name = null, int openTimeoutMs = 20000)
            : this(_ => Task.Run(() => OpenPort(portName)), name ?? portName, $"Classic, {portName}", openTimeoutMs) { }

        /// <summary>
        /// Any byte stream as a link: what <paramref name="open"/> gives once it has connected (a serial
        /// port's, a TCP bridge's, a test's). Reading it returns 0 at its end, which is a lost link.
        /// </summary>
        public SerialLink(Func<CancellationToken, Task<Stream>> open, string name, string description, int openTimeoutMs = 20000)
        {
            _open = open;
            Name = name;
            Description = description;
            _openTimeoutMs = openTimeoutMs;
        }

        /// <summary>The serial ports on this computer, by name.</summary>
        public static string[] PortNames() => SerialPort.GetPortNames();

        public string Name { get; }

        public string Description { get; }

        public async Task OpenAsync(Action<byte[]> onBytes, Action<string> onLost, CancellationToken cancellationToken = default)
        {
            lock (_gate)
            {
                if (_opened) throw new InvalidOperationException("a link is opened once");
                if (_closed) throw new InvalidOperationException("the link is closed");
                _opened = true;
            }
            using var timeout = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
            timeout.CancelAfter(_openTimeoutMs);
            var opening = _open(timeout.Token);
            var finished = await Task.WhenAny(opening, Task.Delay(Timeout.Infinite, timeout.Token)).ConfigureAwait(false);
            if (finished != opening)
            {
                // The port may still open later: close it then.
                _ = opening.ContinueWith(t => { if (t.Status == TaskStatus.RanToCompletion) t.Result.Dispose(); }, TaskScheduler.Default);
                cancellationToken.ThrowIfCancellationRequested();
                throw new TimeoutException($"the serial port did not open within {_openTimeoutMs / 1000.0} s");
            }
            var stream = await opening.ConfigureAwait(false);
            lock (_gate)
            {
                if (_closed)
                {
                    stream.Dispose();
                    throw new InvalidOperationException("the link was closed while it opened");
                }
                _stream = stream;
            }
            _ = Task.Run(() => ReadAsync(stream, onBytes, onLost));
        }

        public async Task WriteAsync(byte[] bytes)
        {
            Stream? stream;
            lock (_gate)
            {
                if (_closed) throw new IOException("the link is closed");
                stream = _stream ?? throw new InvalidOperationException("the link is not open");
            }
            await stream.WriteAsync(bytes, 0, bytes.Length).ConfigureAwait(false);
            await stream.FlushAsync().ConfigureAwait(false);
        }

        public Task CloseAsync()
        {
            Stream? stream;
            lock (_gate)
            {
                if (_closed) return Task.CompletedTask;
                _closed = true;
                stream = _stream;
            }
            // Still opening: OpenAsync sees it closed and closes the port.
            stream?.Dispose();
            return Task.CompletedTask;
        }

        /// <summary>A serial link has no Bluetooth module update channel: that is BLE's.</summary>
        public IUpdateChannel? ModuleUpdate() => null;

        private async Task ReadAsync(Stream stream, Action<byte[]> onBytes, Action<string> onLost)
        {
            var buffer = new byte[4096];
            string reason;
            try
            {
                while (true)
                {
                    var n = await stream.ReadAsync(buffer, 0, buffer.Length).ConfigureAwait(false);
                    if (n == 0) { reason = "the serial port closed"; break; }
                    lock (_gate) if (_closed) return;
                    var chunk = new byte[n];
                    Buffer.BlockCopy(buffer, 0, chunk, 0, n);
                    onBytes(chunk);
                }
            }
            catch (Exception e)
            {
                reason = $"the serial port failed: {e.Message}";
            }
            lock (_gate)
            {
                if (_closed) return;
                _closed = true;
            }
            stream.Dispose();
            onLost(reason);
        }

        private static Stream OpenPort(string portName)
        {
            var port = new SerialPort(portName, BaudRate)
            {
                // DTR and RTS asserted, as the Python host's serial port has them.
                DtrEnable = true,
                RtsEnable = true,
                ReadTimeout = Timeout.Infinite,
                WriteTimeout = 10000,
            };
            try
            {
                port.Open();
            }
            catch
            {
                port.Dispose();
                throw;
            }
            return new PortStream(port);
        }

        /// <summary>A port's stream that closes the port with it.</summary>
        private sealed class PortStream : Stream
        {
            private readonly SerialPort _port;
            private readonly Stream _inner;

            public PortStream(SerialPort port) { _port = port; _inner = port.BaseStream; }

            public override bool CanRead => true;
            public override bool CanSeek => false;
            public override bool CanWrite => true;
            public override long Length => throw new NotSupportedException();
            public override long Position { get => throw new NotSupportedException(); set => throw new NotSupportedException(); }
            public override void Flush() => _inner.Flush();
            public override Task FlushAsync(CancellationToken cancellationToken) => _inner.FlushAsync(cancellationToken);
            public override int Read(byte[] buffer, int offset, int count) => _inner.Read(buffer, offset, count);
            public override Task<int> ReadAsync(byte[] buffer, int offset, int count, CancellationToken cancellationToken) =>
                _inner.ReadAsync(buffer, offset, count, cancellationToken);
            public override void Write(byte[] buffer, int offset, int count) => _inner.Write(buffer, offset, count);
            public override Task WriteAsync(byte[] buffer, int offset, int count, CancellationToken cancellationToken) =>
                _inner.WriteAsync(buffer, offset, count, cancellationToken);
            public override long Seek(long offset, SeekOrigin origin) => throw new NotSupportedException();
            public override void SetLength(long value) => throw new NotSupportedException();

            protected override void Dispose(bool disposing)
            {
                if (disposing)
                {
                    try { _port.Close(); } catch { /* a port already gone */ }
                    _port.Dispose();
                }
                base.Dispose(disposing);
            }
        }
    }
}
