using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using ShimmerResearch.LogAndStream.Interop;

namespace ShimmerResearch.LogAndStream
{
    /// <summary>
    /// The core library: where it is found, and its versions.
    /// </summary>
    /// <remarks>
    /// <para>The library is looked for, in order: where the <c>SHIMMER_LOGANDSTREAM_LIBRARY</c>
    /// environment variable says (the file, or a directory holding it); where .NET looks for a native
    /// library (beside the application, or a NuGet package's <c>runtimes/&lt;rid&gt;/native</c>); and, in
    /// a checkout of the repository, the core's release build (<c>target/release</c>), found from this
    /// assembly's folder upwards. The first two need .NET (Core) 3.0 or later to apply the variable;
    /// on .NET Framework, the library goes beside the application.</para>
    /// <para>Every class here installs that search, and checks, on first use, that the library has the ABI version this binding
    /// declares (<see cref="Abi.Version"/>), since one of another version may lack functions it calls.</para>
    /// </remarks>
    public static class Library
    {
        /// <summary>The library's file name on this platform.</summary>
        public static string FileName =>
            RuntimeInformation.IsOSPlatform(OSPlatform.Windows) ? "shimmer_logandstream.dll"
            : RuntimeInformation.IsOSPlatform(OSPlatform.OSX) ? "libshimmer_logandstream.dylib"
            : "libshimmer_logandstream.so";

        private static readonly object Gate = new object();
        private static bool _checked;

        private static bool _resolving;

        /// <summary>Installs the library resolver, once, before the first call into the library.</summary>
        private static void InstallResolver()
        {
            if (_resolving) return;
            _resolving = true;
#if NET
            NativeLibrary.SetDllImportResolver(typeof(Library).Assembly, (name, assembly, searchPath) =>
            {
                if (name != Native.Lib) return IntPtr.Zero;
                var env = Environment.GetEnvironmentVariable("SHIMMER_LOGANDSTREAM_LIBRARY");
                if (!string.IsNullOrEmpty(env))
                {
                    var path = Directory.Exists(env) ? Path.Combine(env, FileName) : env;
                    return NativeLibrary.Load(path);
                }
                if (NativeLibrary.TryLoad(name, assembly, searchPath, out var handle)) return handle;
                var built = FindReleaseBuild();
                return built != null && NativeLibrary.TryLoad(built, out handle) ? handle : IntPtr.Zero;
            });
#endif
        }

#if NET

        /// <summary>The core's release build in the checkout this assembly was built in, if any.</summary>
        private static string? FindReleaseBuild()
        {
            var dir = Path.GetDirectoryName(typeof(Library).Assembly.Location);
            while (!string.IsNullOrEmpty(dir))
            {
                var candidate = Path.Combine(dir, "target", "release", FileName);
                if (File.Exists(candidate) && File.Exists(Path.Combine(dir, "Cargo.toml"))) return candidate;
                dir = Path.GetDirectoryName(dir);
            }
            return null;
        }
#endif

        /// <summary>The ABI version of the library loaded.</summary>
        public static uint AbiVersion
        {
            get
            {
                lock (Gate) InstallResolver();
                try
                {
                    return Native.shimmer_logandstream_abi_version();
                }
                catch (DllNotFoundException e)
                {
                    throw new DllNotFoundException(
                        $"the shimmer-logandstream library ({FileName}) was not found. Build it with " +
                        "'cargo build --release', put it beside the application, or set SHIMMER_LOGANDSTREAM_LIBRARY.", e);
                }
            }
        }

        /// <summary>The core library's version, e.g. "0.1.0".</summary>
        public static string Version
        {
            get { EnsureLoaded(); return Utf8.Read(Native.shimmer_logandstream_version()) ?? ""; }
        }

        /// <summary>Loads the library, and checks it has this binding's ABI version.</summary>
        /// <exception cref="DllNotFoundException">The library was not found.</exception>
        /// <exception cref="InvalidOperationException">It has another ABI version.</exception>
        public static void EnsureLoaded()
        {
            if (_checked) return;
            lock (Gate)
            {
                if (_checked) return;
                var abi = AbiVersion;
                if (abi != Abi.Version)
                    throw new InvalidOperationException(
                        $"the shimmer-logandstream library loaded has ABI version {abi}; this binding needs {Abi.Version}");
                _checked = true;
            }
        }

        /// <summary>Milliseconds on a clock that never jumps, for the <c>monotonicMs</c> arguments.</summary>
        public static long MonotonicMs() => (long)(Stopwatch.GetTimestamp() * 1000.0 / Stopwatch.Frequency);

        /// <summary>Milliseconds since the Unix epoch, for the <c>wallMs</c> arguments.</summary>
        public static long WallMs() => DateTimeOffset.UtcNow.ToUnixTimeMilliseconds();

        /// <summary>A call's return code: an internal failure, or another error, raised.</summary>
        internal static void Check(int code, string what)
        {
            if (code == Abi.ErrorInternal)
                throw new ShimmerLibraryException(
                    $"the shimmer-logandstream library failed internally; this {what} can no longer be used");
            if (code < 0)
                throw new ShimmerLibraryException($"the shimmer-logandstream library refused the call ({code})");
        }
    }

    /// <summary>
    /// The core refused a call outright (an argument it cannot take), or failed internally (a bug in
    /// the core; the object can no longer be used). Neither is a protocol failure, which is an ERROR
    /// event.
    /// </summary>
    public class ShimmerLibraryException : Exception
    {
        public ShimmerLibraryException(string message) : base(message) { }
    }

    /// <summary>
    /// A change the core refused (no such setting or sensor, a read-only setting, a value it does not
    /// take); the message is the core's reason, and nothing was changed.
    /// </summary>
    public class ShimmerRefusedException : ShimmerLibraryException
    {
        public ShimmerRefusedException(string message) : base(message) { }
    }

    /// <summary>Strings across the C ABI: UTF-8, NUL-terminated.</summary>
    internal static unsafe class Utf8
    {
        /// <summary>A string as a NUL-terminated UTF-8 byte array, to pass in.</summary>
        public static byte[] Z(string text)
        {
            var bytes = new byte[Encoding.UTF8.GetByteCount(text) + 1];
            Encoding.UTF8.GetBytes(text, 0, text.Length, bytes, 0);
            return bytes;
        }

        /// <summary>A string the core returned; null for NULL. Read it before the next call that replaces it.</summary>
        public static string? Read(IntPtr p)
        {
            if (p == IntPtr.Zero) return null;
            var b = (byte*)p;
            var n = 0;
            while (b[n] != 0) n++;
            return Encoding.UTF8.GetString(b, n);
        }

        /// <summary>Bytes the core returned, copied; empty for NULL.</summary>
        public static byte[] Bytes(byte* p, uint len)
        {
            if (p == null || len == 0) return Array.Empty<byte>();
            var copy = new byte[len];
            Marshal.Copy((IntPtr)p, copy, 0, (int)len);
            return copy;
        }

        /// <summary>Doubles the core returned, copied; empty for NULL.</summary>
        public static double[] Doubles(double* p, uint count)
        {
            if (p == null || count == 0) return Array.Empty<double>();
            var copy = new double[count];
            Marshal.Copy((IntPtr)p, copy, 0, (int)count);
            return copy;
        }
    }
}
