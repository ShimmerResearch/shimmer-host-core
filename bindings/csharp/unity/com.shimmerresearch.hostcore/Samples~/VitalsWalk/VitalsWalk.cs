// The Vitals walk sample: a walk round a blocky landscape past three measuring stations, each a wall
// of blocks scrolling one of a Shimmer's live signals. Everything is built here, in code, from
// flat-coloured cubes: no textures, models or input setup, so the sample stays a few kilobytes.
//
// Where the data comes from:
//  - On an Android device: the Shimmer at Address, over BLE (AndroidBleLink).
//  - Elsewhere (the editor, a desktop player): the recorded sensor, from the repository's
//    conformance/traces. It is found beside the package when the package is added from a clone,
//    or named by RecordedTraces, the SHIMMER_TRACES environment variable or -shimmerTraces <dir>.
#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.LogAndStream;
using ShimmerResearch.HostCore.Unity;
using UnityEngine;
using UnityEngine.Rendering;

public sealed class VitalsWalk : MonoBehaviour
{
    [Tooltip("The Shimmer's Bluetooth address, for a run on an Android device.")]
    public string Address = "C4:1C:09:39:9A:3F";

    [Tooltip("conformance/traces, for a run off Android. Found beside the package if left empty.")]
    public string RecordedTraces = "";

    [Tooltip("Walking speed, metres per second.")]
    public float Speed = 1.4f;

    [Tooltip("The blocks' material under the built-in render pipeline. The scene names Unity's default one, so "
        + "a player build keeps its shader. Under URP or HDRP the pipeline's own default is used.")]
    public Material? BlockMaterial;

    [Tooltip("The labels' shader, VitalsWalkLabel.shader: font text that walls hide. Unity's own text shader shows through them.")]
    public Shader? LabelShader;

    // Signals worth a station, best first, each taking the first channel whose name holds it. A
    // device without them shows its motion.
    private static readonly string[] Preferred =
    {
        "GSR_Skin_Conductance", "PPG", "ECG", "EXG", "RESP", "Temperature", "Accel_LN_X", "Accel_LN_Y",
        "Accel_LN_Z", "Gyro_X", "Gyro_Y", "Gyro_Z",
    };

    // A pulse gets a heart beside its wall that beats with it.
    private static bool IsPulse(string channel) => channel.IndexOf("PPG", StringComparison.OrdinalIgnoreCase) >= 0;

    // The heart, row by row from the top: 7 blocks wide.
    private static readonly string[] HeartRows = { ".XX.XX.", "XXXXXXX", "XXXXXXX", ".XXXXX.", "..XXX..", "...X..." };

    private const float Radius = 14f;      // the path round the middle
    private const int Columns = 48;        // blocks in a station's wall
    private const int PerColumn = 4;       // samples averaged into each block
    private const float Pitch = 0.2f;      // metres from one block to the next
    private const int Kept = Columns * PerColumn;

    private static readonly Color[] StationColours =
    {
        new Color(0.91f, 0.30f, 0.24f), new Color(0.20f, 0.60f, 0.86f), new Color(0.95f, 0.77f, 0.06f),
    };

    private sealed class Station
    {
        public string Channel = "";
        public string Units = "";
        public int Index;
        public float Angle;
        public Transform[] Blocks = Array.Empty<Transform>();
        public readonly double[] Values = new double[Kept];
        public int Count;
        public double Latest;
        public bool Pulse;
        public Transform? Heart;
        public TextMesh[] Signs = Array.Empty<TextMesh>();
    }

    private readonly object _gate = new object();
    private readonly List<Station> _stations = new List<Station>();
    private Material? _baseMaterial;
    private Mesh? _cube;
    private readonly Dictionary<Color, Material> _materials = new Dictionary<Color, Material>();
    private ShimmerSession? _session;
    private Transform? _eye;
    private float _angle;
    private bool _paused;
    private long _samples;
    private string _status = "Starting";
    private string _device = "";

    private IEnumerator Start()
    {
        BuildWorld();
        if (Application.platform == RuntimePlatform.Android) yield return AskForBluetooth();
        Task task = Task.Run(StreamAsync);
        while (!task.IsCompleted) yield return null;
        if (task.IsFaulted)
        {
            Exception e = task.Exception!.GetBaseException();
            _status = "Stopped: " + e.Message;
            Debug.LogException(e);
        }
    }

    private async Task StreamAsync()
    {
        ILink link = OpenLink();
        var session = new ShimmerSession(link);
        _session = session;
        session.Ended += why => MainThread.Post(() => _status = "Link ended: " + why);
        MainThread.Post(() => _status = "Connecting to " + link.Name);
        await session.OpenAsync();
        string identity = session.Identity ?? link.Name;
        List<Channel> channels = session.Channels.ToList();
        var chosen = new List<(int Index, Channel Channel)>();
        foreach (string name in Preferred)
        {
            if (chosen.Count == 3) break;
            for (int i = 0; i < channels.Count; i++)
            {
                Channel c = channels[i];
                if (c.Format == Format.Calibrated && c.Name.IndexOf(name, StringComparison.OrdinalIgnoreCase) >= 0
                    && chosen.All(x => x.Channel.Name != c.Name))
                {
                    chosen.Add((i, c));
                    break;
                }
            }
        }
        lock (_gate)
        {
            for (int s = 0; s < _stations.Count; s++)
            {
                bool has = s < chosen.Count;
                _stations[s].Index = has ? chosen[s].Index : -1;
                _stations[s].Channel = has ? chosen[s].Channel.Name : "(no channel)";
                _stations[s].Units = has ? chosen[s].Channel.Units : "";
                _stations[s].Pulse = has && IsPulse(chosen[s].Channel.Name);
            }
        }
        session.Sample += OnSample;
        await session.StartStreamingAsync();
        double rate = session.SamplingRate;
        MainThread.Post(() =>
        {
            _device = $"{identity}\n{link.Description}, {rate} Hz";
            _status = "Streaming";
        });
        if (link is RecordedSensor) await ReplayAsync(session);
    }

    // A recording holds some seconds of streaming. When it runs out, start the stream again: the
    // recorded sensor answers a repeated command with its last answer, so the recording plays again.
    private async Task ReplayAsync(ShimmerSession session)
    {
        long seen = -1;
        int quiet = 0;
        while (_session == session)
        {
            await Task.Delay(500);
            long now;
            lock (_gate) now = _samples;
            quiet = now == seen ? quiet + 1 : 0;
            seen = now;
            if (quiet < 3) continue;
            await session.StopStreamingAsync();
            await session.StartStreamingAsync();
            quiet = 0;
            MainThread.Post(() => _status = "Streaming (the recording, played again)");
        }
    }

    private ILink OpenLink()
    {
        if (Application.platform == RuntimePlatform.Android) return new AndroidBleLink(Address);
        string? traces = FindTraces();
        if (traces == null)
            throw new InvalidOperationException("no recorded traces found: set RecordedTraces, SHIMMER_TRACES or -shimmerTraces");
        return RecordedSensor.ForCapture(traces);
    }

    private string? FindTraces()
    {
        var candidates = new List<string?> { RecordedTraces, Environment.GetEnvironmentVariable("SHIMMER_TRACES") };
        string[] args = Environment.GetCommandLineArgs();
        int at = Array.IndexOf(args, "-shimmerTraces");
        if (at >= 0 && at + 1 < args.Length) candidates.Add(args[at + 1]);
#if UNITY_EDITOR
        // The package added from a clone sits at bindings/csharp/unity/<package> in the repository.
        string package = Path.GetFullPath("Packages/com.shimmerresearch.hostcore");
        candidates.Add(Path.Combine(package, "..", "..", "..", "..", "conformance", "traces"));
#endif
        return candidates.FirstOrDefault(c => !string.IsNullOrEmpty(c) && Directory.Exists(c));
    }

    // On a Binder or reader thread: keep the values, draw nothing.
    private void OnSample(IReadOnlyList<double> values)
    {
        lock (_gate)
        {
            _samples++;
            foreach (Station s in _stations)
            {
                if (s.Index < 0 || s.Index >= values.Count) continue;
                s.Values[s.Count % Kept] = values[s.Index];
                s.Latest = values[s.Index];
                s.Count++;
            }
        }
    }

    private IEnumerator AskForBluetooth()
    {
        int sdk;
        using (var version = new AndroidJavaClass("android.os.Build$VERSION")) sdk = version.GetStatic<int>("SDK_INT");
        string[] wanted = sdk >= 31
            ? new[] { "android.permission.BLUETOOTH_SCAN", "android.permission.BLUETOOTH_CONNECT" }
            : new[] { UnityEngine.Android.Permission.FineLocation };
        foreach (string p in wanted)
        {
            if (UnityEngine.Android.Permission.HasUserAuthorizedPermission(p)) continue;
            _status = "Asking for Bluetooth permission";
            UnityEngine.Android.Permission.RequestUserPermission(p);
            for (float waited = 0; waited < 30 && !UnityEngine.Android.Permission.HasUserAuthorizedPermission(p); waited += 0.25f)
                yield return new WaitForSeconds(0.25f);
        }
    }

    private void Update()
    {
        if (!_paused) _angle += Speed / Radius * Time.deltaTime;
        if (_eye != null)
        {
            Vector3 at = OnPath(_angle, Radius, 1.7f);
            Vector3 ahead = OnPath(_angle + 0.3f, Radius - 6f, 1.5f);
            _eye.position = at;
            _eye.rotation = Quaternion.LookRotation(ahead - at, Vector3.up);
        }
        lock (_gate)
        {
            foreach (Station s in _stations) Draw(s);
        }
    }

    // Each block is the mean of PerColumn samples, scaled to the wall's own range.
    private static void Draw(Station s)
    {
        if (s.Heart != null && s.Heart.gameObject.activeSelf != s.Pulse) s.Heart.gameObject.SetActive(s.Pulse);
        string label = s.Index < 0 ? s.Channel : $"{s.Channel}   {s.Latest:0.###} {s.Units}";
        foreach (TextMesh sign in s.Signs)
            if (sign.text != label) sign.text = label;
        int have = Math.Min(s.Count, Kept);
        if (have < PerColumn) return;
        double lo = double.MaxValue, hi = double.MinValue;
        for (int i = 0; i < have; i++) { lo = Math.Min(lo, s.Values[i]); hi = Math.Max(hi, s.Values[i]); }
        double span = Math.Max(hi - lo, 1e-9);
        int columns = have / PerColumn;
        for (int c = 0; c < Columns; c++)
        {
            float height = 0.05f;
            int back = columns - Columns + c; // the newest column is on the right
            if (back >= 0)
            {
                double sum = 0;
                for (int k = 0; k < PerColumn; k++)
                {
                    int age = (columns - 1 - back) * PerColumn + k;
                    sum += s.Values[((s.Count - 1 - age) % Kept + Kept) % Kept];
                }
                height = 0.1f + 3.4f * (float)((sum / PerColumn - lo) / span);
            }
            Transform b = s.Blocks[c];
            b.localScale = new Vector3(Pitch * 0.85f, height, Pitch * 0.85f);
            b.localPosition = new Vector3(b.localPosition.x, 0.6f + height / 2, 0);
        }
        // The heart swells with the newest part of the wave against the wall's range.
        if (s.Heart != null && s.Pulse)
        {
            double recent = 0;
            int n = Math.Min(PerColumn, have);
            for (int k = 0; k < n; k++) recent += s.Values[((s.Count - 1 - k) % Kept + Kept) % Kept];
            float beat = (float)((recent / n - lo) / span);
            s.Heart.localScale = Vector3.one * (1f + 0.3f * beat);
        }
    }

    private void OnGUI()
    {
        int size = Mathf.Max(14, Screen.height / 32);
        var style = new GUIStyle(GUI.skin.label) { fontSize = size, normal = { textColor = Color.white } };
        var box = new Rect(size, size, Screen.width * 0.6f, size * 9);
        GUI.color = new Color(0, 0, 0, 0.55f);
        GUI.DrawTexture(box, Texture2D.whiteTexture);
        GUI.color = Color.white;
        string near;
        lock (_gate)
        {
            Station? s = _stations.OrderBy(x => Mathf.Abs(Mathf.DeltaAngle(x.Angle * Mathf.Rad2Deg, _angle * Mathf.Rad2Deg))).FirstOrDefault();
            near = s == null ? "" : $"{s.Channel}: {s.Latest:0.###} {s.Units}";
            near = $"{_samples} samples\n{near}";
        }
        GUI.Label(new Rect(box.x + size / 2, box.y + size / 4, box.width - size, box.height),
            $"Shimmer vitals walk\n{_device}\n{_status}\n{near}", style);
        var button = new GUIStyle(GUI.skin.button) { fontSize = size };
        if (GUI.Button(new Rect(Screen.width - size * 7, size, size * 6, size * 2), _paused ? "Walk" : "Pause", button))
            _paused = !_paused;
    }

    private Material? _labelMaterial;

    private TextMesh Label(Transform wall, float z, float turn)
    {
        Font font = Resources.GetBuiltinResource<Font>("LegacyRuntime.ttf");
        if (_labelMaterial == null)
        {
            if (LabelShader == null)
            {
                _labelMaterial = font.material;
            }
            else
            {
                // The font's glyphs on a shader that tests depth. The font redraws its texture as
                // new characters are needed, so the material follows it.
                var material = new Material(LabelShader) { mainTexture = font.material.mainTexture };
                Font.textureRebuilt += f => { if (f == font) material.mainTexture = f.material.mainTexture; };
                _labelMaterial = material;
            }
        }
        var sign = new GameObject("Label").AddComponent<TextMesh>();
        sign.transform.SetParent(wall, false);
        sign.transform.localPosition = new Vector3(0, 0.3f, z);
        sign.transform.localRotation = Quaternion.Euler(0, turn, 0);
        sign.font = font;
        sign.GetComponent<MeshRenderer>().sharedMaterial = _labelMaterial;
        sign.fontSize = 64;
        sign.characterSize = 0.05f;
        sign.anchor = TextAnchor.MiddleCenter;
        sign.alignment = TextAlignment.Center;
        sign.color = Color.white;
        return sign;
    }

    private void OnDestroy()
    {
        ShimmerSession? session = _session;
        _session = null;
        if (session != null) Task.Run(async () => await session.DisposeAsync());
    }

    // ---- The world: cubes of flat colour --------------------------------------------------------

    private void BuildWorld()
    {
        // Unity's own cube mesh, without the collider CreatePrimitive adds: a build that uses no
        // physics leaves the physics module out, and then has no colliders to add.
        _cube = Resources.GetBuiltinResource<Mesh>("Cube.fbx");
        RenderPipelineAsset? pipeline = GraphicsSettings.currentRenderPipeline;
        _baseMaterial = pipeline != null ? pipeline.defaultMaterial : BlockMaterial;
        if (_baseMaterial == null) throw new InvalidOperationException("no material for the blocks: set BlockMaterial");

        RenderSettings.fog = true;
        RenderSettings.fogMode = FogMode.Linear;
        RenderSettings.fogStartDistance = 18;
        RenderSettings.fogEndDistance = 55;
        RenderSettings.fogColor = new Color(0.70f, 0.84f, 0.95f);
        RenderSettings.ambientLight = new Color(0.55f, 0.58f, 0.62f);

        Camera cam = Camera.main != null ? Camera.main : new GameObject("Eye").AddComponent<Camera>();
        cam.clearFlags = CameraClearFlags.SolidColor;
        cam.backgroundColor = RenderSettings.fogColor;
        cam.fieldOfView = 65;
        _eye = cam.transform;
        if (FindAnyObjectByType<Light>() == null)
        {
            var sun = new GameObject("Sun").AddComponent<Light>();
            sun.type = LightType.Directional;
            sun.transform.rotation = Quaternion.Euler(50, -30, 0);
        }

        var root = new GameObject("World").transform;
        Block(root, new Vector3(0, -0.5f, 0), new Vector3(90, 1, 90), new Color(0.40f, 0.68f, 0.30f));
        for (int i = 0; i < 96; i++)
        {
            float a = i * Mathf.PI * 2 / 96;
            Block(root, OnPath(a, Radius, 0.02f), new Vector3(1.6f, 0.08f, 1.0f), new Color(0.86f, 0.78f, 0.58f))
                .rotation = Quaternion.LookRotation(OnPath(a + 0.01f, Radius, 0) - OnPath(a, Radius, 0));
        }
        var random = new System.Random(1770);
        for (int t = 0; t < 70; t++)
        {
            float a = (float)(random.NextDouble() * Mathf.PI * 2);
            float r = t % 5 == 0 ? (float)(1 + random.NextDouble() * 4) : (float)(Radius + 3 + random.NextDouble() * 22);
            Tree(root, OnPath(a, r, 0), random);
        }
        for (int s = 0; s < 3; s++) _stations.Add(BuildStation(root, s));
    }

    private Station BuildStation(Transform root, int number)
    {
        // A third of the way round each, on the inside of the path, facing it.
        float angle = 0.6f + number * Mathf.PI * 2 / 3;
        var station = new Station { Angle = angle, Index = -1, Channel = "(waiting)" };
        var wall = new GameObject("Station " + (number + 1)).transform;
        wall.SetParent(root);
        wall.position = OnPath(angle, Radius - 7f, 0);
        wall.rotation = Quaternion.LookRotation(OnPath(angle, Radius, 0) - wall.position);
        Color colour = StationColours[number];
        float width = Columns * Pitch;
        Block(wall, new Vector3(0, 0.3f, 0), new Vector3(width + 0.6f, 0.6f, 0.8f), new Color(0.22f, 0.23f, 0.26f), local: true);
        Block(wall, new Vector3(-width / 2 - 0.5f, 2.2f, 0), new Vector3(0.4f, 4.4f, 0.4f), colour * 0.7f, local: true);
        Block(wall, new Vector3(width / 2 + 0.5f, 2.2f, 0), new Vector3(0.4f, 4.4f, 0.4f), colour * 0.7f, local: true);
        Block(wall, new Vector3(0, 4.55f, 0), new Vector3(width + 1.4f, 0.3f, 0.4f), colour * 0.7f, local: true);
        // A label on the plinth, front and back: the channel, its units and its newest value. A text
        // mesh reads from behind, so the front one is turned to face the path.
        station.Signs = new[] { Label(wall, 0.41f, 180), Label(wall, -0.41f, 0) };
        foreach (TextMesh sign in station.Signs) sign.text = station.Channel;
        // The heart, shown only while the station's channel is a pulse: beside the wall, toward the path.
        var heart = new GameObject("Heart").transform;
        heart.SetParent(wall, false);
        heart.localPosition = new Vector3(-width / 2 - 2.2f, 2.4f, 1.2f);
        var red = new Color(0.86f, 0.12f, 0.20f);
        for (int row = 0; row < HeartRows.Length; row++)
            for (int col = 0; col < HeartRows[row].Length; col++)
                if (HeartRows[row][col] == 'X')
                    Block(heart, new Vector3((col - 3) * 0.32f, (2 - row) * 0.32f, 0), new Vector3(0.3f, 0.3f, 0.3f), red, local: true);
        heart.gameObject.SetActive(false);
        station.Heart = heart;
        station.Blocks = new Transform[Columns];
        for (int c = 0; c < Columns; c++)
        {
            // Columns run right to left as seen from the path, so the newest is on the walker's right.
            float x = width / 2 - Pitch / 2 - c * Pitch;
            station.Blocks[Columns - 1 - c] = Block(wall, new Vector3(-x, 0.65f, 0), new Vector3(Pitch * 0.85f, 0.1f, Pitch * 0.85f), colour, local: true);
        }
        return station;
    }

    private void Tree(Transform root, Vector3 at, System.Random random)
    {
        float trunk = 1.2f + (float)random.NextDouble() * 1.5f;
        Block(root, at + new Vector3(0, trunk / 2, 0), new Vector3(0.4f, trunk, 0.4f), new Color(0.45f, 0.30f, 0.18f));
        Color leaves = Color.Lerp(new Color(0.18f, 0.48f, 0.20f), new Color(0.32f, 0.62f, 0.22f), (float)random.NextDouble());
        Block(root, at + new Vector3(0, trunk + 0.7f, 0), new Vector3(1.8f, 1.4f, 1.8f), leaves);
        Block(root, at + new Vector3(0, trunk + 1.7f, 0), new Vector3(1.0f, 0.8f, 1.0f), leaves * 1.1f);
    }

    private Transform Block(Transform parent, Vector3 position, Vector3 scale, Color colour, bool local = false)
    {
        var cube = new GameObject("Block", typeof(MeshFilter), typeof(MeshRenderer));
        cube.GetComponent<MeshFilter>().sharedMesh = _cube;
        Transform t = cube.transform;
        t.SetParent(parent, false);
        if (local) t.localPosition = position; else t.position = position;
        t.localScale = scale;
        colour.a = 1;
        if (!_materials.TryGetValue(colour, out Material? m))
        {
            m = new Material(_baseMaterial) { color = colour };
            _materials[colour] = m;
        }
        cube.GetComponent<Renderer>().sharedMaterial = m;
        return t;
    }

    private static Vector3 OnPath(float angle, float radius, float height) =>
        new Vector3(Mathf.Cos(angle) * radius, height, Mathf.Sin(angle) * radius);
}
