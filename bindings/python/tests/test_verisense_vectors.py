"""Every Verisense vector file (conformance/verisense; see conformance/README.md) replayed through the
Python binding: each call made through VerisenseMessages, VerisenseOperationalConfig,
VerisenseDataStream, VerisenseDataFile, VerisenseCalibration or verisense_utilities, and what it gave written back in the vectors' form, must be
the file's lines exactly. Numbers are compared as their IEEE bits."""

from __future__ import annotations

import struct
from pathlib import Path
from typing import Callable, Optional

import pytest

from shimmer_host_core.verisense import (
    VerisenseCalibration,
    VerisenseDataBlock,
    VerisenseDataFile,
    VerisenseDataStream,
    VerisenseMessages,
    VerisenseOperationalConfig,
    VerisensePayloadKind,
    VerisenseRequest,
    utilities as verisense_utilities,
)

VECTORS = Path(__file__).resolve().parents[3] / "conformance" / "verisense"
HEADER = "shimmer-host-core-verisense-vectors\t1"


def bits(value: float) -> str:
    return f"{struct.unpack('<Q', struct.pack('<d', value))[0]:016x}"


def request(m: VerisenseMessages, name: str, time_ms: int, data: bytes) -> bytes:
    """A request by the name the vectors give it, through the method a host would call."""
    if name == "write_time":
        return m.write_time(time_ms)
    if name == "write_production_config":
        return m.write_production_config(data)
    if name == "write_operational_config":
        return m.write_operational_config(data)
    if name == "read_ble_link_parameters":
        return m.read_ble_link_parameters(data or None)
    if name == "write_ble_link_optimisation":
        return m.write_ble_link_optimisation(data or None)
    return m.request(VerisenseRequest[name.upper()])


def field_lines(fields: dict) -> list[str]:
    """A record's fields in the vectors' form."""
    return [
        f"text\t{key}\t{value}" if isinstance(value, str) else f"number\t{key}\t{bits(value)}"
        for key, value in fields.items()
    ]


def block_lines(b: VerisenseDataBlock) -> list[str]:
    """A block in the vectors' form: its fields, its channels, its times, its values channel by
    channel."""
    lines = field_lines(b.fields)
    lines += [f"channel\t{c.name}\t{c.units}\t{int(c.has_raw)}" for c in b.channels]
    lines.append("times\t" + " ".join(bits(t) for t in b.times))
    lines.append("calibrated\t" + " ".join(bits(v) for column in b.calibrated for v in column))
    lines.append("raw\t" + " ".join(bits(v) for column in b.raw for v in column))
    return lines


def file_lines(i: int, f: VerisenseDataFile) -> list[str]:
    """A file in the vectors' form: each payload's fields and blocks, then each problem's fields."""
    lines = [f"file\t{i}"]
    for p, payload in enumerate(f.payloads):
        lines += [f"payload\t{p}", *field_lines(payload.fields)]
        for b, block in enumerate(payload.blocks):
            lines += [f"block\t{b}", *block_lines(block)]
    for k, problem in enumerate(f.problems):
        lines += [f"problem\t{k}", *field_lines(problem)]
    return lines


def changed(c: VerisenseOperationalConfig, change: Callable[[], list[str]]) -> list[str]:
    """A change's outcome in the vectors' form: ok and its notes, or why it was refused; the bytes."""
    try:
        lines = ["ok"] + [f"note\t{n}" for n in change()]
    except ValueError as e:
        lines = [f"refused\t{e}"]
    return lines + [f"bytes\t{c.bytes.hex()}"]


class Replay:
    """One file's handles: the messages for the whole file, a configuration from each config call
    to the next, a stream from each stream call, and the files read since each files call."""

    def __init__(self) -> None:
        self.m = VerisenseMessages()
        self.c: Optional[VerisenseOperationalConfig] = None
        self.stream: Optional[VerisenseDataStream] = None
        self.files: list[bytes] = []
        self.calibration: Optional[VerisenseCalibration] = None
        self.files_calibration: Optional[VerisenseCalibration] = None

    def close(self) -> None:
        self.m.close()
        if self.c is not None:
            self.c.close()
        if self.stream is not None:
            self.stream.close()

    def call(self, call: list[str]) -> list[str]:
        m, op = self.m, call[1]
        if op == "usbdfurefused":
            return [f"usbdfurefused\t{int(VerisenseMessages.usb_dfu_refused(int(call[2], 16)))}"]
        if op == "calibration":
            self.calibration = None
            return []
        if op == "parsecalibration":
            try:
                self.calibration = VerisenseCalibration.parse(bytes.fromhex(call[2]))
            except ValueError as e:
                self.calibration = None
                return [f"refused\t{e}"]
            return calibration_lines(self.calibration)
        if op == "seed":
            self.calibration = VerisenseCalibration.seed(*(int(n) for n in call[2:7]))
            return calibration_lines(self.calibration)
        if op == "imu":
            imu = self.calibration.imu(int(call[2]), int(call[3])) if self.calibration is not None else None
            if imu is None:
                return ["imu\tnone"]
            values = [*imu.bias, *imu.sensitivity, *(v for row in imu.alignment for v in row)]
            return ["imu\t" + " ".join(bits(v) for v in values)]
        if op == "calibrationcrc":
            return [f"crc\t{VerisenseCalibration.crc(bytes.fromhex(call[2]))}"]
        if op == "calibrationsensors":
            return ["\t".join(["sensors", *(str(i) for i in VerisenseCalibration.sensors(int(call[2]), int(call[3])))])]
        if op == "hasblob":
            return [f"hasblob\t{int(VerisenseCalibration.firmware_has_blob(*(int(n) for n in call[2:5])))}"]
        if op == "streamcalibration":
            assert self.stream is not None
            self.stream.set_calibration(self.calibration if call[2] == "1" else None)
            return []
        if op == "filescalibration":
            self.files_calibration = self.calibration if call[2] == "1" else None
            return []
        if op == "request":
            try:
                return [f"request\t{request(m, call[2], int(call[3]), bytes.fromhex(call[4])).hex()}"]
            except ValueError as e:
                return [f"refused\t{e}"]
        if op == "receive":
            return [
                f"message\t{r.header:02x}\t{r.payload.hex()}" if r.is_message else f"dropped\t{r.dropped}"
                for r in m.receive(bytes.fromhex(call[2]))
            ]
        if op == "reset":
            m.reset()
            return []
        if op == "payload":
            try:
                p = m.parse_payload(VerisensePayloadKind[call[2].upper()], bytes.fromhex(call[3]))
            except ValueError as e:
                return [f"refused\t{e}"]
            lines = []
            for i, record in enumerate((p.fields, *p.entries)):
                lines.append(f"record\t{i}")
                for key, value in record.items():
                    lines.append(f"text\t{key}\t{value}" if isinstance(value, str) else f"number\t{key}\t{bits(value)}")
            return lines
        if op == "crccheck":
            return [f"crccheck\t{int(VerisenseMessages.crc_check(bytes.fromhex(call[2])))}"]
        if op == "stream":
            if self.stream is not None:
                self.stream.close()
            with VerisenseOperationalConfig(bytes.fromhex(call[7]), *(int(n) for n in call[2:7])) as config:
                self.stream = VerisenseDataStream(config)
            return []
        if op == "decode":
            assert self.stream is not None
            try:
                return block_lines(self.stream.decode(bytes.fromhex(call[2])))
            except ValueError as e:
                return [f"refused\t{e}"]
        if op == "files":
            self.files = []
            return []
        if op == "read":
            self.files.append(bytes.fromhex(call[2]))
            return file_lines(len(self.files) - 1, VerisenseDataFile.read(self.files[-1], self.files_calibration))
        if op == "recover":
            recovered = VerisenseDataFile.recover_rtc(self.files, self.files_calibration)
            return [line for i, f in enumerate(recovered) for line in file_lines(i, f)]
        if op == "config":
            if self.c is not None:
                self.c.close()
                self.c = None
            try:
                self.c = VerisenseOperationalConfig(bytes.fromhex(call[7]), *(int(n) for n in call[2:7]))
            except ValueError:
                return ["config\tnone"]
            c = self.c
            lines = [f"bytes\t{c.bytes.hex()}"]
            for s in c.settings:
                lines.append(f"setting\t{s.key}\t{s.label}\t{c.get(s.key)}")
                lines += [f"option\t{o.value}\t{o.label}" for o in s.options]
            lines += [f"sensor\t{key}\t{int(c.sensor_enabled(key))}" for key in c.sensors]
            return lines
        if op in UTILITIES or op == "parsename":
            return utility_lines(call)
        c = self.c
        assert c is not None
        if op == "set":
            return changed(c, lambda: c.set(call[2], int(call[3])))
        if op == "get":
            try:
                return [f"value\t{c.get(call[2])}"]
            except ValueError as e:
                return [f"refused\t{e}"]
        if op == "sensor":
            return changed(c, lambda: c.set_sensor_enabled(call[2], call[3] == "1"))
        if op == "ppgneedshub":
            return [f"ppgneedshub	{int(c.ppg_needs_algorithm_hub)}"]
        if op == "hubissues":
            issues = c.algorithm_hub_issues()
            return [f"issues	{len(issues)}", *(f"issue	{key}	{message}" for key, message in issues)]
        raise AssertionError(f"unknown call {op}")


def maybe(what: str, text: Optional[str]) -> str:
    """A utility's text in the vectors' form, or none."""
    return f"{what}\tnone" if text is None else f"{what}\t{text}"


# A host's utilities (C ABI 23): each call's one line, made through verisense_utilities.
UTILITIES: dict[str, Callable[[list[str]], str]] = {
    "pairingpin": lambda a: f"pin\t{verisense_utilities.pairing_pin(a[0])}",
    "defaultpasskey": lambda a: maybe("passkey", verisense_utilities.default_passkey_for_id(a[0])),
    "buildname": lambda a: maybe("name", verisense_utilities.build_advertised_name(a[0], a[1], a[2])),
    "macid": lambda a: maybe("macid", verisense_utilities.mac_id_from_name(a[0])),
    "filetag": lambda a: f"filetag\t{verisense_utilities.device_file_tag(a[0])}",
    "binaryfilename": lambda a: f"filename\t{verisense_utilities.upload_binary_file_name(int(a[0]), int(a[1]))}",
    "calibrationfilename": lambda a: f"filename\t{verisense_utilities.calibration_file_name(int(a[0]), int(a[1]))}",
    "csvfilename": lambda a: f"filename\t{verisense_utilities.parsed_csv_file_name(int(a[0]), a[1], int(a[2]))}",
    "folders": lambda a: "\t".join(
        ["folders", verisense_utilities.BINARY_FILES, verisense_utilities.CALIBRATION_PARAMETERS,
         verisense_utilities.SENSOR_CALIBRATION]
    ),
    "sensorfolders": lambda a: "\t".join(["segments", *verisense_utilities.sensor_folder_segments(a[0], a[1], a[2])]),
    "duplicate": lambda a: f"filename\t{verisense_utilities.apply_duplicate_suffix(a[0], int(a[1]))}",
    "nextavailable": lambda a: f"filename\t{verisense_utilities.next_available_duplicate_file_name(a[0], a[1:])}",
    "chargerstatus": lambda a: f"charger\t{verisense_utilities.charger_status_text(*(int(n) for n in a[:4]))}",
    "firmwaretext": lambda a: f"firmware\t{verisense_utilities.firmware_version_text(*(int(n) for n in a[:3]))}",
}


def utility_lines(call: list[str]) -> list[str]:
    """A utility call's line; a refusal, the library's reason, as the vectors' refused line."""
    op, args = call[1], call[2:]
    if op == "parsename":
        name = verisense_utilities.parse_advertised_name(args[0])
        return ["name\tnone" if name is None else f"name\t{name.prefix}\t{name.passkey_id}\t{name.unique_id}"]
    try:
        return [UTILITIES[op](args)]
    except ValueError as e:
        return [f"refused\t{e}"]


def calibration_lines(c: VerisenseCalibration) -> list[str]:
    """A blob in the vectors' form: its bytes, its header's values, each block's values and data."""
    header = [c.format_version, *c.hardware, *c.firmware, c.reserved]
    lines = [f"bytes\t{c.bytes.hex()}", "header\t" + " ".join(bits(float(v)) for v in header)]
    for i, b in enumerate(c.blocks):
        values = " ".join(bits(float(v)) for v in (b.sensor_id, b.range, b.quality, b.time_s))
        lines.append(f"block\t{i}\t{values}\t{b.data.hex()}")
    return lines


def vector_files() -> list[str]:
    return sorted(p.name for p in VECTORS.glob("*.vectors"))


def test_there_are_vectors() -> None:
    assert len(vector_files()) == 9


@pytest.mark.parametrize("name", vector_files())
def test_vectors_replay_identically(name: str) -> None:
    lines = (VECTORS / name).read_text(encoding="utf-8").splitlines()
    assert lines[0] == HEADER
    replay = Replay()
    try:
        i = 1
        while i < len(lines):
            call = lines[i].split("\t")
            assert call[0] == "call", f"line {i + 1}"
            end = i + 1
            while end < len(lines) and not lines[end].startswith("call\t"):
                end += 1
            assert replay.call(call) == lines[i + 1 : end], f"the output of the call on line {i + 1}"
            i = end
    finally:
        replay.close()
