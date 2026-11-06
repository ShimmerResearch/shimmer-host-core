// The report, in the Python HIL's format (hil/conftest.py, schema shimmer-logandstream-hil-report/1):
// an item's status is the worst of its runs, fail > not_covered > pass.

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace ShimmerHil
{
    public static class Status
    {
        public const string Pass = "pass";
        public const string NotCovered = "not_covered";
        public const string Fail = "fail";

        public static int Rank(string status) => status switch
        {
            Pass => 0,
            NotCovered => 1,
            Fail => 2,
            _ => throw new ArgumentException($"no status {status}"),
        };
    }

    /// <summary>The unit as the report names it: what the command line called it, and what it said of itself.</summary>
    public sealed record UnitInfo(string Name, string Platform, string Mac, string Transport, string? Identity);

    public sealed class Report
    {
        private sealed class Result
        {
            public string Status = ShimmerHil.Status.Pass;
            public readonly List<string> Notes = new();
            public int Runs;
        }

        private readonly Dictionary<string, Result> _items = new();

        public void Record(string item, string status, string note)
        {
            if (!_items.TryGetValue(item, out var r)) _items[item] = r = new Result();
            r.Runs++;
            if (Status.Rank(status) > Status.Rank(r.Status)) r.Status = status;
            r.Notes.Add(note);
        }

        public IEnumerable<(string Id, string Status, int Runs)> Results =>
            _items.OrderBy(p => p.Key, StringComparer.Ordinal).Select(p => (p.Key, p.Value.Status, p.Value.Runs));

        public bool Failed => _items.Values.Any(r => r.Status == Status.Fail);

        public JsonObject ToJson(string commit, string libraryVersion, uint abi, string? libraryPath, string bench, string os,
            DateTimeOffset created, double durationS, UnitInfo unit)
        {
            var results = new JsonArray();
            foreach (var p in _items.OrderBy(p => p.Key, StringComparer.Ordinal))
            {
                var note = string.Join("; ", p.Value.Notes);
                results.Add(new JsonObject
                {
                    ["id"] = p.Key,
                    ["status"] = p.Value.Status,
                    ["runs"] = p.Value.Runs,
                    ["note"] = note.Length > 2000 ? note.Substring(0, 2000) : note,
                });
            }
            return new JsonObject
            {
                ["schema"] = "shimmer-logandstream-hil-report/1",
                ["kind"] = "automated",
                ["binding"] = "csharp",
                ["subject"] = "shimmer-logandstream",
                ["commit"] = commit,
                ["library"] = new JsonObject
                {
                    ["version"] = libraryVersion,
                    ["abi"] = abi,
                    ["path"] = libraryPath,
                    ["binding"] = "csharp",
                },
                ["os"] = os,
                ["bench"] = bench,
                ["operator"] = "", // never the user's name: hil/SPEC.md
                ["created"] = created.ToUniversalTime().ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", CultureInfo.InvariantCulture),
                ["duration_s"] = (long)Math.Round(durationS),
                ["units"] = new JsonArray
                {
                    new JsonObject
                    {
                        ["name"] = unit.Name,
                        ["platform"] = unit.Platform,
                        ["mac"] = unit.Mac,
                        ["radio"] = "",
                        ["transports"] = new JsonArray(unit.Transport),
                        ["identity"] = unit.Identity,
                    },
                },
                ["results"] = results,
            };
        }

        /// <summary>The JSON as the Python HIL writes it: two-space indent, LF, a final newline.</summary>
        public static string Text(JsonObject report) =>
            report.ToJsonString(new JsonSerializerOptions { WriteIndented = true }).Replace("\r\n", "\n") + "\n";

        /// <summary>
        /// A path as the report gives it (the library's): relative to the checkout when inside it, else under
        /// <c>~</c> when inside the home folder, so that no user's name is in a report (hil/SPEC.md).
        /// </summary>
        public static string? ReportedPath(string? path, string checkout, string? home = null)
        {
            if (string.IsNullOrEmpty(path)) return null;
            home ??= Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
            foreach (var (root, prefix) in new[] { (checkout, ""), (home, "~/") })
            {
                if (string.IsNullOrEmpty(root)) continue;
                var r = Path.GetRelativePath(root, path);
                if (r != "." && !r.StartsWith("..", StringComparison.Ordinal) && !Path.IsPathRooted(r))
                    return prefix + r.Replace(Path.DirectorySeparatorChar, '/');
            }
            return path;
        }

        /// <summary>Where a run's report goes: hil/out/&lt;time&gt;-csharp in the checkout.</summary>
        public static string OutDirectory(string checkout, DateTime started) =>
            Path.Combine(checkout, "hil", "out", started.ToString("yyyyMMdd-HHmmss", CultureInfo.InvariantCulture) + "-csharp");

        /// <summary>The checkout this runner was built in: the first folder up from <paramref name="from"/> with Cargo.toml and hil/.</summary>
        public static string? Checkout(string from)
        {
            for (var dir = new DirectoryInfo(from); dir != null; dir = dir.Parent)
                if (File.Exists(Path.Combine(dir.FullName, "Cargo.toml")) && Directory.Exists(Path.Combine(dir.FullName, "hil")))
                    return dir.FullName;
            return null;
        }

        /// <summary>HEAD, and "+dirty" if a tracked file has changed; "unknown" without git.</summary>
        public static string Commit(string checkout)
        {
            try
            {
                var head = Git(checkout, "rev-parse HEAD");
                return head + (Git(checkout, "status --porcelain --untracked-files=no").Length > 0 ? "+dirty" : "");
            }
            catch (Exception)
            {
                return "unknown";
            }
        }

        private static string Git(string checkout, string arguments)
        {
            var start = new ProcessStartInfo("git", $"-C \"{checkout}\" {arguments}")
            {
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                UseShellExecute = false,
            };
            using var git = Process.Start(start) ?? throw new InvalidOperationException("git did not start");
            var text = git.StandardOutput.ReadToEnd().Trim();
            git.WaitForExit();
            if (git.ExitCode != 0) throw new InvalidOperationException($"git {arguments} failed");
            return text;
        }
    }
}
