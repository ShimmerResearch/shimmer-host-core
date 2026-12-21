// Hands work to Unity's main thread: a session's events arrive on other threads, and Unity's objects
// may be touched only from the main thread.
#nullable enable
using System;
using System.Collections.Concurrent;
using UnityEngine;

namespace ShimmerResearch.HostCore.Unity
{
    /// <summary>
    /// Runs queued actions on Unity's main thread, once a frame. Put one in the first scene, or let
    /// <see cref="Post"/> make one.
    /// </summary>
    public sealed class MainThread : MonoBehaviour
    {
        private static readonly ConcurrentQueue<Action> Queue = new ConcurrentQueue<Action>();
        private static MainThread? _instance;

        /// <summary>Runs <paramref name="action"/> on the main thread, in the next frame.</summary>
        public static void Post(Action action) => Queue.Enqueue(action);

        [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.BeforeSceneLoad)]
        private static void Create()
        {
            if (_instance != null) return;
            var host = new GameObject("ShimmerResearch.HostCore.MainThread") { hideFlags = HideFlags.HideAndDontSave };
            DontDestroyOnLoad(host);
            _instance = host.AddComponent<MainThread>();
        }

        private void Update()
        {
            while (Queue.TryDequeue(out var action))
            {
                try { action(); }
                catch (Exception e) { Debug.LogException(e); }
            }
        }
    }
}
