// The SD card and the names in Shimmer Capture (bindings/CAPTURE.md). The SD card: its folders and
// free space; the files ticked downloaded into a folder, under Consensys' backup layout or as the
// card lays them out, with progress, abort and resume; each verified, and the verified deleted from
// the card with the folders they leave empty. The names: the record read, the four names edited
// (each previewed as the device will show it), written and read back, the stock names restored, the
// reboot on disconnect armed. The event markers: each record the device sends listed, the newest
// first, and the records the link lost counted. The library does the work; these hold the views' state.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Threading.Tasks;
using ShimmerResearch.LogAndStream;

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
        public SdRun? Run { get; private set; }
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
                return files.Count == 0 ? "nothing ticked to download" : null;
            }).ConfigureAwait(false);
            if (problem != null) return problem;
            Run = new SdRun(Device.Figures().MacAddress, folder, ImportStamp(), Consensys, files);
            Device.Note(LogLevel.Info, $"downloading {files.Count} file(s), {Text.Bytes(files.Sum(f => f.Size))}");
            return await ResumeAsync().ConfigureAwait(false);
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
                        var target = r.Consensys ? s.SdBackupPath(f.Path, r.Stamp) : f.Path;
                        var file = Path.Combine(r.Folder, target.Replace('/', Path.DirectorySeparatorChar));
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
                            if (failed) return $"{target}: a write to the file failed";
                        }
                        else
                        {
                            Device.Note(LogLevel.Info, $"{f.Path}: already whole in the folder");
                        }
                        r.Done.Add(f.Path);
                        var why = Unverified(file, f.Size);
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

        /// <summary>A file downloaded whole and read by the library as a logged file: its header parses, its records decode. Why not, or null if it is.</summary>
        public static string? Unverified(string file, long size)
        {
            byte[] data;
            try { data = File.ReadAllBytes(file); } catch { return "it cannot be read back"; }
            if (data.Length != size) return $"{data.Length} bytes where the card has {size}";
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
        /// Deletes the verified files from the card, then the folders they leave empty, deepest first,
        /// inside data/ only (the firmware deletes nothing else); a folder not listed here is left alone,
        /// and the card refuses one that is not empty. What failed, or null.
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
                    if (!dir.StartsWith("data/", StringComparison.Ordinal) || !_folders.TryGetValue(dir, out var left) || left.Count > 0) continue;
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
    /// The event markers a device has sent on this connection (bindings/CAPTURE.md): the newest first,
    /// at most the last <see cref="Limit"/>; and the records the link lost, which are the gaps in their
    /// sequence numbers. Not thread-safe: the device keeps it behind its lock.
    /// </summary>
    public sealed class EventMarkers
    {
        public const int Limit = 200;
        /// <summary>The sequence numbers are 16 bits: they go round after 65535.</summary>
        private const int Sequences = 65536;

        private readonly List<Marker> _newestFirst = new List<Marker>();
        private int? _next;

        public int Count => _newestFirst.Count;

        /// <summary>The records the link lost, since the list was last emptied.</summary>
        public int Lost { get; private set; }

        public IReadOnlyList<Marker> NewestFirst() => _newestFirst.ToList();

        /// <summary>The event markers were turned on: the link's sequence numbers start again at 0.</summary>
        public void Opened() => _next = 0;

        /// <summary>One record, as it arrives.</summary>
        public void Add(EventRecord record)
        {
            if (_next != null) Lost += ((record.Sequence - _next.Value) % Sequences + Sequences) % Sequences;
            _next = (record.Sequence + 1) % Sequences;
            _newestFirst.Insert(0, new Marker(record.Sequence, record.Ticks / (double)EventRecord.TicksPerSecond, record.Description));
            if (_newestFirst.Count > Limit) _newestFirst.RemoveRange(Limit, _newestFirst.Count - Limit);
        }

        /// <summary>Empties the list and the count of records lost.</summary>
        public void Clear()
        {
            _newestFirst.Clear();
            Lost = 0;
        }
    }

    public sealed class NamesCard
    {
        public NamesCard(Device device) { Device = device; }

        public Device Device { get; }
        /// <summary>The names as typed.</summary>
        public Names Typed { get; set; } = new Names("", "", "", "");
        /// <summary>The record last read, or read back; null before.</summary>
        public NameRecord? Record { get; private set; }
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
}
