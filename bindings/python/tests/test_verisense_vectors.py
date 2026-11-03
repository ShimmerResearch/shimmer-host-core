"""Every Verisense vector file (conformance/verisense; see conformance/README.md) replayed through the
Python binding: each call made through VerisenseMessages or VerisenseOperationalConfig, and what it
gave written back in the vectors' form, must be the file's lines exactly. Numbers are compared as
their IEEE bits."""

from __future__ import annotations

import struct
from pathlib import Path
from typing import Callable, Optional

import pytest

from shimmer_logandstream import (
    VerisenseMessages,
    VerisenseOperationalConfig,
    VerisensePayloadKind,
    VerisenseRequest,
)

VECTORS = Path(__file__).resolve().parents[3] / "conformance" / "verisense"
HEADER = "shimmer-logandstream-verisense-vectors\t1"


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


def changed(c: VerisenseOperationalConfig, change: Callable[[], list[str]]) -> list[str]:
    """A change's outcome in the vectors' form: ok and its notes, or why it was refused; the bytes."""
    try:
        lines = ["ok"] + [f"note\t{n}" for n in change()]
    except ValueError as e:
        lines = [f"refused\t{e}"]
    return lines + [f"bytes\t{c.bytes.hex()}"]


class Replay:
    """One file's handles: the messages for the whole file, a configuration from each config call
    to the next."""

    def __init__(self) -> None:
        self.m = VerisenseMessages()
        self.c: Optional[VerisenseOperationalConfig] = None

    def close(self) -> None:
        self.m.close()
        if self.c is not None:
            self.c.close()

    def call(self, call: list[str]) -> list[str]:
        m, op = self.m, call[1]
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
        raise AssertionError(f"unknown call {op}")


def vector_files() -> list[str]:
    return sorted(p.name for p in VECTORS.glob("*.vectors"))


def test_there_are_vectors() -> None:
    assert len(vector_files()) == 4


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
