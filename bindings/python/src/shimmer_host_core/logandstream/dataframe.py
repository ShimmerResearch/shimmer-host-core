"""Samples as a pandas DataFrame (``pip install shimmer-host-core[pandas]``): an SD data file, a logging
session's files, or the samples a stream gave, one row per sample and one column per channel.

    from shimmer_host_core.logandstream import sd_file_dataframe, sd_session_dataframe

    df = sd_file_dataframe("2026-12-16_10.00.00/000")     # one file
    df = sd_session_dataframe("2026-12-16_10.00.00")      # every file of the session, as one recording
    df["Accel_LN_X_CAL"].plot()

    with Session.ble(address) as s:
        df = s.stream_dataframe(5)                        # 5 s of samples

The columns come in the library's order, each channel calibrated then raw. Each is named as Shimmer
Capture's recordings name them (bindings/CAPTURE.md, "Files"): the channel's name with ``_CAL`` for
calibrated, or ``_RAW`` for as the device sent it (``Accel_LN_X_CAL``, ``Timestamp_RAW``).
``df.attrs`` holds what goes with them:

- ``units``: each column's units, as the library gives them (``m/(s^2)``, ``ms``, ``Ticks``).
- ``sampling_rate``: in Hz.
- ``device``: what the file's header, or the handshake, said of the device.
- For an SD file or session, ``dropped_records``: records the library did not give as samples (a
  record the firmware never stamped, or bytes at the end that are not a whole record).

The values are the library's, every one a float64, as it gives them: nothing is resampled, filled
in, rounded or left out. A file logged with SD sync is refused (``SdDataFileError``), as
``SdDataFile`` refuses it; Consensys PRO imports it.

pandas is imported when one of these is called, so the rest of the package needs it not.
"""

from __future__ import annotations

import os
import warnings
from pathlib import Path
from typing import Any, Iterable, Optional, Sequence, Union

from ..events import Event, EventType
from .protocol import Channel, Format
from .sd_data_file import SdDataFile, SdDataFileError
from .sd_session import SdSession

READ_CHUNK = 1 << 20
"""How much of a file is passed to the reader at a time."""


def column_name(channel: Channel) -> str:
    """A channel's column: its name with ``_CAL`` (calibrated) or ``_RAW`` (as the device sent it)."""
    return channel.name + ("_RAW" if channel.format is Format.RAW else "_CAL")


def column_names(channels: Sequence[Channel]) -> list[str]:
    """Each channel's column, in order. Raises ValueError if two channels would share one."""
    names = [column_name(c) for c in channels]
    seen = set()
    for n in names:
        if n in seen:
            raise ValueError(f"two channels are both {n}")
        seen.add(n)
    return names


def samples_dataframe(
    samples: Iterable[Sequence[float]],
    channels: Sequence[Channel],
    *,
    sampling_rate: Optional[float] = None,
    device: Optional[str] = None,
) -> Any:
    """A DataFrame of ``samples``, each one value per channel in the order of ``channels``: what
    ``Session.stream`` returns, or the values of SAMPLE events. Raises ValueError for a sample with
    another number of values."""
    pd, np = _pandas()
    columns = column_names(channels)
    rows = [tuple(s) for s in samples]
    for i, row in enumerate(rows):
        if len(row) != len(columns):
            raise ValueError(f"sample {i} has {len(row)} values for {len(columns)} channels")
    data = np.asarray(rows, dtype=np.float64).reshape(len(rows), len(columns))
    frame = pd.DataFrame(data, columns=columns)
    frame.attrs["units"] = {name: c.units for name, c in zip(columns, channels)}
    frame.attrs["sampling_rate"] = sampling_rate
    frame.attrs["device"] = device
    return frame


def sd_file_dataframe(path: Union[str, os.PathLike]) -> Any:
    """One SD data file (``000``, ``001``, ... in a session's folder), read by ``SdDataFile``, as a
    DataFrame. Raises ``SdDataFileError`` for a file this library does not read (one logged with SD
    sync, for one)."""
    _pandas()  # before the file is read: the reason to stop, if pandas is missing
    samples: list = []
    device: list = []
    with SdDataFile() as f, open(path, "rb") as file:
        while chunk := file.read(READ_CHUNK):
            _take(f.receive(chunk), samples, device)
        _take(f.finish(), samples, device)
        frame = samples_dataframe(samples, f.channels, sampling_rate=f.sampling_rate, device=_first(device))
        frame.attrs["dropped_records"] = f.dropped_records
    return frame


def sd_session_dataframe(folder: Union[str, os.PathLike], *, skip_refused: bool = False) -> Any:
    """Every data file of one logging session (the files ``000``, ``001``, ... in its folder), read
    one after another as one recording by ``SdSession``, as a DataFrame. A name with a dot in the
    folder is not a data file, and is left out.

    A file whose header is not the first file's (another trial, rate or set of sensors), or that this
    library does not read, is refused. By default that raises ``SdDataFileError``, naming the file and
    saying why. With ``skip_refused``, the session goes on without it, as Consensys does: a warning
    says so, and ``attrs["refused"]`` lists each refusal. Either way, a session in which no file
    holds a sample raises ``SdDataFileError``. ``attrs["files"]`` lists the files read, in order."""
    _pandas()
    folder = Path(folder)
    names = SdSession.choose_files([p.name for p in folder.iterdir() if p.is_file()])
    samples: list = []
    device: list = []
    refused: list[str] = []
    with SdSession() as s:

        def take(events: list[Event]) -> None:
            for e in events:
                if e.type is EventType.ERROR:
                    message = e.message or "a file was refused"
                    if not skip_refused:
                        raise SdDataFileError(message, [])
                    warnings.warn(message, stacklevel=3)
                    refused.append(message)
            _take(events, samples, device)

        for name in names:
            take(s.start_file(name))
            with open(folder / name, "rb") as file:
                while chunk := file.read(READ_CHUNK):
                    take(s.receive(chunk))
            take(s.finish_file())
        events = s.finish()
        errors = [e.message for e in events if e.type is EventType.ERROR]
        if not samples:
            raise SdDataFileError(errors[0] if errors else "no file of the session held a sample", [])
        take(events)
        frame = samples_dataframe(samples, s.channels, sampling_rate=s.sampling_rate, device=_first(device))
        frame.attrs["dropped_records"] = s.dropped_records
    frame.attrs["files"] = names
    frame.attrs["refused"] = refused
    return frame


def _take(events: list[Event], samples: list, device: list) -> None:
    for e in events:
        if e.type is EventType.SAMPLE:
            samples.append(e.values)
        elif e.type is EventType.INITIALISED:
            device.append(e.message)


def _first(found: list) -> Optional[str]:
    return found[0] if found else None


def _pandas() -> tuple:
    try:
        import numpy
        import pandas
    except ImportError:
        raise ImportError(
            "a DataFrame needs pandas: pip install shimmer-host-core[pandas]"
        ) from None
    return pandas, numpy
