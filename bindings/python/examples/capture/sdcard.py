"""A Shimmer3R's SD card over Bluetooth in Shimmer Capture (bindings/CAPTURE.md, "The SD card"):
the card's folders and free space; the files ticked downloaded into the app's folder, under
Consensys' backup layout or as the card lays them out, with progress, abort and resume; the files
written beside each data file (its event file, WAV and fingerprint file) downloaded after it without
that layout, and counted as left on the card with it; each verified, and the verified deleted from
the card with the folders they leave empty. The library does the transfer and pairs the files; this
does the folders and the files.

It runs on the app's I/O event loop, as the device's commands do (device.py); the window reads the
attributes from its own thread, and each is written whole.
"""

from __future__ import annotations

import os
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import Iterable, Optional

from shimmer_host_core.logandstream import SdDataFile, SdDataFileError, SdResult, sd_companion_kinds

from device import DeviceSession
from events import EVENT_FILE, FINGERPRINT_FILE, WAV, read_path

SD_FOLDER = "SD card"  # the downloads' folder, in the working folder, where the recordings go
READ_CHUNK = 1 << 16  # a downloaded file is read back this much at a time, to verify it
NOT_FOUND = (4, 5)  # FatFs' FR_NO_FILE and FR_NO_PATH: a session's companion folder that is not there
# The probe that says whether the device has each kind of file written beside a data file, by the
# kind's root (sd_companion_kinds); and what each of those files is, by its root and extension.
KIND_PROBES = {"events": "event_channel", "audio": "audio"}
COMPANION_FILES = {("events", ""): EVENT_FILE, ("audio", ".WAV"): WAV, ("audio", ".AFP"): FINGERPRINT_FILE}


@dataclass(frozen=True)
class SdFile:
    """A file to download, with its size on the card."""

    path: str
    size: int


@dataclass
class SdRun:
    """A download: the device's MAC, where it goes, its files (without Consensys' layout, each data
    file followed by the files written beside it), those done and those verified, in order, and why
    each other was not. Kept after it ends, to resume and to delete from."""

    mac: Optional[str]
    folder: Path
    stamp: str  # the import's folder for Consensys: this host's local time, yyyy-MM-dd_HH.mm.ss
    consensys: bool
    files: tuple
    done: frozenset = frozenset()
    verified: tuple = ()
    unverified: dict = field(default_factory=dict)  # each file not verified: why not
    companions_left: int = 0  # with Consensys' layout: the files beside its data files, left on the card
    refused: tuple = ()  # the companion folders' listings the card refused, other than as not found

    @property
    def finished(self) -> bool:
        return len(self.done) == len(self.files)

    @property
    def summary(self) -> str:
        """What the view says of it, once it has ended or stopped: with Consensys' layout, how many
        of the files written beside its data files it left on the card."""
        line = (f"Last download: {len(self.done)} of {len(self.files)} file(s) done, {len(self.verified)} verified "
                f"and not yet deleted, into {self.folder / self.stamp if self.consensys else self.folder}")
        if self.consensys:
            line += (f"; it left {self.companions_left} file(s) written beside them (events/, audio/) on the card, "
                     f"which Consensys' backup layout would read as data")
        return line + "".join(f"; {why}" for why in self.refused)


@dataclass
class SdProgress:
    """The download under way, for the progress bar."""

    count: int
    total: int
    index: int = 0
    path: str = ""
    done: int = 0
    resumed_from: int = 0  # held already when it started: not counted in the rate
    started: float = field(default_factory=time.monotonic)

    @property
    def bytes_per_second(self) -> float:
        s = time.monotonic() - self.started
        return (self.done - min(self.done, self.resumed_from)) / s if s > 0 else 0.0

    @property
    def seconds_left(self) -> Optional[float]:
        rate = self.bytes_per_second
        return max(0, self.total - self.done) / rate if rate > 0 else None


class SdCard:
    """One device's SD card view. The window keeps it across the device's reconnections, to resume
    a download."""

    def __init__(self, session: DeviceSession) -> None:
        self.session = session
        self.free: Optional[tuple] = None  # the free and total KiB; None until read
        self.folders: dict[str, tuple] = {}  # each folder listed (its SdEntry's), by its path, "/" the root
        self.at = "/"  # the folder shown
        self.run: Optional[SdRun] = None
        self.progress: Optional[SdProgress] = None
        self.busy = False
        self.deleted: tuple = ()  # what the last delete deleted, in order
        self.changes = 0  # each change to what the view shows counts one, for the window to redraw

    def attach(self, session: DeviceSession) -> None:
        """The device's session now: a new one (a reconnection) reads the card afresh, and keeps the
        download, to resume."""
        if session is not self.session:
            self.session = session
            self.free, self.folders, self.at = None, {}, "/"
            self.changes += 1

    @property
    def entries(self) -> tuple:
        return self.folders.get(self.at, ())

    @property
    def resumable(self) -> bool:
        """A download not finished, from this device (by its MAC)."""
        r = self.run
        return r is not None and not r.finished and r.mac == self.session.mac_address

    # --- Reading the card --------------------------------------------------------------------------

    async def open(self) -> Optional[str]:
        """Reads the card: its free space, then its root, listed afresh. What failed, or None."""
        return await self._working(self._open())

    async def _open(self) -> Optional[str]:
        r = await self.session.sd(lambda p: p.sd_free_space())
        if not r.complete:
            return r.message
        self.free, self.folders, self.at = r.figures[:2], {}, "/"
        return await self._list("/")

    async def open_folder(self, path: str) -> Optional[str]:
        """Shows a folder, listing it the first time it is opened. What failed, or None."""
        if path not in self.folders:
            problem = await self._working(self._list(path))
            if problem is not None:
                return problem
        self.at = path
        self.changes += 1
        return None

    async def _list(self, path: str) -> Optional[str]:
        """Every entry of a folder, 16 at a time, asking again from the next while more follow. What
        failed, or None."""
        refused = await self._listing(path)
        return None if refused is None else refused.message

    async def _listing(self, path: str) -> Optional[SdResult]:
        """``_list``: the result that refused it, or None once it is listed."""
        entries: list = []
        while True:
            r = await self.session.sd(lambda p, start=len(entries): p.sd_list_directory(path, start))
            if not r.complete:
                return r
            entries += r.entries
            if len(r.figures) < 2 or r.figures[1] != 1 or not r.entries:
                break
        self.folders = {**self.folders, path: tuple(entries)}
        return None

    # --- Downloading -------------------------------------------------------------------------------

    async def download(self, into: Path, ticked: Iterable[str], consensys: bool = True) -> Optional[str]:
        """Downloads the files under the entries ticked in the folder shown (their paths), folders
        walked, listing what was not listed, in listing order, into ``into``: with ``consensys``,
        each to ``<stamp>/<MAC>/<its path>``, which Consensys' "Import Data From Backup Directory"
        takes; without, to its path on the card. Before any file, the folders of the files written
        beside them are listed (``_list_companions``); without ``consensys``, each data file is
        followed by those its listings have, each to its path on the card, and with it they stay on
        the card, counted. What failed, or None."""
        ticked = set(ticked)
        files: list[SdFile] = []
        listed: dict[str, dict] = {}
        refused: list[str] = []

        async def collect() -> Optional[str]:
            for e in self.entries:
                path = child(self.at, e.name)
                if path not in ticked or e.name_truncated:
                    continue
                if e.directory:
                    problem = await self._walk(path, files)
                    if problem is not None:
                        return problem
                else:
                    files.append(SdFile(path, e.size))
            if not files:
                return "nothing ticked to download"
            return await self._list_companions(files, listed, refused)

        problem = await self._working(collect())
        if problem is not None:
            return problem
        files = plan(files, consensys, self.session.sd_data_path_for_companion)
        if not files:
            return "with Consensys' backup layout, the files written beside a data file stay on the card"
        companions = {f.path: self._companions(f.path, listed) for f in files}
        left = sum(len(c) for c in companions.values()) if consensys else 0
        if not consensys:
            # Each data file, then its companions, each file once: one ticked as well as its data file
            # comes straight after the data file, as if not ticked.
            taken: dict[str, SdFile] = {}
            for f in files:
                for g in (f, *companions[f.path]):
                    taken.setdefault(g.path, g)
            files = list(taken.values())
        self.run = SdRun(self.session.mac_address, into, import_stamp(), consensys, tuple(files),
                         companions_left=left, refused=tuple(refused))
        self.session.log(f"SD card: downloading {len(files)} file(s), {byte_count(sum(f.size for f in files))}"
                         + (f"; {left} file(s) written beside them left on the card" if consensys else ""))
        return await self.resume()

    def _kinds(self) -> list:
        """The kinds of file written beside a data file that the device has, each with its place in
        the library's order (``sd_companion_kinds``): where its probe said yes; not asked, none."""
        return [(k, kind) for k, kind in enumerate(sd_companion_kinds())
                if kind.name in KIND_PROBES and getattr(self.session, KIND_PROBES[kind.name])]

    async def _list_companions(self, files: list, listed: dict, refused: list) -> Optional[str]:
        """Lists, once the ticked entries are walked and before any file is downloaded, the folder of
        each session a file under data/ is taken from, under each kind's root the device has, as a
        folder is: the sessions in the order their first files come, and for each the library's
        order of kinds (events/, then audio/). Each folder's files go to ``listed``, by name. One the
        card refuses as not found (FR_NO_FILE, FR_NO_PATH) means that session has none of that
        kind, which is not a failure; any other refusal of the card's goes to ``refused``, and that
        session has none of that kind in this download. What failed otherwise (no answer), or None."""
        kinds = self._kinds()
        for session in dict.fromkeys(parent(f.path) for f in files if f.path.startswith("data/")):
            for k, kind in kinds:
                folder = self.session.sd_companion_path(session, k)
                if folder is None:
                    continue
                if folder not in self.folders:
                    r = await self._listing(folder)
                    if r is not None and r.status is None:
                        return r.message
                    if r is not None:
                        if r.status in NOT_FOUND:
                            self.session.log(f"SD card: {folder} is not on the card: that session has no {kind.name}")
                        else:
                            refused.append(r.message)
                            self.session.log(f"WARN SD card: {r.message}: that session's {kind.name} are left out")
                        continue
                listed[folder] = {e.name: e for e in self.folders[folder] if not e.directory and not e.name_truncated}
        return None

    def _companions(self, data_path: str, listed: dict) -> list:
        """The files written beside a data file that its session's listings have, in the library's
        order of kinds and extensions: the event file; the WAV, then the fingerprint file."""
        found = []
        for k, kind in self._kinds():
            for extension in range(len(kind.extensions)) if kind.extensions else (None,):
                path = self.session.sd_companion_path(data_path, k, extension)
                entry = listed.get(parent(path), {}).get(path.rsplit("/", 1)[-1]) if path else None
                if entry is not None:
                    found.append(SdFile(path, entry.size))
        return found

    async def _walk(self, folder: str, files: list) -> Optional[str]:
        """The files under a folder, listing what has not been listed."""
        if folder not in self.folders:
            problem = await self._list(folder)
            if problem is not None:
                return problem
        for e in self.folders[folder]:
            path = child(folder, e.name)
            if e.name_truncated:
                self.session.log(f"WARN SD card: {path} is left out: the card cut its name")
            elif e.directory:
                problem = await self._walk(path, files)
                if problem is not None:
                    return problem
            else:
                files.append(SdFile(path, e.size))
        return None

    async def resume(self) -> Optional[str]:
        """Carries on with the download, into the same folder under the same stamp: a file done is
        not read again, nor is one whole in the folder already, which is only verified; one part held
        is downloaded from its size, the rest from the start. It stops at the first file that does
        not finish (aborted, the link lost), which Resume carries on from. What failed, or None."""
        if self.run is None:
            return "nothing to resume"
        return await self._working(self._resume(self.run))

    async def _resume(self, r: SdRun) -> Optional[str]:
        p = self.progress = SdProgress(len(r.files), sum(f.size for f in r.files))
        try:
            for index, f in enumerate(r.files):
                p.index, p.path = index, f.path
                if f.path in r.done:
                    p.done += f.size
                    continue
                # The library's backup path is empty for a card path that would leave the folder (and
                # once the session has ended): it is asked in both layouts, as the library's word on
                # the path. Then the file itself must lie inside the folder. Both before anything is
                # made on disk.
                accepted = self.session.sd_backup_path(f.path, r.stamp)
                if not accepted:
                    return (f"SD card: {f.path}: not downloaded: the device is not connected, or the "
                            f"path leads outside the folder")
                target = inside(r.folder, accepted if r.consensys else f.path)
                if target is None:
                    return f"SD card: {f.path}: not downloaded: it would be written outside {r.folder}"
                try:
                    target.parent.mkdir(parents=True, exist_ok=True)
                    held = target.stat().st_size if target.is_file() else None
                except OSError as e:
                    return f"{target}: {e}"
                offset = resume_offset(held, f.size)
                base = p.done
                p.done += offset
                p.resumed_from += offset
                if offset < f.size:
                    problem = await self._download(f, target, offset, base, p)
                    if problem is not None:
                        return problem
                else:
                    self.session.log(f"SD card: {f.path}: already whole in the folder")
                r.done = r.done | {f.path}
                why = unverified(target, f.size, f.path)
                if why is None:
                    r.verified = r.verified + (f.path,)
                    self.session.log(f"SD card: {f.path}: verified, {byte_count(f.size)}")
                else:
                    r.unverified = {**r.unverified, f.path: why}
                    self.session.log(f"WARN SD card: {f.path}: not verified, so not to be deleted ({why})")
                p.done = base + f.size
                self.changes += 1
            self.session.log(f"SD card: downloaded {len(r.done)} file(s), {len(r.verified)} verified, into "
                             f"{r.folder / r.stamp if r.consensys else r.folder}")
            return None
        finally:
            self.progress = None

    async def _download(self, f: SdFile, target: Path, offset: int, base: int, p: SdProgress) -> Optional[str]:
        """Downloads one file from ``offset``, writing its bytes as they come. What failed, or None."""
        try:
            out = open(target, "r+b" if offset > 0 else "wb")
            out.truncate(offset)
        except OSError as e:
            return f"{target}: {e}"
        failed: list[OSError] = []

        def write(at: int, data: bytes) -> None:
            try:
                out.seek(at)
                out.write(data)
            except OSError as e:
                failed.append(e)
            p.done = base + at + len(data)

        with out:
            result = await self.session.sd(lambda pr: pr.sd_download(f.path, offset), write)
        if not result.complete:
            return result.message
        return f"{target}: a write failed: {failed[0]}" if failed else None

    def abort(self) -> None:
        """Stops the download under way: its file is left part held, for Resume."""
        if self.progress is not None:
            self.session.log("SD card: aborting the download")
            self.session.sd_abort()

    # --- Deleting ----------------------------------------------------------------------------------

    async def delete_verified(self) -> Optional[str]:
        """Deletes the verified files from the card, in the order they were downloaded, then the
        folders they leave empty, deepest first, inside data/ and, where the device has them,
        events/ and audio/ (the firmware deletes nothing else), as far as what was listed shows them
        empty: the card refuses a folder that is not. At one depth, they go in the order their files
        were downloaded, a session's folder under data/ before its companions'; a trial's folder
        under events/ or audio/ that the view never listed stays. A delete that is not complete is
        said, and the rest carries on. The view goes up to the nearest folder still there. What
        failed first, or None."""
        if self.run is None or not self.run.verified:
            return "nothing verified to delete"
        return await self._working(self._delete(self.run))

    async def _delete(self, r: SdRun) -> Optional[str]:
        problem: Optional[str] = None
        deleted: list[str] = []
        for path in r.verified:
            result = await self.session.sd(lambda p, path=path: p.sd_delete(path))
            if not result.complete:
                problem = problem or result.message
                continue
            deleted.append(path)
            r.verified = tuple(v for v in r.verified if v != path)
            self._unlist(path)
        # The folders that held them, and the folders above, inside the roots the firmware writes to:
        # deepest first, so that each goes after what it held, and only once it is listed empty; at one
        # depth in the order their files came (the sort keeps it).
        roots = ("data", *(kind.name for _, kind in self._kinds()))
        emptied = dict.fromkeys(folder for path in deleted for folder in folders_above(path)
                                if "/" in folder and folder.split("/", 1)[0] in roots)
        for folder in sorted(emptied, key=lambda d: d.count("/"), reverse=True):
            if self.folders.get(folder) != ():
                continue
            result = await self.session.sd(lambda p, folder=folder: p.sd_delete(folder))
            if not result.complete:
                problem = problem or result.message
                continue
            deleted.append(folder)
            self.folders = {k: v for k, v in self.folders.items() if k != folder}
            self._unlist(folder)
        self.deleted = tuple(deleted)
        at = self.at
        while at != "/" and at not in self.folders:
            at = parent(at)
        self.at = at
        return problem

    def _unlist(self, path: str) -> None:
        """Takes a deleted file or folder out of its folder's listing, if that was listed."""
        folder = parent(path)
        if folder in self.folders:
            self.folders = {**self.folders,
                            folder: tuple(e for e in self.folders[folder] if child(folder, e.name) != path)}

    async def _working(self, step) -> Optional[str]:
        """Runs ``step`` as the view's one step at a time."""
        if self.busy:
            step.close()
            return "the SD card view is busy"
        self.busy = True
        self.changes += 1
        try:
            return await step
        finally:
            self.busy = False
            self.changes += 1


def inside(folder: Path, relative: str) -> Optional[Path]:
    """The file ``relative`` (a path on the card, or its backup path) names under ``folder``, or None
    where it would lie anywhere else: ``..``, a rooted path or a drive taking it out
    (bindings/CAPTURE.md). A file is made only inside the folder chosen."""
    base = folder.resolve()
    target = (base / relative).resolve()
    return target if base in target.parents else None


def child(folder: str, name: str) -> str:
    """An entry's path on the card: the root's entries have no leading /."""
    return name if folder == "/" else f"{folder}/{name}"


def parent(path: str) -> str:
    return path.rsplit("/", 1)[0] if "/" in path else "/"


def folders_above(path: str) -> list[str]:
    """The folders a path is in, nearest first, the root left out."""
    folders = []
    while "/" in path:
        path = parent(path)
        folders.append(path)
    return folders


def import_stamp(at: Optional[float] = None) -> str:
    """This host's local time as Consensys names an import's folder: 2026-11-03_14.25.01."""
    return time.strftime("%Y-%m-%d_%H.%M.%S", time.localtime(at))


def resume_offset(held: Optional[int], size: int) -> int:
    """Where a file's download starts, from what the folder holds of it already: none, from the
    start; part of it, from its size; all of it, at its end (nothing left to read); more than the
    card has, which is another file, from the start."""
    return held if held is not None and held <= size else 0


def plan(files: list, consensys: bool, data_path_for_companion) -> list:
    """The files ticked that a download takes, before the data files' companions join them
    (bindings/CAPTURE.md): each once; and with Consensys' backup layout, without the files written
    beside a data file that were ticked themselves (``data_path_for_companion`` knows their paths),
    which stay on the card."""
    once = list({f.path: f for f in files}.values())
    return [f for f in once if data_path_for_companion(f.path) is None] if consensys else once


def companion_file(card_path: str) -> Optional[str]:
    """Which file written beside a data file a path on the card is, by its kind's root and its
    extension (events.EVENT_FILE, WAV or FINGERPRINT_FILE); None for any other, a data file."""
    root = card_path.split("/", 1)[0]
    return COMPANION_FILES.get((root, os.path.splitext(card_path.rsplit("/", 1)[-1])[1].upper()))


def unverified(path: Path, size: int, card_path: str = "") -> Optional[str]:
    """Why a downloaded file is not verified, or None if it is: whole, its size the size the card
    listed, and read without an error by the library: a data file by SdDataFile, with at least one
    record; a file written beside one, by its kind's parser (by ``card_path``: an event file or a
    fingerprint file whole, a WAV by its header with its length)."""
    try:
        held = path.stat().st_size
        if held != size:
            return f"{held} bytes where the card has {size}"
        kind = companion_file(card_path)
        if kind is not None:
            try:
                read_path(kind, path)
                return None
            except ValueError as e:
                return f"not read as {'a' if kind != EVENT_FILE else 'an'} {kind}: {e}"
        with SdDataFile() as reader, open(path, "rb") as file:
            while chunk := file.read(READ_CHUNK):
                reader.receive(chunk)
            reader.finish()
            return None if reader.records > 0 else "no records"
    except SdDataFileError as e:
        return str(e)
    except OSError as e:
        return f"it cannot be read back: {e}"


def byte_count(n: float) -> str:
    """Bytes as the app shows them: 512 B, 2.9 KB, 1.4 MB, 14.84 GB."""
    if n < 1024:
        return f"{n:.0f} B"
    if n < 1024 ** 2:
        return f"{n / 1024:.1f} KB"
    if n < 1024 ** 3:
        return f"{n / 1024 ** 2:.1f} MB"
    return f"{n / 1024 ** 3:.2f} GB"


def last_written(ms: int) -> str:
    """When an entry was last written, in this host's local time, to the minute; empty if the card
    has no date for it. The card's FAT time is the device's clock, which keeps UTC."""
    return time.strftime("%Y-%m-%d %H:%M", time.localtime(ms / 1000)) if ms > 0 else ""
