// The SD card and the names in Shimmer Capture (bindings/CAPTURE.md). The SD card: its folders and
// free space; the files ticked downloaded into a folder, under Consensys' backup layout or as the
// card lays them out, with progress, abort and resume, the files written beside a data file going
// with it where the layout allows; each verified, and the verified deleted from the card with the
// folders they leave empty. The names: the record read and the platform that wrote it, the four names
// edited (each previewed as the device will show it), written and read back, the stock names restored,
// the reboot on disconnect armed. The event markers: each record the device sends listed, the newest first, and the records
// the link lost counted, or an event file's records; saved as CSV; and a file opened from this host.
// The Bluetooth module's image once chosen: its bytes, and its name, size and CRC-32.
// The library does the work; these hold the views' state.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using ShimmerResearch.HostCore;
using ShimmerResearch.HostCore.If820;
using ShimmerResearch.HostCore.LogAndStream;

namespace ShimmerCapture
{
    /// <summary>A file to download, with its size on the card.</summary>
    public sealed record SdFile(string Path, long Size);

    /// <summary>A download: the device's MAC, where it goes, its files, those done and those verified. Kept after it ends, to resume and to delete from.</summary>
    public sealed class SdRun
    {
        public SdRun(string? mac, string folder, string stamp, bool consensys, IReadOnlyList<SdFile> files)
        {
            Mac = mac; Folder = folder; Stamp = stamp; Consensys = consensys; Files = files;
        }

        public string? Mac { get; }
        public string Folder { get; }
        /// <summary>The import's folder for Consensys: this host's local time, yyyy-MM-dd_HH.mm.ss.</summary>
        public string Stamp { get; }
        public bool Consensys { get; }
        public IReadOnlyList<SdFile> Files { get; }
        public HashSet<string> Done { get; } = new HashSet<string>();
        public List<string> Verified { get; } = new List<string>();
        public bool Finished => Done.Count == Files.Count;
        /// <summary>With Consensys' backup layout, the files written beside the data files it took, which stay on the card.</summary>
        public int CompanionsLeft { get; set; }

        /// <summary>What the SD card view says of it once it is not under way.</summary>
        public string Summary =>
            $"Last download: {Done.Count} of {Files.Count} file(s) done, {Verified.Count} verified and not yet deleted." +
            (CompanionsLeft > 0 ? $" {CompanionsLeft} file(s) written beside them left on the card (Consensys backup layout)." : "");
    }

    /// <summary>The download under way, for the progress bar.</summary>
    public sealed class SdProgress
    {
        public int Index { get; set; }
        public int Count { get; set; }
        public string Path { get; set; } = "";
        public long Total { get; set; }
        public long Done { get; set; }
        /// <summary>Held already when it started: not counted in the rate.</summary>
        public long ResumedFrom { get; set; }
        public double Started { get; } = Device.Now();
        public double BytesPerSecond { get { var s = Device.Now() - Started; return s > 0 ? (Done - Math.Min(Done, ResumedFrom)) / s : 0; } }
        public double SecondsLeft => BytesPerSecond > 0 ? (Total - Math.Min(Total, Done)) / BytesPerSecond : double.NaN;
    }

    public sealed class SdCard
    {
        private readonly Dictionary<string, List<SdEntry>> _folders = new Dictionary<string, List<SdEntry>>();

        public SdCard(Device device) { Device = device; }

        public Device Device { get; private set; }
        /// <summary>The free and total KiB; null until read.</summary>
        public IReadOnlyList<double>? Free { get; private set; }
        /// <summary>The folder shown ("/" the root).</summary>
        public string At { get; private set; } = "/";
        /// <summary>The paths ticked in it.</summary>
        public HashSet<string> Selected { get; } = new HashSet<string>();
        public SdRun? Run { get; internal set; }
        public SdProgress? Progress { get; private set; }
        public bool Busy { get; private set; }
        /// <summary>Consensys' backup layout: &lt;stamp&gt;/&lt;MAC&gt;/&lt;the card's path&gt;.</summary>
        public bool Consensys { get; set; } = true;

        public IReadOnlyList<SdEntry> Entries => _folders.TryGetValue(At, out var e) ? e : (IReadOnlyList<SdEntry>)Array.Empty<SdEntry>();
        public bool Resumable => Run != null && !Run.Finished && Run.Mac == Device.Figures().MacAddress;

        /// <summary>The device now: a new one (a reconnection) reads the card afresh, and keeps the download, to resume.</summary>
        public void Attach(Device device)
        {
            if (ReferenceEquals(device, Device)) return;
            Device = device;
            Free = null;
            _folders.Clear();
            At = "/";
            Selected.Clear();
        }

        public static string Child(string dir, string name) => dir == "/" ? name : $"{dir}/{name}";

        /// <summary>
        /// The file <paramref name="relative"/> (a path on the card, or its backup path) names under
        /// <paramref name="folder"/>, or null where it would lie anywhere else: <c>..</c>, a rooted
        /// path or a drive taking it out (bindings/CAPTURE.md). A file is made only inside the folder
        /// chosen.
        /// </summary>
        public static string? Inside(string folder, string relative)
        {
            if (relative.Length == 0) return null;
            var root = Path.GetFullPath(folder);
            if (!root.EndsWith(Path.DirectorySeparatorChar)) root += Path.DirectorySeparatorChar;
            string target;
            try
            {
                target = Path.GetFullPath(Path.Combine(root, relative.Replace('/', Path.DirectorySeparatorChar)));
            }
            catch (Exception e) when (e is ArgumentException || e is NotSupportedException || e is PathTooLongException)
            {
                return null;
            }
            var comparison = OperatingSystem.IsWindows() ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal;
            return target.Length > root.Length && target.StartsWith(root, comparison) ? target : null;
        }
        public static string Parent(string path) { var i = path.LastIndexOf('/'); return i < 0 ? "/" : path.Substring(0, i); }

        /// <summary>This host's local time as Consensys names an import's folder: 2026-11-03_14.25.01.</summary>
        public static string ImportStamp(DateTimeOffset? at = null) => (at ?? DateTimeOffset.Now).ToString("yyyy-MM-dd_HH.mm.ss", CultureInfo.InvariantCulture);

        private ShimmerSession? S => Device.Session;

        // --- Reading the card -------------------------------------------------------------------------

        /// <summary>The free space and the card's root. What failed, or null.</summary>
        public Task<string?> OpenAsync() => Working(async () =>
        {
            var s = S;
            if (s == null) return "not connected";
            var space = await Sd(() => s.SdFreeSpaceAsync()).ConfigureAwait(false);
            if (!space.Complete) return space.Message;
            Free = space.Figures;
            _folders.Clear();
            At = "/";
            Selected.Clear();
            return await List("/").ConfigureAwait(false);
        });

        /// <summary>Shows a folder, listing it the first time. What failed, or null.</summary>
        public Task<string?> OpenFolderAsync(string path)
        {
            if (_folders.ContainsKey(path))
            {
                At = path;
                Selected.Clear();
                return Task.FromResult<string?>(null);
            }
            return Working(async () =>
            {
                var problem = await List(path).ConfigureAwait(false);
                if (problem != null) return problem;
                At = path;
                Selected.Clear();
                return null;
            });
        }

        /// <summary>Every entry of a folder, 16 at a time.</summary>
        private async Task<string?> List(string path)
        {
            var s = S;
            if (s == null) return "not connected";
            try
            {
                _folders[path] = (await s.SdListAllAsync(path).ConfigureAwait(false)).ToList();
                return null;
            }
            catch (ShimmerSessionException e)
            {
                return e.Message;
            }
        }

        // --- Downloading -----------------------------------------------------------------------------

        /// <summary>The files ticked, folders walked (listing what has not been listed), downloaded into <paramref name="folder"/>. What failed, or null.</summary>
        public async Task<string?> DownloadAsync(string folder)
        {
            var files = new List<SdFile>();
            var left = 0;
            var problem = await Working(async () =>
            {
                foreach (var e in Entries.Where(e => Selected.Contains(Child(At, e.Name)) && !e.NameTruncated).ToList())
                {
                    var path = Child(At, e.Name);
                    if (e.Directory)
                    {
                        var p = await Walk(path, files).ConfigureAwait(false);
                        if (p != null) return p;
                    }
                    else
                    {
                        files.Add(new SdFile(path, e.Size));
                    }
                }
                if (files.Count == 0) return "nothing ticked to download";
                (files, left) = await WithCompanions(files).ConfigureAwait(false);
                return files.Count == 0 ? "with Consensys backup layout, the files written beside a data file stay on the card" : null;
            }).ConfigureAwait(false);
            if (problem != null) return problem;
            Run = new SdRun(Device.Figures().MacAddress, folder, ImportStamp(), Consensys, files) { CompanionsLeft = left };
            Device.Note(LogLevel.Info, $"downloading {files.Count} file(s), {Text.Bytes(files.Sum(f => f.Size))}" +
                (Consensys && left > 0 ? $"; {left} file(s) written beside them stay on the card (Consensys backup layout)" : ""));
            return await ResumeAsync().ConfigureAwait(false);
        }

        /// <summary>The kinds of file written beside a data file that the device has, by its probes: the event file where it has the event markers, the audio files where it records audio.</summary>
        private IReadOnlyList<SdCompanionKind> CompanionKinds()
        {
            var s = S;
            if (s == null) return Array.Empty<SdCompanionKind>();
            return SdCompanionKind.All.Where(k => k.Name == "events" ? s.EventChannel == true : k.Name == "audio" && s.Audio == true).ToList();
        }

        /// <summary>
        /// The files to download with the files written beside them (bindings/CAPTURE.md). First, each
        /// session a file under data/ is taken from has its folder listed under each kind's root the
        /// device has, the sessions in the order their first files come and the kinds in the library's
        /// order: a listing refused as not found (FR_NO_FILE, FR_NO_PATH) is none of that kind, and any
        /// other refusal is logged and none in this download. Without Consensys' backup layout, each data
        /// file is followed by its companions that those listings have, in the library's order of kinds
        /// and extensions; with it they stay on the card, and are counted.
        /// </summary>
        private async Task<(List<SdFile> Files, int Left)> WithCompanions(List<SdFile> files)
        {
            var s = S;
            var kinds = CompanionKinds();
            if (s == null || kinds.Count == 0) return (files, 0);
            var listed = new Dictionary<string, IReadOnlyList<SdEntry>>();
            foreach (var session in files.Where(f => f.Path.StartsWith("data/", StringComparison.Ordinal)).Select(f => Parent(f.Path)).Distinct().ToList())
            {
                foreach (var kind in kinds)
                {
                    var companions = s.SdCompanionPath(session, kind.Index);
                    if (companions == null) continue;
                    var entries = await ListCompanions(companions).ConfigureAwait(false);
                    if (entries != null) listed[companions] = entries;
                }
            }
            var taken = new List<SdFile>();
            var seen = new HashSet<string>();
            var left = 0;
            foreach (var f in files)
            {
                if (s.SdDataPathForCompanion(f.Path) != null)
                {
                    // A companion ticked itself: at its path without the layout; with it, it stays.
                    if (!Consensys && seen.Add(f.Path)) taken.Add(f);
                    continue;
                }
                if (seen.Add(f.Path)) taken.Add(f);
                if (!f.Path.StartsWith("data/", StringComparison.Ordinal)) continue;
                foreach (var kind in kinds)
                {
                    var extensions = kind.Extensions.Count == 0 ? new int?[] { null } : Enumerable.Range(0, kind.Extensions.Count).Select(i => (int?)i).ToArray();
                    foreach (var extension in extensions)
                    {
                        var path = s.SdCompanionPath(f.Path, kind.Index, extension);
                        if (path == null || !listed.TryGetValue(Parent(path), out var entries)) continue;
                        var name = path.Substring(path.LastIndexOf('/') + 1);
                        var entry = entries.FirstOrDefault(e => !e.Directory && e.Name == name);
                        if (entry == null) continue;
                        if (Consensys) left++;
                        else if (seen.Add(path)) taken.Add(new SdFile(path, entry.Size));
                    }
                }
            }
            return (taken, left);
        }

        /// <summary>A session's folder under a kind's root, listed as a folder is; null where the card has none, or refused it.</summary>
        private async Task<IReadOnlyList<SdEntry>?> ListCompanions(string path)
        {
            if (_folders.TryGetValue(path, out var held)) return held;
            var s = S;
            if (s == null) return null;
            var entries = new List<SdEntry>();
            while (true)
            {
                var r = await Sd(() => s.SdListDirectoryAsync(path, (uint)entries.Count)).ConfigureAwait(false);
                if (!r.Complete)
                {
                    // FR_NO_FILE or FR_NO_PATH: that session has none of this kind.
                    if (r.Status == 4 || r.Status == 5) Device.Note(LogLevel.Info, $"{path}: none on the card");
                    else Device.Note(LogLevel.Warning, $"{path}: {r.Message}; none of these files in this download");
                    return null;
                }
                entries.AddRange(r.Entries);
                if (r.Figures.Count < 2 || r.Figures[1] != 1 || r.Entries.Count == 0) break;
            }
            _folders[path] = entries;
            return entries;
        }

        private async Task<string?> Walk(string dir, List<SdFile> files)
        {
            if (!_folders.ContainsKey(dir))
            {
                var p = await List(dir).ConfigureAwait(false);
                if (p != null) return p;
            }
            foreach (var e in _folders[dir].Where(e => !e.NameTruncated))
            {
                var path = Child(dir, e.Name);
                if (e.Directory)
                {
                    var p = await Walk(path, files).ConfigureAwait(false);
                    if (p != null) return p;
                }
                else
                {
                    files.Add(new SdFile(path, e.Size));
                }
            }
            return null;
        }

        /// <summary>
        /// Carries on with the download: a file already whole in the folder is not read again, one part
        /// held resumes from its size. Stops at the first that does not finish (aborted, the card lost).
        /// What failed, or null.
        /// </summary>
        public Task<string?> ResumeAsync()
        {
            var r = Run;
            if (r == null) return Task.FromResult<string?>("nothing to resume");
            return Working(async () =>
            {
                var s = S;
                if (s == null) return "not connected";
                var p = new SdProgress { Count = r.Files.Count, Total = r.Files.Sum(f => f.Size) };
                Progress = p;
                try
                {
                    for (var index = 0; index < r.Files.Count; index++)
                    {
                        var f = r.Files[index];
                        p.Index = index;
                        p.Path = f.Path;
                        if (r.Done.Contains(f.Path)) { p.Done += f.Size; continue; }
                        // The library's backup path is empty for a card path that would leave the
                        // folder: it is asked in both layouts, as the library's word on the path. Then
                        // the file itself must lie inside the folder. Both before anything is made.
                        var accepted = s.SdBackupPath(f.Path, r.Stamp);
                        var file = accepted.Length == 0 ? null : Inside(r.Folder, r.Consensys ? accepted : f.Path);
                        if (file == null) return $"SD card: {f.Path}: not downloaded: it would be written outside {r.Folder}";
                        Directory.CreateDirectory(Path.GetDirectoryName(file)!);
                        long? held = File.Exists(file) ? new FileInfo(file).Length : (long?)null;
                        var offset = held != null && held.Value <= f.Size ? held.Value : 0;
                        var start = p.Done;
                        p.Done += offset;
                        p.ResumedFrom += offset;
                        if (offset < f.Size)
                        {
                            SdResult result;
                            var failed = false;
                            using (var stream = new FileStream(file, held == null || offset == 0 ? FileMode.Create : FileMode.Open, FileAccess.Write))
                            {
                                stream.SetLength(offset);
                                result = await Sd(() => s.SdDownloadAsync(f.Path, (ulong)offset, (at, bytes) =>
                                {
                                    try
                                    {
                                        stream.Seek(at, SeekOrigin.Begin);
                                        stream.Write(bytes, 0, bytes.Length);
                                    }
                                    catch (IOException) { failed = true; }
                                    p.Done = start + at + bytes.Length;
                                })).ConfigureAwait(false);
                            }
                            if (!result.Complete) return result.Message;
                            if (failed) return $"{file}: a write to the file failed";
                        }
                        else
                        {
                            Device.Note(LogLevel.Info, $"{f.Path}: already whole in the folder");
                        }
                        r.Done.Add(f.Path);
                        var why = Unverified(file, f.Size, s.SdDataPathForCompanion(f.Path) == null ? (CompanionFile?)null : OpenedFile.KindOf(f.Path));
                        if (why != null) Device.Note(LogLevel.Warning, $"{f.Path}: not verified, so not to be deleted ({why})");
                        else
                        {
                            r.Verified.Add(f.Path);
                            Device.Note(LogLevel.Info, $"{f.Path}: verified, {Text.Bytes(f.Size)}");
                        }
                        p.Done = start + f.Size;
                    }
                    Device.Note(LogLevel.Info, $"downloaded {r.Done.Count} file(s), {r.Verified.Count} verified, into " +
                        (r.Consensys ? Path.Combine(r.Folder, r.Stamp) : r.Folder));
                    return null;
                }
                finally
                {
                    Progress = null;
                }
            });
        }

        /// <summary>Stops the download under way.</summary>
        public void Abort()
        {
            Device.Note(LogLevel.Info, "aborting the download");
            S?.SdAbort();
        }

        /// <summary>
        /// A file downloaded whole and read by the library: a logged file by <see cref="SdDataFile"/>, its
        /// header parsing and at least one record decoding; a file written beside one by the library's
        /// parser for its <paramref name="companion"/> kind (a WAV by its header, with its length). Why
        /// not, or null if it is.
        /// </summary>
        public static string? Unverified(string file, long size, CompanionFile? companion = null)
        {
            byte[] data;
            try { data = File.ReadAllBytes(file); } catch { return "it cannot be read back"; }
            if (data.Length != size) return $"{data.Length} bytes where the card has {size}";
            if (companion != null)
            {
                try { OpenedFile.Parse(companion.Value, data); }
                catch (ShimmerRefusedException e) { return e.Message; }
                return null;
            }
            using var reader = new SdDataFile();
            try
            {
                reader.Receive(data);
                reader.Finish();
            }
            catch (SdDataFileException e)
            {
                return e.Message;
            }
            return reader.Records > 0 ? null : "no records";
        }

        // --- Deleting --------------------------------------------------------------------------------

        /// <summary>
        /// Deletes the verified files from the card, in the order they were downloaded, then the folders
        /// they leave empty, deepest first, inside data/ and, where the device has them, events/ and
        /// audio/ (the firmware deletes nothing else); at one depth, in the order their files were
        /// downloaded, so a folder under data/ before its companions'. A folder not listed here is left
        /// alone, and the card refuses one that is not empty. What failed, or null.
        /// </summary>
        public Task<string?> DeleteVerifiedAsync()
        {
            var r = Run;
            if (r == null || r.Verified.Count == 0) return Task.FromResult<string?>("nothing verified to delete");
            return Working(async () =>
            {
                var s = S;
                if (s == null) return "not connected";
                string? problem = null;
                var roots = new[] { "data" }.Concat(CompanionKinds().Select(k => k.Name)).Select(root => root + "/").ToList();
                var emptied = new List<string>();
                foreach (var path in r.Verified.ToList())
                {
                    var result = await Sd(() => s.SdDeleteAsync(path)).ConfigureAwait(false);
                    if (!result.Complete) { problem ??= result.Message; continue; }
                    r.Verified.Remove(path);
                    var dir = Parent(path);
                    if (_folders.TryGetValue(dir, out var listed)) listed.RemoveAll(e => Child(dir, e.Name) == path);
                    if (!emptied.Contains(dir)) emptied.Add(dir);
                }
                while (emptied.Count > 0)
                {
                    var dir = emptied.OrderByDescending(d => d.Split('/').Length).First();
                    emptied.Remove(dir);
                    if (!roots.Any(root => dir.StartsWith(root, StringComparison.Ordinal)) || !_folders.TryGetValue(dir, out var left) || left.Count > 0) continue;
                    var result = await Sd(() => s.SdDeleteAsync(dir)).ConfigureAwait(false);
                    if (!result.Complete) { problem ??= result.Message; continue; }
                    _folders.Remove(dir);
                    var parent = Parent(dir);
                    if (_folders.TryGetValue(parent, out var siblings)) siblings.RemoveAll(e => Child(parent, e.Name) == dir);
                    if (!emptied.Contains(parent)) emptied.Add(parent);
                }
                while (At != "/" && !_folders.ContainsKey(At)) At = Parent(At);
                Selected.Clear();
                return problem;
            });
        }

        /// <summary>An SD call: its result, or a result not complete saying why the session could not finish it.</summary>
        private static async Task<SdResult> Sd(Func<Task<SdResult>> call)
        {
            try
            {
                return await call().ConfigureAwait(false);
            }
            catch (ShimmerSessionException e)
            {
                return new SdResult(0, false, null, Array.Empty<double>(), Array.Empty<SdEntry>(), $"SD card: {e.Message}");
            }
        }

        private async Task<string?> Working(Func<Task<string?>> body)
        {
            Busy = true;
            try { return await body().ConfigureAwait(false); }
            finally { Busy = false; }
        }
    }

    /// <summary>One event marker as the view lists it: its sequence number, its time on the device's clock in seconds, and what it is in the library's words.</summary>
    public sealed record Marker(int Sequence, double Seconds, string What)
    {
        public string Line => $"{Sequence,5}  {Text.Number(Seconds, 3),14} s  {What}";
    }

    /// <summary>
    /// The event markers a device has sent on this connection, or an event file's records
    /// (bindings/CAPTURE.md): the newest first, at most the last <see cref="Limit"/>, and every one since
    /// the list was last emptied for its CSV; and the records the link lost, which are the gaps in their
    /// sequence numbers. Not thread-safe: the device keeps it behind its lock.
    /// </summary>
    public sealed class EventMarkers
    {
        public const int Limit = 200;
        /// <summary>The sequence numbers are 16 bits: they go round after 65535.</summary>
        private const int Sequences = 65536;

        private readonly List<Marker> _newestFirst = new List<Marker>();
        private readonly List<EventRecord> _all = new List<EventRecord>();
        private int? _next;

        public int Count => _newestFirst.Count;

        /// <summary>The records the link lost, since the list was last emptied.</summary>
        public int Lost { get; private set; }

        /// <summary>The event file the list shows, by its name; null for the live records.</summary>
        public string? File { get; private set; }

        /// <summary>That file's rtc_offset_ticks, added to a record's ticks for its time; 0 for the live records.</summary>
        public long OffsetTicks { get; private set; }

        /// <summary>Where the records came from, as the CSV names it: <c>live</c> or <c>file</c>.</summary>
        public string Source => File == null ? "live" : "file";

        /// <summary>Every record since the list was last emptied, the oldest first: what Save as CSV writes.</summary>
        public IReadOnlyList<EventRecord> All => _all;

        public IReadOnlyList<Marker> NewestFirst() => _newestFirst.ToList();

        /// <summary>The event markers were turned on: the link's sequence numbers start again at 0.</summary>
        public void Opened() => _next = 0;

        /// <summary>One record, as it arrives. One after an event file's records empties the list and starts it afresh.</summary>
        public void Add(EventRecord record)
        {
            if (File != null) Clear();
            if (_next != null) Lost += ((record.Sequence - _next.Value) % Sequences + Sequences) % Sequences;
            _next = (record.Sequence + 1) % Sequences;
            List(record);
        }

        /// <summary>An event file's records in place of the list, in the file's order: <paramref name="name"/> is the file's.</summary>
        public void Load(string name, FileRecords file)
        {
            Clear();
            File = name;
            OffsetTicks = (long)file.Header.Number("rtc_offset_ticks");
            foreach (var r in file.Records)
            {
                List(new EventRecord((int)r.Number("kind"), (int)r.Number("flags"), (int)r.Number("seq"), (long)r.Number("ticks"),
                    (int)r.Number("channel"), (int)r.Number("state"), (int)r.Number("dropped"), r.Text("describe")));
            }
        }

        /// <summary>The list as CSV: a row of names, then a row per record, the oldest first; CRLF.</summary>
        public string Csv()
        {
            var lines = new[] { Files.EventsCsvHeader }.Concat(_all.Select(r => Files.EventsCsvRow(Source, r, OffsetTicks)));
            return string.Join("\r\n", lines) + "\r\n";
        }

        /// <summary>Empties the list and the count of records lost; the live records are shown again.</summary>
        public void Clear()
        {
            _newestFirst.Clear();
            _all.Clear();
            Lost = 0;
            File = null;
            OffsetTicks = 0;
        }

        private void List(EventRecord record)
        {
            _all.Add(record);
            _newestFirst.Insert(0, new Marker(record.Sequence, record.Ticks / (double)EventRecord.TicksPerSecond, record.Description));
            if (_newestFirst.Count > Limit) _newestFirst.RemoveRange(Limit, _newestFirst.Count - Limit);
        }
    }

    /// <summary>
    /// A file opened from this host in the event markers and audio view (bindings/CAPTURE.md), each read
    /// whole by the library: an event file, a WAV by its header with its length, or a fingerprint file,
    /// which it is by the name's extension in any case. What it read, or its refusal.
    /// </summary>
    public sealed class OpenedFile
    {
        private OpenedFile(string name, CompanionFile kind, FileRecords? records, string? refusal)
        {
            Name = name; Kind = kind; Records = records; Refusal = refusal;
        }

        public string Name { get; }
        public CompanionFile Kind { get; }
        /// <summary>What the library read; null where it refused the file.</summary>
        public FileRecords? Records { get; }
        /// <summary>Why the library did not read it, in its words; null where it did.</summary>
        public string? Refusal { get; }

        /// <summary>The kind of a file by its name: <c>.WAV</c>, <c>.AFP</c>, in any case, and anything else an event file.</summary>
        public static CompanionFile KindOf(string name)
        {
            var extension = Path.GetExtension(name);
            if (extension.Equals(".WAV", StringComparison.OrdinalIgnoreCase)) return CompanionFile.Wav;
            if (extension.Equals(".AFP", StringComparison.OrdinalIgnoreCase)) return CompanionFile.Fingerprint;
            return CompanionFile.Events;
        }

        /// <summary>Reads the file at <paramref name="path"/> by the library's parser for its kind.</summary>
        public static OpenedFile Read(string path)
        {
            var name = Path.GetFileName(path);
            var kind = KindOf(name);
            try
            {
                return new OpenedFile(name, kind, Parse(kind, File.ReadAllBytes(path)), null);
            }
            catch (ShimmerRefusedException e)
            {
                return new OpenedFile(name, kind, null, e.Message);
            }
            catch (IOException e)
            {
                return new OpenedFile(name, kind, null, e.Message);
            }
        }

        /// <summary>A file's bytes read by the library's parser for its kind: a WAV by its header, with its length.</summary>
        /// <exception cref="ShimmerRefusedException">Bytes the library does not read as that kind; the message says why.</exception>
        public static FileRecords Parse(CompanionFile kind, byte[] data) => kind switch
        {
            CompanionFile.Wav => FileRecords.ParseAudioWavHeader(data, data.Length),
            CompanionFile.Fingerprint => FileRecords.ParseAudioFingerprintFile(data),
            _ => FileRecords.ParseEventFile(data),
        };

        /// <summary>
        /// What the view shows of it: the file's name, then each field of its header as the library names
        /// it, <c>key: value</c>, a number as the recording writes one and text as it is; for a
        /// fingerprint file, then the count of its CHUNK and of its LANDMARK records. A refusal after the name.
        /// </summary>
        public IReadOnlyList<string> Summary()
        {
            var lines = new List<string> { Name };
            if (Records == null)
            {
                lines.Add(Refusal ?? "");
                return lines;
            }
            foreach (var field in Records.Header)
                lines.Add($"{field.Key}: {(field.Value is double d ? Files.CsvNumber(d) : field.Value)}");
            if (Kind == CompanionFile.Fingerprint)
            {
                int Of(string kind) => Records.Records.Count(r => r.TryGetValue("kind", out var k) && k as string == kind);
                lines.Add($"CHUNK records: {Of("CHUNK")}");
                lines.Add($"LANDMARK records: {Of("LANDMARK")}");
            }
            return lines;
        }
    }

    /// <summary>A file the firmware writes beside a data file: an event file, an audio WAV, or an audio fingerprint file.</summary>
    public enum CompanionFile { Events, Wav, Fingerprint }

    public sealed class NamesCard
    {
        public NamesCard(Device device) { Device = device; }

        public Device Device { get; }
        /// <summary>The names as typed.</summary>
        public Names Typed { get; set; } = new Names("", "", "", "");
        /// <summary>The record last read, or read back; null before.</summary>
        public NameRecord? Record { get; private set; }
        /// <summary>
        /// The platform that wrote that record, valid or not, as the view says it: "Written by: Shimmer3R"
        /// (<see cref="Text.NamePlatformName"/>); null before a record is read.
        /// </summary>
        public string? WrittenBy { get; private set; }
        /// <summary>The last result's message, and whether it was done.</summary>
        public (string Message, bool Complete)? Result { get; private set; }
        public bool Busy { get; private set; }

        public static readonly NameField[] Fields = { NameField.BtClassic, NameField.Ble, NameField.UsbProduct, NameField.UsbManufacturer };

        /// <summary>What the library says of a name as typed: its limit, why not, the name it makes.</summary>
        public (int Limit, string? Problem, string Preview) Check(NameField field)
        {
            var s = Device.Session;
            if (s == null) return (0, "not connected", "");
            var text = Typed[field];
            return (s.NameLimit(field), s.NameProblem(field, text), s.NamePreview(field, text));
        }

        /// <summary>Every name as typed is one the device takes.</summary>
        public bool Writable => Record != null && Fields.All(f => Check(f).Problem == null);

        /// <summary>Whether the record holds this hardware's stock names.</summary>
        public bool Stock => Record != null && Device.Session is { } s && Fields.All(f => Record.Names[f] == s.StockName(f));

        /// <summary>Reads the record into the fields. What failed, or null.</summary>
        public Task<string?> ReadAsync() => NamesCall(s => s.ReadNamesAsync());

        /// <summary>Writes the names as typed and reads them back. What failed, or null.</summary>
        public Task<string?> WriteAsync()
        {
            var names = Typed;
            return NamesCall(s => s.WriteNamesAsync(names));
        }

        /// <summary>Writes the stock names and reads them back. What failed, or null.</summary>
        public Task<string?> RestoreStockAsync() => NamesCall(s => s.RestoreStockNamesAsync());

        /// <summary>Arms the reboot on disconnect. What failed, or null.</summary>
        public async Task<string?> ArmRebootAsync()
        {
            var s = Device.Session;
            if (s == null) return "not connected";
            Busy = true;
            try
            {
                var r = await s.SetRebootOnDisconnectAsync(true).ConfigureAwait(false);
                Result = (r.Message, r.Complete);
                return r.Complete ? null : r.Message;
            }
            catch (ShimmerSessionException e)
            {
                Result = (e.Message, false);
                return e.Message;
            }
            finally { Busy = false; }
        }

        private async Task<string?> NamesCall(Func<ShimmerSession, Task<NamesResult>> call)
        {
            var s = Device.Session;
            if (s == null) return "not connected";
            Busy = true;
            try
            {
                var r = await call(s).ConfigureAwait(false);
                Result = (r.Message, r.Complete);
                Record = s.NameRecord;
                WrittenBy = Text.NamePlatformName(s.NamesPlatform) is { } platform ? $"Written by: {platform}" : null;
                if (Record != null) Typed = Record.Names;
                return r.Complete ? null : r.Message;
            }
            catch (ShimmerSessionException e)
            {
                Result = (e.Message, false);
                return e.Message;
            }
            finally { Busy = false; }
        }
    }

    /// <summary>
    /// A module image once chosen: its file's name and its bytes, which are what the update sends, and
    /// the line the module's view shows of it.
    /// </summary>
    public sealed class ModuleImage
    {
        public ModuleImage(string name, byte[] bytes)
        {
            Name = name;
            Bytes = bytes;
            Crc32 = If820Update.Crc32(bytes);
        }

        public string Name { get; }
        public byte[] Bytes { get; }
        /// <summary>The image's CRC-32, the one the update's VERIFY carries.</summary>
        public uint Crc32 { get; }
        /// <summary>Its name, its size and its CRC-32 (<see cref="Text.ModuleImageLine"/>).</summary>
        public string Line => Text.ModuleImageLine(Name, Bytes.Length, Crc32);

        /// <summary>The image a file holds, read whole.</summary>
        public static ModuleImage Read(string path) => new ModuleImage(Path.GetFileName(path), File.ReadAllBytes(path));
    }
}
