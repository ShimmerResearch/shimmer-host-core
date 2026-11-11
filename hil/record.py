"""Turns HIL reports into a run file for bindings/TESTED.md.

    python hil/record.py --machine windows11-laptop hil/out/20261106-105624-python/report.json
    python hil/record.py --machine macmini-m4 --not-run "Classic: not on macOS" hil/out/*-swift/report.json

Reads one or more `report.json` files (hil/SPEC.md's format) from one sitting, writes
`bindings/test-runs/<date>-<machine>-hil-<binding>.md` in the format TESTED.md describes, and
prints the matrix cells to paste into TESTED.md: the binding, the platform and the link, with the
result, the date and the run's link. Commit the run file and the cells in the same PR.

The machine is the generic name given with --machine ("windows11-laptop", "macmini-m4"), never
the host's own: the repository is public. The reports' `operator`, `bench` and library path are
never copied.

Python 3.9 or later, with nothing to install.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

SCHEMA = "shimmer-logandstream-hil-report/1"
ROOT = Path(__file__).resolve().parent.parent
RUNS = ROOT / "bindings" / "test-runs"
MACHINE = re.compile(r"^[a-z0-9]+(-[a-z0-9]+)*$")
RANK = {"pass": 0, "not_covered": 1, "fail": 2}
WORDS = {"pass": "passed", "fail": "failed", "not_covered": "not covered"}
# A link in words, in the run file's table.
LINKS = {"ble": "BLE", "classic": "Bluetooth Classic", "usb": "USB", "base": "USB, through a base"}
# A link's column in TESTED.md's matrix: a multi-slot base is a USB link, noted as a base in its cell.
COLUMNS = {"ble": "BLE", "classic": "Bluetooth Classic", "usb": "USB", "base": "USB"}
# The matrix's rows, by the report's binding.
ROWS = {
    "python": "Python and LogAndStream Capture",
    "web": "Shimmer Capture (Rust), the web page",
    "swift": "Swift and Shimmer Capture (SwiftUI)",
    "dart": "Flutter: the BLE link and Shimmer Capture",
    "csharp": "C# and Shimmer Capture (Avalonia)",
    "java": "Java",
    "android": "Android (the AAR) and LogAndStream Capture",
    "react-native": "React Native and Shimmer Capture",
}
# A report without `binding` (top-level or the library's): its directory's name ends with the
# runner's suffix (hil/out/<time>-<suffix>), which names the binding.
DIRECTORY_BINDING = re.compile(
    r"-(python|web|swift|dart|csharp|java|android|react-native|web-serial|base|swift-classic)(-mock)?$")
SUFFIX_BINDING = {"web-serial": "web", "base": "python", "swift-classic": "swift"}


class ReportError(Exception):
    pass


def reported_path(path, checkout) -> str | None:
    """A path as a runner's report gives it (the library's): relative to the checkout when inside
    it, else under `~` when inside the home folder, so that no user's name is in a report."""
    if not path:
        return None
    p = Path(path).resolve()
    for base, prefix in ((Path(checkout).resolve(), ""), (Path.home().resolve(), "~/")):
        try:
            return prefix + p.relative_to(base).as_posix()
        except ValueError:
            pass
    return p.as_posix()


def load(path: Path) -> dict:
    try:
        report = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as e:
        raise ReportError(f"{path}: {e}")
    if report.get("schema") != SCHEMA:
        raise ReportError(f"{path}: not a {SCHEMA} report (schema {report.get('schema')!r})")
    if not report.get("binding"):
        library = report.get("library")
        m = DIRECTORY_BINDING.search(path.parent.name)
        if isinstance(library, dict) and library.get("binding"):
            report["binding"] = library["binding"]
        elif m:
            report["binding"] = SUFFIX_BINDING.get(m.group(1), m.group(1))
        else:
            # The Python HIL's directory had no suffix before the binding field.
            report["binding"] = "python"
    for r in report.get("results", []):
        if r.get("status") not in RANK:
            raise ReportError(f"{path}: {r.get('id')}: status {r.get('status')!r}")
    return report


def platform_of(report: dict, given: str | None) -> str:
    """The matrix's platform column: Windows, macOS, Linux, Android or iOS, from the report's
    `os`; the web page's in Chrome."""
    if given:
        name = given
    else:
        os_ = (report.get("os") or "").lower()
        if "android" in os_:
            name = "Android"
        elif os_.startswith(("ios", "ipados")):
            name = "iOS"
        elif os_.startswith("win") or "windows" in os_:
            name = "Windows"
        elif "mac" in os_ or "darwin" in os_:
            name = "macOS"
        elif "linux" in os_:
            name = "Linux"
        else:
            raise ReportError(f"the report does not say its OS ({report.get('os')!r}): pass --platform")
    if report["binding"] == "web" and "(" not in name:
        name += " (Chrome)"
    return name


def identity_text(identity) -> str:
    """The unit's identity: the library's INITIALISED text. An older web report kept an object."""
    if isinstance(identity, dict):
        return identity.get("summary") or ", ".join(str(v) for v in identity.values() if v)
    return identity or "no handshake finished"


def cell(text) -> str:
    """Text safe in a Markdown table cell."""
    return " ".join(str(text).split()).replace("|", "\\|")


def commit_line(commits: list) -> str:
    out = []
    for c in commits:
        if c.endswith("+dirty"):
            out.append(f"`{c[:-len('+dirty')]}`, with uncommitted changes in the working tree: "
                       f"not reproducible from this commit")
        elif c == "unknown":
            out.append("unknown: git could not say")
        else:
            out.append(f"`{c}`")
    return "; ".join(out)


def link_statuses(report: dict) -> dict:
    """{link: {item: status}}: an item's `links` where the runner gave them, else every link its
    units ran."""
    links = sorted({t for u in report.get("units", []) for t in u.get("transports", [])})
    out: dict = {}
    for r in report.get("results", []):
        for link, status in (r.get("links") or {t: r["status"] for t in links}).items():
            item = out.setdefault(link, {})
            if RANK[status] >= RANK[item.get(r["id"], "pass")]:
                item[r["id"]] = status
    return out


def summary(items: dict) -> str:
    """One cell's result: "passed" when every item did, else what failed and what was not covered."""
    if not items:
        return "nothing ran"
    by = {s: sorted(i for i, st in items.items() if st == s) for s in RANK}
    if not by["fail"] and not by["not_covered"]:
        return f"{len(items)} of {len(items)} passed ({', '.join(sorted(items))})"
    parts = [f"{len(by['pass'])} of {len(items)} passed"]
    if by["fail"]:
        parts.append("**failed**: " + ", ".join(by["fail"]))
    if by["not_covered"]:
        parts.append("not covered: " + ", ".join(by["not_covered"]))
    return "; ".join(parts)


def render(reports: list, machine: str, platform: str, *, toolchains: str = "", not_run: str = "") -> str:
    date = min(r.get("created", "")[:10] for r in reports)
    bindings = sorted({r["binding"] for r in reports})
    ids = sorted({x["id"] for r in reports for x in r.get("results", [])})
    commits = list(dict.fromkeys(r.get("commit") or "unknown" for r in reports))
    libraries = list(dict.fromkeys(
        f"{r.get('library', {}).get('version', '?')} (ABI {r.get('library', {}).get('abi') or '?'})" for r in reports))
    browsers = list(dict.fromkeys(r["browser"] for r in reports if r.get("browser")))
    oses = list(dict.fromkeys(r["os"] for r in reports if r.get("os")))
    units = {}
    for r in reports:
        for u in r.get("units", []):
            units.setdefault(u.get("name", "?"), identity_text(u.get("identity")))

    lines = [
        f"# HIL, {', '.join(bindings)}: {', '.join(ids) or 'no items'}",
        "",
        f"- **When:** {date}",
        f"- **Commit:** {commit_line(commits)}",
        f"- **Where:** {machine}, {', '.join(oses) or platform}",
        f"- **Toolchains:** the library {', '.join(libraries)}"
        + (f"; {', '.join(browsers)}" if browsers else "") + (f"; {toolchains}" if toolchains else ""),
        "- **Units:** " + ("; ".join(f"{cell(n)}: {cell(i)}" for n, i in units.items()) or "none"),
        "",
        "| What | Result |",
        "|---|---|",
    ]
    failures, uncovered = [], []
    for r in reports:
        for x in r.get("results", []):
            links = ", ".join(LINKS.get(t, t) for t in sorted(link_statuses({**r, "results": [x]})))
            what = f"`{x['id']}` ({r['binding']}, {links or 'no link'})"
            lines.append(f"| {what} | {WORDS[x['status']]}, {x.get('runs', 1)} run(s): {cell(x.get('note', ''))} |")
            if x["status"] == "fail":
                failures.append(f"- `{x['id']}` ({r['binding']}): {cell(x.get('note', ''))}")
            elif x["status"] == "not_covered":
                uncovered.append(f"`{x['id']}` ({r['binding']})")
    skipped = ([f"not covered: {', '.join(uncovered)} (the reasons are in the table)"] if uncovered else []) \
        + ([cell(not_run)] if not_run else [])
    lines += ["", f"**Not run:** {'; '.join(skipped) or 'nothing named.'}"]
    lines += ["", "## Findings", ""]
    lines += failures or ["Nothing failed."]
    return "\n".join(lines) + "\n"


def cells(reports: list, platform: str, run_file: str) -> list:
    """The matrix cells, one per binding and link: (row, platform, link column, text). A base's
    link is in the USB column, its cell saying so."""
    out = []
    for binding in sorted({r["binding"] for r in reports}):
        merged: dict = {}
        dates = []
        for r in reports:
            if r["binding"] != binding:
                continue
            dates.append(r.get("created", "")[:10])
            for link, items in link_statuses(r).items():
                into = merged.setdefault(link, {})
                for item, status in items.items():
                    if RANK[status] >= RANK[into.get(item, "pass")]:
                        into[item] = status
        for link in sorted(merged):
            text = f"{summary(merged[link])}, {min(dates)} ([run](test-runs/{run_file}))"
            if link == "base":
                text = "through a base: " + text
            out.append((ROWS.get(binding, binding), platform, COLUMNS.get(link, link), text))
    return out


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("reports", nargs="+", type=Path, help="report.json files from one sitting")
    ap.add_argument("--machine", required=True,
                    help='a generic name for the machine, its model and OS: "windows11-laptop"; never its host name')
    ap.add_argument("--platform", help="the matrix's platform when the report does not say: Windows, macOS, Linux")
    ap.add_argument("--toolchains", default="", help="the versions that matter, beyond the library's")
    ap.add_argument(
        "--not-run", action="append", default=[], help="what was not run, and why; give it once for each"
    )
    ap.add_argument("--out-dir", type=Path, default=RUNS, help="where the run file goes (default bindings/test-runs)")
    ap.add_argument("--overwrite", action="store_true", help="replace a run file of the same name")
    a = ap.parse_args(argv)

    if not MACHINE.match(a.machine):
        ap.error("--machine is lowercase words and digits joined by hyphens, as in windows11-laptop")
    try:
        reports = [load(p) for p in a.reports]
        platforms = {platform_of(r, a.platform) for r in reports}
    except ReportError as e:
        print(f"record.py: {e}", file=sys.stderr)
        return 2
    if len(platforms) != 1:
        print(f"record.py: the reports are from more than one platform ({sorted(platforms)}): record each apart",
              file=sys.stderr)
        return 2
    platform = platforms.pop()
    date = min(r.get("created", "")[:10] for r in reports)
    name = f"{date}-{a.machine}-hil-{'-'.join(sorted({r['binding'] for r in reports}))}.md"
    path = a.out_dir / name
    if path.exists() and not a.overwrite:
        print(f"record.py: {path} exists; a second sitting needs another name, or --overwrite", file=sys.stderr)
        return 2
    a.out_dir.mkdir(parents=True, exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:  # LF on every OS
        f.write(render(reports, a.machine, platform, toolchains=a.toolchains, not_run="; ".join(a.not_run)))
    print(f"wrote {path}")
    print("\nThe matrix cells for bindings/TESTED.md (row | platform | column | cell):")
    for row, plat, column, text in cells(reports, platform, name):
        print(f"{row} | {plat} | {column} | {text}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
