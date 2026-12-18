// A BLE link to a Shimmer3 or Shimmer3R on Android (a phone, or a headset that runs Android), through
// the Java plugin Plugins/Android/ShimmerGattLink.java. bindings/HOST.md's link: it moves bytes and
// does no protocol work. It compiles on every platform, so an app's code builds in the editor too, and
// it refuses to open anywhere but on an Android device.
#nullable enable
using System;
using System.Threading;
using System.Threading.Tasks;
using UnityEngine;

namespace ShimmerResearch.HostCore.Unity
{
    /// <summary>
    /// One BLE link on Android, for a <see cref="LogAndStream.ShimmerSession"/>. The app must hold the
    /// Bluetooth permissions (BLUETOOTH_CONNECT on Android 12 on) before <see cref="OpenAsync"/>.
    /// </summary>
    public sealed class AndroidBleLink : ILink, IKeepAliveLink
    {
        private readonly string _address;
        private AndroidJavaObject? _link;
        private Action<byte[]>? _onBytes;
        private Action<string>? _onLost;

        /// <param name="address">The device's Bluetooth address, "C4:1C:09:39:9A:3F".</param>
        /// <param name="name">The device's name, for showing.</param>
        public AndroidBleLink(string address, string? name = null)
        {
            _address = address;
            Name = name ?? address;
        }

        public string Name { get; }
        public string Description { get; private set; } = "BLE";
        /// <summary>BLE does not slow when it is left quiet.</summary>
        public bool KeepAlive => false;

        public Task OpenAsync(Action<byte[]> onBytes, Action<string> onLost, CancellationToken cancellationToken = default)
        {
            if (Application.platform != RuntimePlatform.Android)
                throw new PlatformNotSupportedException("AndroidBleLink opens only on an Android device, not in the editor");
            _onBytes = onBytes;
            _onLost = onLost;
            // The plugin's open blocks until it is subscribed: off Unity's main thread.
            return Task.Run(() =>
            {
                AndroidJNI.AttachCurrentThread();
                using var player = new AndroidJavaClass("com.unity3d.player.UnityPlayer");
                using var activity = player.GetStatic<AndroidJavaObject>("currentActivity");
                _link = new AndroidJavaObject("com.shimmerresearch.hostcore.unity.ShimmerGattLink", new Listener(this));
                try
                {
                    Description = _link.Call<string>("open", activity, _address);
                }
                catch (AndroidJavaException e)
                {
                    _link.Call("close");
                    throw new InvalidOperationException($"the BLE link to {Name} did not open: {e.Message}", e);
                }
            }, cancellationToken);
        }

        public Task WriteAsync(byte[] bytes)
        {
            var link = _link ?? throw new InvalidOperationException("the link is not open");
            return Task.Run(() =>
            {
                AndroidJNI.AttachCurrentThread();
                // Java's byte[] is signed: the same bits.
                var signed = new sbyte[bytes.Length];
                Buffer.BlockCopy(bytes, 0, signed, 0, bytes.Length);
                link.Call("write", signed);
            });
        }

        public Task CloseAsync()
        {
            var link = _link;
            _link = null;
            if (link == null) return Task.CompletedTask;
            return Task.Run(() =>
            {
                AndroidJNI.AttachCurrentThread();
                link.Call("close");
                link.Dispose();
            });
        }

        /// <summary>The Bluetooth module's update is not offered here.</summary>
        public IUpdateChannel? ModuleUpdate() => null;

        /// <summary>The plugin's listener. Its calls come on a Binder thread, in order.</summary>
        private sealed class Listener : AndroidJavaProxy
        {
            private readonly AndroidBleLink _owner;

            public Listener(AndroidBleLink owner) : base("com.shimmerresearch.hostcore.unity.ShimmerGattLink$Listener") => _owner = owner;

            // The raw form, so a Java byte[] is converted here and not left to reflection.
            public override AndroidJavaObject? Invoke(string methodName, AndroidJavaObject[] javaArgs)
            {
                switch (methodName)
                {
                    case "onBytes":
                        var signed = AndroidJNIHelper.ConvertFromJNIArray<sbyte[]>(javaArgs[0].GetRawObject());
                        var bytes = new byte[signed.Length];
                        Buffer.BlockCopy(signed, 0, bytes, 0, signed.Length);
                        _owner._onBytes?.Invoke(bytes);
                        return null;
                    case "onLost":
                        _owner._onLost?.Invoke(javaArgs[0]?.Call<string>("toString") ?? "lost");
                        return null;
                    default:
                        return base.Invoke(methodName, javaArgs);
                }
            }
        }
    }
}
