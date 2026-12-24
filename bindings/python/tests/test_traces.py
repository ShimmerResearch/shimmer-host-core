"""Every conformance trace (conformance/traces; see conformance/README.md) replayed through the
Python binding: each call made through LogAndStreamProtocol, or for an SD trace through SdDataFile,
a module update's through If820Update, a dock's through DockProtocol, a base's through
SmartDockProtocol (and a DockProtocol on its Shimmer's UART), an SD session's through SdSession,
a factory report's through FactoryTestReport and a file records trace's through FileRecords, a
Verisense session's through VerisenseSession (its operations among it) and
VerisenseConnectRetry, a Verisense DFU's through VerisenseDfu and VerisenseDfuAttempts, a
button mode trace's through split_button_mode and its kin, a reconnect trace's through
Reconnector and plan_stream_resume, and a NeuroLynQ Span's through SpanProtocol, and what it
produced written back in the trace's form, must be the trace's lines exactly. Values are compared
as their IEEE bits."""

from __future__ import annotations

import math
import struct
from dataclasses import astuple
from pathlib import Path
from typing import Optional

import pytest

from shimmer_host_core import (
    AbandonReason,
    FactoryTestReport,
    FileRecords,
    EventType,
    Output,
    ReconnectAction,
    ReconnectActionKind,
    ReconnectOutcome,
    ReconnectPolicy,
    Reconnector,
)
from shimmer_host_core.if820 import If820Update
from shimmer_host_core.logandstream import (
    AudioStatus,
    AudioSupport,
    ButtonLogging,
    ButtonMode,
    Configuration,
    DeviceStatus,
    DockProtocol,
    DockResult,
    EventChannelStatus,
    EventRecord,
    EventStreamResult,
    Format,
    LogAndStreamProtocol,
    NameField,
    Names,
    NamesResult,
    SdDataFile,
    SdDataFileError,
    SdResult,
    SdSession,
    StreamResumeAction,
    Timeline,
    button_logging_options,
    can_record_presses_with,
    join_button_mode,
    plan_stream_resume,
    split_button_mode,
    with_press_recording,
)
from shimmer_host_core.neurolynq import NodeData, NodeStatus, RadioFrame, SpanProtocol, SpanResult, SpanSettings
from shimmer_host_core.smartdock import ActiveSlot, SlotAccess, SmartDockProtocol, SmartDockResult
from shimmer_host_core.verisense import (
    VerisenseCause,
    VerisenseConnectRetry,
    VerisenseDebugCommand,
    VerisenseDfu,
    VerisenseDfuAttempts,
    VerisenseDfuOutcome,
    VerisenseEventType,
    VerisenseHardwareTest,
    VerisenseLink,
    VerisenseOperation,
    VerisenseQuery,
    VerisenseSession,
)

TRACES = Path(__file__).resolve().parents[3] / "conformance" / "traces"
HEADER = "shimmer-host-core-trace\t1"
SD_HEADER = "shimmer-host-core-sd-trace\t1"
IF820_HEADER = "shimmer-host-core-if820-trace\t1"
DOCK_HEADER = "shimmer-host-core-dock-trace\t1"
SMART_DOCK_HEADER = "shimmer-host-core-smart-dock-trace\t1"
SD_SESSION_HEADER = "shimmer-host-core-sd-session-trace\t1"
FACTORY_REPORT_HEADER = "shimmer-host-core-factory-report-trace\t1"
FILE_RECORDS_HEADER = "shimmer-host-core-file-records-trace\t1"
VERISENSE_SESSION_HEADER = "shimmer-host-core-verisense-session-trace\t1"
VERISENSE_DFU_HEADER = "shimmer-host-core-verisense-dfu-trace\t1"
BUTTON_MODE_HEADER = "shimmer-host-core-button-mode-trace\t1"
RECONNECT_HEADER = "shimmer-host-core-reconnect-trace\t1"
# A NeuroLynQ Span's (C ABI 41).
SPAN_HEADER = "shimmer-host-core-span-trace\t1"


def bits(value: float) -> str:
    return f"{struct.unpack('<Q', struct.pack('<d', value))[0]:016x}"


def calibration(values: str) -> tuple[list[float], list[float], list[float]]:
    """A writecalibration call's 15 values, from their IEEE bits: offset, sensitivity, alignment."""
    v = [struct.unpack(">d", bytes.fromhex(b))[0] for b in values.split(" ")]
    return v[0:3], v[3:6], v[6:15]


def typed_values(result) -> list[float]:
    """A typed result's numbers as the C ABI's values again, None as -1, so that its reading of the
    values is checked too."""
    return [-1.0 if v is None else float(v) for v in astuple(result) if not isinstance(v, str)]


# The event channel's and audio recording's events (C ABI 22): the trace's name for each, and the
# typed result its values are written from.
EVENT_CHANNEL_EVENTS = {
    EventType.EVENT_STREAM_RESULT: ("eventstream", EventStreamResult.of),
    EventType.EVENT_RECORD: ("eventrecord", EventRecord.of),
    EventType.EVENT_CHANNEL_STATUS: ("eventstatus", EventChannelStatus.of),
    EventType.AUDIO_SUPPORT: ("audiosupport", AudioSupport.of),
    EventType.AUDIO_STATUS: ("audiostatus", AudioStatus.of),
}


def trace_lines(out, p: LogAndStreamProtocol) -> list[str]:
    """A call's output in the trace's form: writes, events, the next deadline."""
    lines = [f"write\t{w.hex()}" for w in out.writes]
    lines += event_lines(out.events, p.channels)
    deadline = p.next_deadline
    lines.append("deadline\tnone" if deadline is None else f"deadline\t{deadline}")
    return lines


def event_lines(events, channels) -> list[str]:
    """Events in the trace's form; INITIALISED is followed by the channel list."""
    lines = []
    for e in events:
        if e.type is EventType.STATE_CHANGED:
            lines.append(f"event\tstate\t{e.state.name}")
        elif e.type is EventType.INITIALISED:
            lines.append(f"event\tinitialised\t{e.message}")
            for c in channels:
                fmt = "CAL" if c.format is Format.CALIBRATED else "UNCAL"
                lines.append(f"channel\t{fmt}\t{c.units}\t{c.name}")
        elif e.type is EventType.SAMPLE:
            lines.append(f"event\tsample\t{e.packet.hex()}\t{' '.join(bits(v) for v in e.values)}")
        elif e.type is EventType.DATA_RATE_PROGRESS:
            lines.append(f"event\trateprogress\t{' '.join(bits(v) for v in e.values)}")
        elif e.type is EventType.DATA_RATE_RESULT:
            lines.append(f"event\trateresult\t{' '.join(bits(v) for v in e.values)}\t{e.message}")
        elif e.type is EventType.CONFIGURATION_RESULT:
            lines.append(f"event\tconfigresult\t{' '.join(bits(v) for v in e.values)}\t{e.message}")
        elif e.type is EventType.BATTERY:
            lines.append(f"event\tbattery\t{' '.join(bits(v) for v in e.values)}\t{e.message}")
        elif e.type is EventType.STATUS:
            # From the typed status: its eleven flags, the audio two among them, None where -1.
            lines.append(f"event\tstatus\t{' '.join(bits(v) for v in typed_values(DeviceStatus.of(e)))}\t{e.message}")
        elif e.type in EVENT_CHANNEL_EVENTS:
            name, typed = EVENT_CHANNEL_EVENTS[e.type]
            lines.append(f"event\t{name}\t{' '.join(bits(v) for v in typed_values(typed(e)))}\t{e.message}")
        elif e.type is EventType.REAL_TIME_CLOCK:
            lines.append(f"event\tclock\t{' '.join(bits(v) for v in e.values)}")
        elif e.type is EventType.LOGGING_RESULT:
            lines.append(f"event\tloggingresult\t{' '.join(bits(v) for v in e.values)}\t{e.message}")
        elif e.type is EventType.FACTORY_TEST_RESULT:
            report = e.message.encode("utf-8").hex()
            lines.append(f"event\tfactorytest\t{' '.join(bits(v) for v in e.values)}\t{report}")
        elif e.type is EventType.FACTORY_TEST_REPORT_TEXT:
            lines.append(f"event\tfactorytestreporttext\t{e.message.encode('utf-8').hex()}")
        elif e.type is EventType.COMMAND_RESULT:
            lines.append(f"event\tcommandresult\t{' '.join(bits(v) for v in e.values)}\t{e.message}")
        elif e.type is EventType.SD_RESULT:
            # From the typed result, so that its reading of the values is checked too.
            sd = SdResult.of(e)
            lines.append(f"event\tsdresult\t{' '.join(bits(v) for v in sd.values)}\t{sd.message}")
            for entry in sd.entries:
                lines.append(f"sdentry\t{' '.join(bits(v) for v in entry.values)}\t{entry.name}")
        elif e.type is EventType.NAMES_RESULT:
            n = NamesResult.of(e)
            values = (1.0 if n.complete else 0.0, float(n.command), -1.0 if n.valid is None else float(n.valid))
            lines.append(f"event\tnamesresult\t{' '.join(bits(v) for v in values)}\t{n.message}")
        elif e.type is EventType.SD_DATA:
            lines.append(f"event\tsddata\t{bits(float(e.sd_offset))}\t{e.packet.hex()}")
        else:
            name = {EventType.ERROR: "error", EventType.DISCARDED: "discarded", EventType.LINK_LOST: "linklost"}
            lines.append(f"event\t{name[e.type]}\t{e.message}")
    return lines


CALLS = {
    "connect": lambda p, m, w, arg: p.connect(m, w),
    "receive": lambda p, m, w, arg: p.receive(bytes.fromhex(arg), m, w),
    "tick": lambda p, m, w, arg: p.tick(m, w),
    "start": lambda p, m, w, arg: p.start_streaming(m, w),
    "stop": lambda p, m, w, arg: p.stop_streaming(m, w),
    "ratetest": lambda p, m, w, arg: p.start_data_rate_test(int(arg), m, w),
    "samplingrate": lambda p, m, w, arg: p.set_sampling_rate(
        struct.unpack(">d", bytes.fromhex(arg))[0], m, w
    ),
    "writeconfig": lambda p, m, w, arg: p.write_configuration(bytes.fromhex(arg), m, w),
    "writeexg": lambda p, m, w, arg: p.write_exg_registers(bytes.fromhex(arg), m, w),
    # The sensor ID, the range, then 15 values as their IEEE bits: offset, sensitivity, alignment.
    "writecalibration": lambda p, m, w, sensor_id, rng, values: p.write_calibration(
        int(sensor_id), int(rng), *calibration(values), m, w
    ),
    "readclock": lambda p, m, w, arg: p.read_real_time_clock(m, w),
    "setclock": lambda p, m, w, arg: p.set_real_time_clock(m, w),
    "setclockat": lambda p, m, w, arg: p.set_real_time_clock_at(int(arg), m, w),
    "autoclock": lambda p, m, w, arg: (p.set_auto_clock(arg == "1"), Output([], []))[1],
    "keepalive": lambda p, m, w, on: keep_alive(p, on),
    "streamkeepalive": lambda p, m, w, on: stream_keep_alive(p, on),
    "firststreamquiet": lambda p, m, w, on: first_stream_quiet(p, on),
    "sensorclocktime": lambda p, m, w, on: sensor_clock_time(p, on),
    "handshakecrc": lambda p, m, w, mode: (p.set_handshake_crc_mode(int(mode)), Output([], []))[1],
    "inquire": lambda p, m, w, arg: p.inquire(m, w),
    "readcalibdump": lambda p, m, w, arg: p.read_calibration_dump(m, w),
    "startlogging": lambda p, m, w, arg: p.start_logging(m, w),
    "stoplogging": lambda p, m, w, arg: p.stop_logging(m, w),
    "factorytest": lambda p, m, w, arg: p.start_factory_test(int(arg), m, w),
    "readbtversion": lambda p, m, w, arg: p.read_bluetooth_module_version(m, w),
    "toggleled": lambda p, m, w, arg: p.toggle_led(m, w),
    "updatesdlogconfig": lambda p, m, w, arg: p.update_sd_log_config(m, w),
    "crcmode": lambda p, m, w, mode: p.set_crc_mode(int(mode), m, w),
    "updatecalibdump": lambda p, m, w, arg: p.update_calibration_dump(m, w),
    "readconfig": lambda p, m, w, arg: p.read_configuration(m, w),
    "writecalibdump": lambda p, m, w, data: p.write_calibration_dump(bytes.fromhex(data), m, w),
    # The rate as its IEEE bits (all zero: unchanged), the sensors as hex or "-", the GSR range and
    # the internal expansion power in decimal (-1 for unchanged).
    "runsettings": lambda p, m, w, rate, sensors, gsr, power: p.write_running_settings(
        struct.unpack(">d", bytes.fromhex(rate))[0] or None,
        None if sensors == "-" else bytes.fromhex(sensors),
        None if int(gsr) < 0 else int(gsr),
        None if int(power) < 0 else int(power),
        m,
        w,
    ),
    "readinfomem": lambda p, m, w, offset, length: p.read_configuration_memory(int(offset), int(length), m, w),
    "writeinfomem": lambda p, m, w, offset, data: p.write_configuration_memory(int(offset), bytes.fromhex(data), m, w),
    "readcardmem": lambda p, m, w, offset, length: p.read_expansion_board_memory(int(offset), int(length), m, w),
    "writecardmem": lambda p, m, w, offset, data: p.write_expansion_board_memory(
        int(offset), bytes.fromhex(data), m, w
    ),
    "configure": lambda p, m, w, data: p.configure(bytes.fromhex(data), m, w),
    "writeboard": lambda p, m, w, board_id, revision, special: p.write_expansion_board(
        int(board_id), int(revision), int(special), m, w
    ),
    "probeevents": lambda p, m, w, arg: p.probe_event_channel(m, w),
    "eventstream": lambda p, m, w, enabled: p.set_event_stream(enabled == "1", m, w),
    "readeventstatus": lambda p, m, w, arg: p.read_event_channel_status(m, w),
    "probeaudio": lambda p, m, w, arg: p.probe_audio(m, w),
    "readaudiostatus": lambda p, m, w, arg: p.read_audio_status(m, w),
    "sdfreespace": lambda p, m, w, arg: p.sd_free_space(m, w),
    "sdlist": lambda p, m, w, start, path: p.sd_list_directory(path, int(start), m, w),
    "sdinfo": lambda p, m, w, path: p.sd_file_info(path, m, w),
    "sddelete": lambda p, m, w, path: p.sd_delete(path, m, w),
    "sddownload": lambda p, m, w, offset, path: p.sd_download(path, int(offset), m, w),
    "sdabort": lambda p, m, w, arg: p.sd_abort(m, w),
    "readnames": lambda p, m, w, arg: p.read_names(m, w),
    "writenames": lambda p, m, w, c, b, u, mf: p.write_names(Names(c, b, u, mf), m, w),
    "restorestocknames": lambda p, m, w, arg: p.restore_stock_names(m, w),
    "rebootondisconnect": lambda p, m, w, arm: p.set_reboot_on_disconnect(arm == "1", m, w),
    # A query: its answer comes first, then the deadline.
    "macaddress": lambda p, m, w, arg: Output([], []),
    "calibrations": lambda p, m, w, arg: Output([], []),
    "rewrittenbytes": lambda p, m, w, arg: Output([], []),
    "sdbackuppath": lambda p, m, w, stamp, card: Output([], []),
    "names": lambda p, m, w, arg: Output([], []),
    "namecheck": lambda p, m, w, field, text: Output([], []),
    "if820unsupported": lambda p, m, w, arg: Output([], []),
    "crc": lambda p, m, w, arg: Output([], []),
    "memoryread": lambda p, m, w, arg: Output([], []),
    "olderconfig": lambda p, m, w, arg: Output([], []),
    "eventchannel": lambda p, m, w, arg: Output([], []),
    "audio": lambda p, m, w, arg: Output([], []),
    "firmwarerules": lambda p, m, w, data: Output([], []),
    "calibdump": lambda p, m, w, arg: Output([], []),
    "inquiry": lambda p, m, w, arg: Output([], []),
    "statusbytes": lambda p, m, w, arg: Output([], []),
    "sensorunavailable": lambda p, m, w, edits, key: Output([], []),
    "exgmodes": lambda p, m, w, edits: Output([], []),
    "raterows": lambda p, m, w, edits: Output([], []),
    "settinggate": lambda p, m, w, edits, key: Output([], []),
    "calibrationwarnings": lambda p, m, w, arg: Output([], []),
    "timeline": lambda p, m, w, arg: Output([], []),
    "startstreamingandlogging": lambda p, m, w, arg: p.start_streaming_and_logging(m, w),
    "stopstreamingandlogging": lambda p, m, w, arg: p.stop_streaming_and_logging(m, w),
    "readbattery": lambda p, m, w, arg: p.read_battery(m, w),
    "readstatus": lambda p, m, w, arg: p.read_status(m, w),
    "linklost": lambda p, m, w, arg: p.link_lost(arg, m, w),
}


def answer(known) -> int:
    """A query's yes, no or not known yet, as the C ABI gives it: 1, 0 or -1."""
    return -1 if known is None else int(known)


def sensor_clock_time(p: LogAndStreamProtocol, on: str) -> Output:
    """C ABI 32: the RealTime channel turned on or off, and read back as it was set. It sends
    nothing."""
    p.set_sensor_clock_time(on == "1")
    assert p.sensor_clock_time is (on == "1")
    return Output([], [])


def first_stream_quiet(p: LogAndStreamProtocol, on: str) -> Output:
    """C ABI 40: the first command's wait turned on or off, and read back as it was set. It sends
    nothing."""
    p.set_first_stream_quiet(on == "1")
    assert p.first_stream_quiet is (on == "1")
    return Output([], [])


def stream_keep_alive(p: LogAndStreamProtocol, on: str) -> Output:
    """C ABI 39: the streaming keep-alive turned on or off, and read back as it was set. It sends
    nothing."""
    p.set_stream_keep_alive(on == "1")
    assert p.stream_keep_alive is (on == "1")
    return Output([], [])


def keep_alive(p: LogAndStreamProtocol, on: str) -> Output:
    """C ABI 38: the keep-alive turned on or off, and read back as it was set. It sends
    nothing."""
    p.set_keep_alive(on == "1")
    assert p.keep_alive is (on == "1")
    return Output([], [])


def timeline_line(t: Optional[Timeline]) -> str:
    """A timeline call's answer: the C ABI's six values written back from the typed result, so
    that its reading of them is checked too; None as the values of a stream not placed yet."""
    if t is None:
        values = (0.0, math.nan, math.nan, 0.0, math.nan, math.nan)
    else:
        values = (
            float(t.source),
            t.first_sample_ms,
            t.uncertainty_ms,
            float(t.recovered_wraps),
            t.wrap_margin_ms,
            t.skew_ms,
        )
    return f"timeline\t{' '.join(bits(v) for v in values)}"


def calibration_warning_lines(warnings: list) -> list[str]:
    """A calibrationwarnings call's answer: a line per warning, its key then its message; nothing
    when there are none."""
    return [f"calibrationwarning\t{w.key}\t{w.message}" for w in warnings]


def firmware_rules_line(p: LogAndStreamProtocol, data: bytes) -> str:
    """A firmwarerules call's answer: a configuration of the trace's bytes for the connected
    device, the firmware's checks made on it, and its bytes afterwards; none where the bytes make
    no configuration."""
    d = p.device_identity
    try:
        c = Configuration(
            data,
            d.hardware_version,
            d.firmware_major,
            d.firmware_minor,
            d.firmware_internal,
            d.expansion_board_id,
            d.expansion_board_revision,
            d.expansion_board_special,
        )
    except ValueError:
        return "firmwarerules\tnone"
    with c:
        changed = c.apply_firmware_rules(p)
        return f"firmwarerules\t{changed}\t{c.bytes.hex()}"


def config_view_line(p: LogAndStreamProtocol, op: str, edits: str, key: str) -> str:
    """A configuration view's answer: a configuration of the connected device with the trace's
    edits made, and what the view `op` asks of it."""
    c = p.edit_configuration()
    assert c is not None, "a configuration after the handshake"
    with c:
        if edits != "-":
            for edit in edits.split(","):
                name, value = edit.split("=")
                if name.startswith("sensor:"):
                    c.set_sensor_enabled(name[7:], value == "1")
                elif name == "exgmode":
                    c.set_exg_mode(int(value))
                elif name == "eventchannel":
                    c.set_event_channel(value == "1")
                elif name == "audio":
                    c.set_audio(value == "1")
                elif name == "sampling":
                    c.set_sampling_rate(float(value))
                else:
                    c.set(name, int(value))
        if op == "sensorunavailable":
            return f"{op}\t{key}\t{c.sensor_unavailable(key) or 'none'}"
        if op == "settinggate":
            return f"{op}\t{key}\t{c.setting_gate(key) or 'none'}"
        if op == "exgmodes":
            labels = "|".join(m.label for m in c.exg_modes) or "none"
            return f"{op}\t{c.exg_mode}\t{labels}\t{c.bytes.hex()}"
        rows = " ".join(f"{r.sensor}:{bits(r.hz)}:{int(r.covers)}" for r in c.rate_rows) or "none"
        return f"{op}\t{rows}\t{'|'.join(c.problems) or 'none'}"


@pytest.mark.parametrize("trace", sorted(TRACES.glob("*/*.trace"), key=lambda t: t.name), ids=lambda t: t.stem)
def test_replays_identically(trace: Path) -> None:
    lines = trace.read_text(encoding="utf-8").splitlines()
    if lines[0] == SD_HEADER:
        replay_sd_data_file(lines)
        return
    if lines[0] == IF820_HEADER:
        replay_if820_update(lines)
        return
    if lines[0] == DOCK_HEADER:
        replay_dock(lines)
        return
    if lines[0] == SMART_DOCK_HEADER:
        replay_smart_dock(lines)
        return
    if lines[0] == SD_SESSION_HEADER:
        replay_sd_session(lines)
        return
    if lines[0] == FACTORY_REPORT_HEADER:
        replay_factory_report(lines)
        return
    if lines[0] == FILE_RECORDS_HEADER:
        replay_file_records(lines)
        return
    if lines[0] == VERISENSE_SESSION_HEADER:
        replay_verisense_session(lines)
        return
    if lines[0] == VERISENSE_DFU_HEADER:
        replay_verisense_dfu(lines)
        return
    if lines[0] == BUTTON_MODE_HEADER:
        replay_button_mode(lines)
        return
    if lines[0] == RECONNECT_HEADER:
        replay_reconnect(lines)
        return
    if lines[0] == SPAN_HEADER:
        replay_span(lines)
        return
    assert lines[0] == HEADER
    with LogAndStreamProtocol() as p:
        i = 1
        while i < len(lines):
            fields = lines[i].split("\t")
            assert fields[0] == "call", f"line {i + 1}"
            args = fields[4:] or [""]
            out = CALLS[fields[1]](p, int(fields[2]), int(fields[3]), *args)
            end = i + 1
            while end < len(lines) and not lines[end].startswith("call\t"):
                end += 1
            got = [f"macaddress\t{p.mac_address or 'none'}"] if fields[1] == "macaddress" else []
            if fields[1] == "rewrittenbytes":
                got.append(rewritten_bytes_line(p.config_rewritten_ranges))
            if fields[1] == "names":
                r = p.names
                got.append(
                    "names\tnone"
                    if r is None
                    else "\t".join(["names", "1" if r.valid else "0", *(r.names[f] for f in NameField)])
                )
            if fields[1] == "namecheck":
                field, text = NameField(int(args[0])), args[1]
                problem = p.name_problem(field, text) or "none"
                got.append(f"namecheck\t{p.name_limit(field)}\t{problem}\t{p.name_preview(field, text)}\t{p.stock_name(field)}")
            if fields[1] == "if820unsupported":
                got.append(f"if820unsupported\t{p.if820_unsupported or 'none'}")
            if fields[1] == "crc":
                got.append(f"crc\t{p.crc_mode}\t{p.crc_failures}")
            if fields[1] == "memoryread":
                r = p.memory_read
                got.append("memoryread\tnone" if r is None else f"memoryread\t{r.command}\t{r.offset}\t{r.data.hex()}")
            if fields[1] == "calibdump":
                dump = p.calibration_dump
                got.append("calibdump\tnone" if dump is None else f"calibdump\t{dump.hex()}")
            if fields[1] == "inquiry":
                reply, ids = p.inquiry_response, p.inquiry_channel_ids
                got.append("inquiry\tnone" if reply is None or ids is None else f"inquiry\t{reply.hex()}\t{ids.hex()}")
            if fields[1] == "statusbytes":
                status, pushed = p.status_bytes, p.status_pushed
                got.append(
                    "statusbytes\tnone" if status is None or pushed is None else f"statusbytes\t{status.hex()}\t{int(pushed)}"
                )
            if fields[1] == "olderconfig":
                c = p.edit_older_configuration()
                got.append("olderconfig\tnone" if c is None else f"olderconfig\t{c.bytes.hex()}")
                if c is not None:
                    c.close()
            if fields[1] == "eventchannel":
                got.append(f"eventchannel\t{answer(p.event_channel)}")
            if fields[1] == "audio":
                got.append(f"audio\t{answer(p.audio)}")
            if fields[1] == "firmwarerules":
                got.append(firmware_rules_line(p, bytes.fromhex(args[0])))
            if fields[1] in ("sensorunavailable", "exgmodes", "raterows", "settinggate"):
                got.append(config_view_line(p, fields[1], args[0], args[1] if len(args) > 1 else ""))
            if fields[1] == "sdbackuppath":
                got.append(f"sdbackuppath\t{p.sd_backup_path(args[1], args[0])}")
            if fields[1] == "calibrationwarnings":
                got += calibration_warning_lines(p.calibration_warnings)
            if fields[1] == "timeline":
                got.append(timeline_line(p.timeline))
            if fields[1] == "calibrations":
                got += calibration_lines(p.calibrations)
            got += trace_lines(out, p)
            assert got == lines[i + 1 : end], f"the output of the call on line {i + 1}"
            i = end


def calibration_lines(calibrations: list) -> list[str]:
    """Calibrations as a trace writes them, a line each with the 33 values (C ABI 13)."""
    lines = []
    for c in calibrations:
        values = [*c.in_force.offset, *c.in_force.sensitivity, *c.in_force.alignment]
        values += [*c.defaults.offset, *c.defaults.sensitivity, *c.defaults.alignment]
        values += [1.0 if c.own else 0.0, float(c.source), c.calibrated_at_ms]
        lines.append(
            f"calibration\t{c.sensor_id}\t{c.range}\t{c.sensor}\t{c.range_label}\t"
            + " ".join(bits(v) for v in values)
        )
    return lines


def rewritten_bytes_line(ranges) -> str:
    """A ``rewrittenbytes`` query's answer (C ABI 34): ``start+length/mask`` each, or none."""
    text = " ".join(f"{r.start}+{r.length}/{r.mask:02x}" for r in ranges)
    return f"rewrittenbytes\t{text or 'none'}"


def step_lines(steps: list) -> list[str]:
    """An update's steps, as trace lines."""
    out = []
    for s in steps:
        if s.kind in ("open", "reconnect"):
            out.append(f"step\t{s.kind}\t{s.attempt}")
        elif s.kind == "drop":
            out.append("step\tdrop")
        elif s.kind == "write":
            out.append(f"step\twrite\t{s.id}\t{int(s.to_data)}\t{s.data.hex()}")
        elif s.kind == "progress":
            out.append(f"step\tprogress\t{s.sent}\t{s.total}")
        elif s.kind == "status":
            out.append(f"step\tstatus\t{s.text}")
        else:
            r = s.result
            service = -1 if r.service is None else (1 if r.service == "secure" else 0)
            values = [int(r.complete), int(r.cancelled), int(r.transient), -1 if r.status is None else r.status]
            values += [r.bytes, r.crc32, r.chunk, service, r.duration_ms]
            out.append("\t".join(["step", "finished", *(str(v) for v in values), r.message]))
    return out


def replay_if820_update(lines: list[str]) -> None:
    """A module update's trace through If820Update."""
    _, image, chunk = lines[1].split("\t")
    with If820Update(bytes.fromhex(image), int(chunk)) as u:
        i = 2
        while i < len(lines):
            f = lines[i].split("\t")
            assert f[0] == "call", f"line {i + 1}"
            n = [int(x) for x in f[2:5] if x.lstrip("-").isdigit()]
            op = f[1]
            if op == "start":
                steps = u.start(n[0])
            elif op == "opened":
                steps = u.opened(n[0], "secure" if n[1] == 1 else "plain", n[2])
            elif op == "openfailed":
                steps = u.open_failed(n[0], f[5], n[1] == 1, n[2])
            elif op == "written":
                steps = u.written(n[0], n[1] == 1, n[2])
            elif op == "status":
                steps = u.status(n[0], n[1])
            elif op == "linklost":
                steps = u.link_lost(n[0])
            elif op == "cancel":
                steps = u.cancel(n[0])
            elif op == "tick":
                steps = u.tick(n[0])
            else:
                raise AssertionError(f"line {i + 1}: unknown call {op}")
            deadline = u.next_deadline
            got = step_lines(steps) + [f"deadline\t{'none' if deadline is None else deadline}"]
            end = i + 1
            while end < len(lines) and not lines[end].startswith("call\t"):
                end += 1
            assert got == lines[i + 1 : end], f"the output of the call on line {i + 1}"
            i = end


def replay_sd_data_file(lines: list[str]) -> None:
    """An SD trace through SdDataFile. An ERROR is raised as SdDataFileError, and written back as
    the trace's error line. A calibrationwarnings call is a query: its answer is the warnings
    alone, with no events and no records line."""
    with SdDataFile() as f:
        i = 1
        while i < len(lines):
            fields = lines[i].split("\t")
            assert fields[0] == "call", f"line {i + 1}"
            if fields[1] == "calibrationwarnings":
                got = calibration_warning_lines(f.calibration_warnings)
            else:
                assert fields[1] in ("receive", "finish"), f"line {i + 1}: unknown call {fields[1]}"
                error = None
                try:
                    events = f.receive(bytes.fromhex(fields[2])) if fields[1] == "receive" else f.finish()
                except SdDataFileError as e:
                    events, error = e.events_before, str(e)
                got = event_lines(events, f.channels)
                if error is not None:
                    got.append(f"event\terror\t{error}")
                got.append(f"records\t{f.records}\t{f.dropped_records}")
            end = i + 1
            while end < len(lines) and not lines[end].startswith("call\t"):
                end += 1
            assert got == lines[i + 1 : end], f"the output of the call on line {i + 1}"
            i = end


def replay_sd_session(lines: list[str]) -> None:
    """An SD session's trace through SdSession: the files chosen through ``choose_files`` (a refusal
    written back as the trace's refused line), every other call through one session. An ERROR is an
    event, as the trace writes it."""
    with SdSession() as s:
        i = 1
        while i < len(lines):
            fields = lines[i].split("\t")
            assert fields[0] == "call", f"line {i + 1}"
            op, args = fields[1], fields[2:]
            if op == "choosefiles":
                try:
                    got = ["\t".join(["files", *SdSession.choose_files(args)])]
                except ValueError as e:
                    got = [f"refused\t{e}"]
            else:
                if op == "startfile":
                    events = s.start_file(args[0])
                elif op == "receive":
                    events = s.receive(bytes.fromhex(args[0]))
                elif op == "finishfile":
                    events = s.finish_file()
                elif op == "finish":
                    events = s.finish()
                else:
                    raise AssertionError(f"line {i + 1}: unknown call {op}")
                got = event_lines(events, s.channels) + [f"records\t{s.records}\t{s.dropped_records}"]
            end = i + 1
            while end < len(lines) and not lines[end].startswith("call\t"):
                end += 1
            assert got == lines[i + 1 : end], f"the output of the call on line {i + 1}"
            i = end


def record_lines(fields: dict) -> list[str]:
    """A report's record in the trace's form: numbers as their IEEE bits, text as its UTF-8 in hex."""
    return [
        f"text\t{k}\t{v.encode('utf-8').hex()}" if isinstance(v, str) else f"number\t{k}\t{bits(v)}"
        for k, v in fields.items()
    ]


def replay_factory_report(lines: list[str]) -> None:
    """A factory report trace through FactoryTestReport.parse: each record, then each failed test."""
    i = 1
    while i < len(lines):
        fields = lines[i].split("\t")
        assert fields[0] == "call" and fields[1] in ("parse", "verisenseparse"), f"line {i + 1}"
        parse = FactoryTestReport.parse if fields[1] == "parse" else FactoryTestReport.parse_verisense
        r = parse(bytes.fromhex(fields[2]).decode("utf-8"))
        got = ["record\t0", *record_lines(r.fields)]
        for n, t in enumerate(r.tests, 1):
            got += [f"record\t{n}", *record_lines(t.fields)]
        got += [f"failed\t{f.number}\t{f.test or 'none'}" for f in r.failed]
        end = i + 1
        while end < len(lines) and not lines[end].startswith("call\t"):
            end += 1
        assert got == lines[i + 1 : end], f"the output of the call on line {i + 1}"
        i = end


def replay_file_records(lines: list[str]) -> None:
    """A file records trace through FileRecords' three readers: each record, the header first; a
    file that does not read raises ValueError, written back as the trace's refused line."""
    i = 1
    while i < len(lines):
        fields = lines[i].split("\t")
        assert fields[0] == "call", f"line {i + 1}"
        op, args = fields[1], fields[2:] + [""]
        try:
            if op == "eventfile":
                r = FileRecords.parse_event_file(bytes.fromhex(args[0]))
            elif op == "audiowav":
                # The file's length first: 0 where the host does not know it.
                r = FileRecords.parse_audio_wav_header(bytes.fromhex(args[1]), int(args[0]) or None)
            elif op == "audiofingerprint":
                r = FileRecords.parse_audio_fingerprint_file(bytes.fromhex(args[0]))
            else:
                raise AssertionError(f"line {i + 1}: unknown call {op}")
            got = ["record\t0", *record_lines(r.header)]
            for n, record in enumerate(r.records, 1):
                got += [f"record\t{n}", *record_lines(record)]
        except ValueError as e:
            got = [f"refused\t{e}"]
        end = i + 1
        while end < len(lines) and not lines[end].startswith("call\t"):
            end += 1
        assert got == lines[i + 1 : end], f"the output of the call on line {i + 1}"
        i = end


CAUSES = {"timeout": VerisenseCause.TIMEOUT, "linklost": VerisenseCause.LINK_LOST,
          "unexpectedreply": VerisenseCause.UNEXPECTED_REPLY, "refused": VerisenseCause.REFUSED}
CAUSE_NAMES = {v: k for k, v in CAUSES.items()}
# A session's queries (C ABI 51 and 53) by the traces' names: the test's own table, not the binding's names.
QUERIES = {"status": VerisenseQuery.STATUS, "status2": VerisenseQuery.STATUS2, "time": VerisenseQuery.TIME,
           "set_time": VerisenseQuery.SET_TIME, "ble_link_parameters": VerisenseQuery.BLE_LINK_PARAMETERS,
           "ble_link_optimisation": VerisenseQuery.BLE_LINK_OPTIMISATION,
           "pending_events": VerisenseQuery.PENDING_EVENTS, "event_log": VerisenseQuery.EVENT_LOG,
           "record_buffer_details": VerisenseQuery.RECORD_BUFFER_DETAILS,
           "rwc_schedule": VerisenseQuery.RWC_SCHEDULE, "flash_lookup_table": VerisenseQuery.FLASH_LOOKUP_TABLE,
           "production_config": VerisenseQuery.PRODUCTION_CONFIG,
           "operational_config": VerisenseQuery.OPERATIONAL_CONFIG}

# The link a session runs over (C ABI 53), by the traces' numbers.
LINKS = {"0": VerisenseLink.BLE, "1": VerisenseLink.USB}


def verisense_lines(out, s: VerisenseSession) -> list[str]:
    """A Verisense session call's output in the trace's form: writes, events, the next deadline."""
    lines = [f"write\t{int(w.with_response)}\t{w.data.hex()}" for w in out.writes]
    for e in out.events:
        t = e.type
        if t is VerisenseEventType.STATE_CHANGED:
            lines.append(f"event\tstate\t{e.state.name}")
        elif t is VerisenseEventType.READY:
            fields = e.production or {}
            lines += ["event\tready", f"production\t{len(fields)}"]
            lines += [
                f"text\t{k}\t{v}" if isinstance(v, str) else f"number\t{k}\t{bits(v)}" for k, v in fields.items()
            ]
            lines.append("operational\tnone" if e.operational is None else f"operational\t{e.operational.hex()}")
        elif t is VerisenseEventType.RESULT:
            lines.append(f"event\tresult\t{e.request.name.lower()}\t{int(e.complete)}\t{e.message}")
        elif t is VerisenseEventType.STREAM:
            lines.append(f"event\tstream\t{e.payload.hex()}")
        elif t is VerisenseEventType.SYNC_DATA:
            lines.append(f"event\tsyncdata\t{e.index}\t{e.payload.hex()}")
        elif t is VerisenseEventType.SYNC_RESULT:
            lines.append(f"event\tsyncresult\t{int(e.complete)}\t{e.payloads}\t{e.message}")
        elif t is VerisenseEventType.DISCARDED:
            lines.append(f"event\tdiscarded\t{e.message}")
        elif t is VerisenseEventType.ERROR:
            lines.append(f"event\terror\t{CAUSE_NAMES[e.cause]}\t{e.message}")
        else:
            lines.append(operation_event_line(e))
    deadline = s.next_deadline
    lines.append("deadline\tnone" if deadline is None else f"deadline\t{deadline}")
    return lines


def operation_event_line(e) -> str:
    """An event of a session's operations (C ABI 23 and 53) in the trace's form, from its typed fields."""
    t = e.type
    if t is VerisenseEventType.CALIBRATION:
        blocks = "none" if e.blocks is None else e.blocks
        return f"event\tcalibration\t{blocks}\t{e.payload.hex()}"
    if t is VerisenseEventType.PPG_LED_TEST_FAILED:
        support = "unknown" if e.has_max86xxx is None else int(e.has_max86xxx)
        return f"event\tppgledtestfailed\t{e.failure.library_name}\t{support}"
    if t is VerisenseEventType.DEBUG_REPLY:
        return f"event\tdebugreply\t{e.debug_command.library_name}\t{e.payload.hex()}"
    if t is VerisenseEventType.PAYLOAD_CRC_ERRORS:
        banks = ",".join(str(i) for i in e.bank_indexes)
        return f"event\tpayloadcrcerrors\t{len(e.bank_indexes)}\t{banks}"
    if t is VerisenseEventType.FACTORY_TEST_REPORT_TEXT:
        return f"event\tfactorytestreporttext\t{e.text.encode('utf-8').hex()}"
    if t is VerisenseEventType.FACTORY_TEST_REPORT:
        return f"event\tfactorytestreport\t{int(e.outcome)}\t{e.text.encode('utf-8').hex()}"
    if t is VerisenseEventType.OPERATION_RESULT:
        # A debug command's result is named by the command, a hardware test's by the test's number, the
        # others by the operation.
        assert (e.debug_command is not None) == (e.operation is VerisenseOperation.DEBUG_COMMAND)
        assert (e.test is not None) == (e.operation is VerisenseOperation.HARDWARE_TEST)
        if e.debug_command is not None:
            name = e.debug_command.library_name
        elif e.test is not None:
            name = f"hardware_test_{int(e.test)}"
        else:
            name = e.operation.library_name
        return f"event\toperation\t{name}\t{int(e.complete)}\t{e.message}"
    if t is VerisenseEventType.QUERY_RESULT:  # C ABI 51
        assert QUERIES[e.query.library_name] is e.query
        payload = "none" if e.payload is None else e.payload.hex()
        return f"event\tquery\t{e.query.library_name}\t{int(e.complete)}\t{payload}\t{e.message}"
    if t is VerisenseEventType.THROUGHPUT:  # C ABI 53, as those below
        c = e.throughput
        return f"event\tthroughput\t{' '.join(bits(v) for v in (c.bytes, c.chunks, c.elapsed_ms, c.bytes_per_second))}"
    if t is VerisenseEventType.HUB_FIRMWARE_PROGRESS:
        return f"event\thubfirmwareprogress\t{e.page}\t{e.pages}"
    if t is VerisenseEventType.HUB_FIRMWARE_VERSION:
        return f"event\thubfirmwareversion\t{e.text}"
    raise AssertionError(f"unknown event {t}")


def debug_command_arguments(request: bytes) -> tuple[VerisenseDebugCommand, int, int]:
    """A trace's debugcommand request as the call's arguments: the debug mode after the header and
    the length, then the first argument (one byte, or two LSB first) and the second (two, LSB
    first), 0 where absent."""
    args = request[4:]
    return VerisenseDebugCommand(request[3]), int.from_bytes(args[:2], "little"), int.from_bytes(args[2:], "little")


def replay_verisense_session(lines: list[str]) -> None:
    """A Verisense session trace through VerisenseSession (made afresh at each new) and
    VerisenseConnectRetry."""
    s = VerisenseSession()
    r = None
    try:
        i = 1
        while i < len(lines):
            fields = lines[i].split("\t")
            assert fields[0] == "call", f"line {i + 1}"
            op, args = fields[1], fields[2:]
            got: list[str] = []
            if op == "new":
                s.close()
                s = VerisenseSession()
            elif op == "retry":
                r = VerisenseConnectRetry(int(args[0]))
            elif op == "retrybegin":
                r.begin()
            elif op == "retrycancel":
                r.cancel()
            elif op == "retryfailed":
                retry = r.failed(CAUSES.get(args[0]))
                got = [f"again\t{retry.retry}\t{retry.reason}" if retry.action == "again" else retry.action.replace("_", "")]
            else:
                t = int(args[0])
                calls = {
                    "connect": lambda: s.connect(t),
                    "receive": lambda: s.receive(bytes.fromhex(args[1]), t),
                    "tick": lambda: s.tick(t),
                    "linklost": lambda: s.link_lost(t),
                    "start": lambda: s.start_streaming(t),
                    "stop": lambda: s.stop_streaming(t),
                    "writeconfig": lambda: s.write_operational_config(bytes.fromhex(args[1]), t),
                    "sync": lambda: s.sync(t),
                    "readcalibration": lambda: s.read_calibration(t),
                    "writecalibration": lambda: s.write_calibration(bytes.fromhex(args[1]), t),
                    "ppgledtest": lambda: s.max86xxx_led_test(args[1] == "1", t),
                    "debugcommand": lambda: s.debug_command(*debug_command_arguments(bytes.fromhex(args[1])), t),
                    "factorytestreport": lambda: s.run_factory_test_report(
                        int(args[1]), int(args[2]), int(args[3]), int(args[4]), int(args[5]), t
                    ),
                    "query": lambda: s.set_time(int(args[2]), t) if args[1] == "set_time" else s.query(QUERIES[args[1]], t),
                    # C ABI 53
                    "stopfactorytestreport": lambda: s.stop_factory_test_report(t),
                    "writeproductionconfig": lambda: s.write_production_config(bytes.fromhex(args[1]), t),
                    "hardwaretest": lambda: s.run_hardware_test(
                        VerisenseHardwareTest(int(args[1])), int(args[2]), int(args[3]), int(args[4]), t
                    ),
                    "enterdfumode": lambda: s.enter_dfu_mode(LINKS[args[1]], t),
                    "throughputtest": lambda: s.run_throughput_test(int(args[1]), t),
                    "uploadhubfirmware": lambda: s.upload_hub_firmware(bytes.fromhex(args[2]), LINKS[args[1]], t),
                }
                got = verisense_lines(calls[op](), s)
            end = i + 1
            while end < len(lines) and not lines[end].startswith("call\t"):
                end += 1
            assert got == lines[i + 1 : end], f"the output of the call on line {i + 1}"
            i = end
    finally:
        s.close()
        if r is not None:
            r.close()


# The trace's codes for what a press does to logging and for the button modes, by the order the
# header gives them: a table of the test's own, not the binding's values, so that a binding whose
# member carries another member's code fails the replay.
BUTTON_LOGGINGS = (ButtonLogging.AS_BEFORE, ButtonLogging.NONE, ButtonLogging.SINGLE_PRESS, ButtonLogging.DOUBLE_PRESS)
BUTTON_MODES = (
    ButtonMode.LEGACY,
    ButtonMode.DISABLED,
    ButtonMode.SINGLE_PRESS,
    ButtonMode.DOUBLE_PRESS,
    ButtonMode.DOUBLE_RECORDED,
    ButtonMode.RECORDED,
)


def replay_button_mode(lines: list[str]) -> None:
    """A button mode trace through split_button_mode, join_button_mode, can_record_presses_with,
    with_press_recording and button_logging_options: each code read into a ButtonLogging and
    written back from one, so that a wrong mapping fails."""
    i = 1
    while i < len(lines):
        fields = lines[i].split("\t")
        assert fields[0] == "call", f"line {i + 1}"
        op, args = fields[1], fields[2:]
        if op == "split":
            parts = split_button_mode(int(args[0]))
            got = [f"split\t{int(parts.records_presses)}\t{BUTTON_LOGGINGS.index(parts.logging)}"]
        elif op == "join":
            mode = join_button_mode(args[0] == "1", BUTTON_LOGGINGS[int(args[1])])
            got = ["join\tnone" if mode is None else f"join\t{BUTTON_MODES.index(mode)}"]
        elif op == "canrecord":
            got = [f"canrecord\t{int(can_record_presses_with(BUTTON_LOGGINGS[int(args[0])]))}"]
        elif op == "withrecording":
            got = [f"withrecording\t{with_press_recording(int(args[0]), args[1] == '1')}"]
        elif op == "options":
            got = [f"option\t{BUTTON_LOGGINGS.index(o.logging)}\t{o.label}" for o in button_logging_options()]
        else:
            raise AssertionError(f"line {i + 1}: unknown call {op}")
        end = i + 1
        while end < len(lines) and not lines[end].startswith("call\t"):
            end += 1
        assert got == lines[i + 1 : end], f"the output of the call on line {i + 1}"
        i = end


def dfu_lines(steps, d: VerisenseDfu) -> list[str]:
    """A DFU call's steps in the trace's form, then the next deadline."""
    lines = []
    for st in steps:
        if st.kind == "write":
            lines.append(f"step\twrite\t{st.id}\t{st.channel.replace('_', '')}\t{st.data.hex()}")
        elif st.kind == "progress":
            lines.append(f"step\tprogress\t{st.object}\t{st.sent}\t{st.total}")
        elif st.kind in ("status", "log"):
            lines.append(f"step\t{st.kind}\t{st.text}")
        else:
            o = st.outcome
            result = -1 if o.result is None else o.result
            extended = -1 if o.extended_error is None else o.extended_error
            lines.append(
                f"step\tfinished\t{int(o.complete)}\t{int(o.cancelled)}\t{int(o.transient)}\t{result}\t{extended}"
                f"\t{o.firmware_bytes}\t{o.message}"
            )
    deadline = d.next_deadline
    lines.append("deadline\tnone" if deadline is None else f"deadline\t{deadline}")
    return lines


def replay_verisense_dfu(lines: list[str]) -> None:
    """A Verisense DFU trace through VerisenseDfu (made afresh at each secure or buttonless call) and
    VerisenseDfuAttempts."""
    d = None
    a = None
    try:
        i = 1
        while i < len(lines):
            fields = lines[i].split("\t")
            assert fields[0] == "call", f"line {i + 1}"
            op, args = fields[1], fields[2:]
            got: list[str] = []
            if op == "secure":
                if d is not None:
                    d.close()
                n = [int(x) for x in args[1:6]]
                d = VerisenseDfu.secure(
                    bytes.fromhex(args[6]), bytes.fromhex(args[7]), transport=args[0], write_size=n[0],
                    packet_gap_ms=n[1], ping_id=n[2], object_attempts=n[3], request_timeout_ms=n[4],
                )
            elif op == "buttonless":
                if d is not None:
                    d.close()
                d = VerisenseDfu.buttonless()
            elif op == "writesize":
                got = [f"writesize\t{d.write_size}"]
            elif op == "attempts":
                a = VerisenseDfuAttempts("enter_dfu_mode" if args[0] == "enterdfumode" else "transfer", int(args[1]))
                got = [f"attempt\t{a.attempt}\t{a.total}"]
            elif op == "attemptfailed":
                flags = [x == "1" for x in args[:3]]
                retry = a.failed(VerisenseDfuOutcome(flags[0], flags[1], flags[2], None, None, 0, ""))
                got = [
                    "retry\tnone" if retry is None else f"retry\t{retry.attempt}\t{retry.delay_ms}\t{retry.status}",
                    f"attempt\t{a.attempt}\t{a.total}",
                ]
            else:
                if op == "received":
                    steps = d.received(bytes.fromhex(args[1]), int(args[0]))
                elif op == "written":
                    steps = d.written(int(args[0]), args[1] == "1", int(args[2]))
                else:
                    t = int(args[0])
                    steps = {"start": d.start, "linklost": d.link_lost, "cancel": d.cancel, "tick": d.tick}[op](t)
                got = dfu_lines(steps, d)
            end = i + 1
            while end < len(lines) and not lines[end].startswith("call\t"):
                end += 1
            assert got == lines[i + 1 : end], f"the output of the call on line {i + 1}"
            i = end
    finally:
        if d is not None:
            d.close()
        if a is not None:
            a.close()


# A reconnect trace's words for each typed value (C ABI 33), so that a wrong mapping in Reconnector or
# plan_stream_resume fails rather than replaying the code it was given.
ABANDON_REASONS = {AbandonReason.TIMEOUT: "timeout", AbandonReason.CANCELLED: "cancelled"}
RECONNECT_OUTCOMES = {
    ReconnectOutcome.CONNECTED: "connected",
    ReconnectOutcome.CANCELLED: "cancelled",
    ReconnectOutcome.GAVE_UP: "gaveup",
}
STREAM_RESUMES = {
    StreamResumeAction.NONE: "none",
    StreamResumeAction.START_STREAMING: "start",
    StreamResumeAction.START_STREAMING_AND_LOGGING: "startandlog",
}


def reconnect_lines(actions: list[ReconnectAction], r: Reconnector) -> list[str]:
    """A reconnector call's actions in the trace's form, from their typed fields, then the next
    deadline."""
    lines = []
    for a in actions:
        assert isinstance(a, ReconnectAction)
        if a.kind is ReconnectActionKind.START_ATTEMPT:
            lines.append(f"action\tstart\t{a.attempt}")
        elif a.kind is ReconnectActionKind.ABANDON_ATTEMPT:
            lines.append(f"action\tabandon\t{a.attempt}\t{ABANDON_REASONS[a.reason]}")
        elif a.kind is ReconnectActionKind.ATTEMPT_FAILED:
            delay = "none" if a.next_delay_ms is None else a.next_delay_ms
            lines.append(f"action\tfailed\t{a.attempt}\t{int(a.timed_out)}\t{delay}")
        elif a.kind is ReconnectActionKind.CLOSE_LATE_LINK:
            lines.append(f"action\tcloselate\t{a.attempt}")
        else:
            assert a.kind is ReconnectActionKind.FINISHED
            lines.append(f"action\tfinished\t{RECONNECT_OUTCOMES[a.outcome]}")
    deadline = r.next_deadline
    lines.append("deadline\tnone" if deadline is None else f"deadline\t{deadline}")
    return lines


def replay_reconnect(lines: list[str]) -> None:
    """A reconnect trace through Reconnector, made with the trace's policy as a ReconnectPolicy, and
    plan_stream_resume: each -1 the trace gives for no limit or for unknown is None here."""
    p = lines[1].split("\t")
    assert p[0] == "new", "line 2"

    def limit(v: str) -> Optional[int]:
        return None if int(v) < 0 else int(v)

    policy = ReconnectPolicy(
        initial_delay_ms=int(p[1]),
        retry_delay_ms=int(p[2]),
        backoff_factor=float(p[3]),
        max_delay_ms=int(p[4]),
        attempt_timeout_ms=int(p[5]),
        settle_ms=int(p[6]),
        max_attempts=limit(p[7]),
        max_duration_ms=limit(p[8]),
    )
    known = {"1": True, "0": False, "-1": None}
    with Reconnector(int(p[9]), policy) as r:
        i = 2
        while i < len(lines):
            fields = lines[i].split("\t")
            assert fields[0] == "call", f"line {i + 1}"
            op, args = fields[1], fields[2:]
            if op == "resume":
                action = plan_stream_resume(args[0] == "1", args[1] == "1", known[args[2]], known[args[3]])
                assert isinstance(action, StreamResumeAction)
                got = [f"resume\t{STREAM_RESUMES[action]}"]
            else:
                if op == "tick":
                    actions = r.tick(int(args[0]))
                elif op == "succeeded":
                    actions = r.attempt_succeeded(int(args[0]), int(args[1]))
                elif op == "failed":
                    actions = r.attempt_failed(int(args[0]), int(args[1]))
                elif op == "cancel":
                    actions = r.cancel()
                else:
                    raise AssertionError(f"line {i + 1}: unknown call {op}")
                got = reconnect_lines(actions, r)
            end = i + 1
            while end < len(lines) and not lines[end].startswith("call\t"):
                end += 1
            assert got == lines[i + 1 : end], f"the output of the call on line {i + 1}"
            i = end


def test_there_are_traces() -> None:
    traces = list(TRACES.glob("*/*.trace"))  # in the family folders
    assert len(traces) >= 381
    assert len([t for t in traces if t.name.startswith("sd_")]) >= 7
    assert len([t for t in traces if t.name.startswith("if820_")]) >= 10
    assert len([t for t in traces if t.name.startswith("dock_")]) >= 20
    assert len([t for t in traces if t.name.startswith("smart_dock_")]) >= 20
    assert len([t for t in traces if t.name.startswith("sd_session_")]) >= 3
    assert len([t for t in traces if t.name.startswith("factory_report_")]) >= 11
    assert len([t for t in traces if t.name.startswith("verisense_session_")]) >= 19
    assert len([t for t in traces if t.name.startswith("verisense_dfu_")]) >= 6
    assert len([t for t in traces if t.name.startswith("button_mode_")]) >= 1
    assert len([t for t in traces if t.name.startswith("reconnect_")]) >= 5
    assert len([t for t in traces if t.name.startswith("timeline_")]) >= 3
    assert len([t for t in traces if t.name.startswith("span_")]) >= 8

DOCK_CALLS = {
    "connect": lambda d, m, w, args: d.connect(m, w),
    "receive": lambda d, m, w, args: d.receive(bytes.fromhex(args[0]), m, w),
    "tick": lambda d, m, w, args: d.tick(m, w),
    "linklost": lambda d, m, w, args: d.link_lost(args[0], m, w),
    "readbattery": lambda d, m, w, args: d.read_battery(m, w),
    "readclock": lambda d, m, w, args: d.read_real_time_clock(m, w),
    "setclock": lambda d, m, w, args: d.set_real_time_clock(m, w),
    "readconfig": lambda d, m, w, args: d.read_configuration(m, w),
    "writeconfig": lambda d, m, w, args: d.write_configuration(bytes.fromhex(args[0]), m, w),
    "readmemory": lambda d, m, w, args: d.read_expansion_board_memory(int(args[0]), int(args[1]), m, w),
    "writememory": lambda d, m, w, args: d.write_expansion_board_memory(int(args[0]), bytes.fromhex(args[1]), m, w),
    "readbtversion": lambda d, m, w, args: d.read_bluetooth_module_version(m, w),
    "factorytest": lambda d, m, w, args: d.start_factory_test(int(args[0]), m, w),
    "readclocksettime": lambda d, m, w, args: d.read_clock_set_time(m, w),
    "writeboardid": lambda d, m, w, args: d.write_expansion_board_id(int(args[0]), bytes.fromhex(args[1]), m, w),
    "enterbootloader": lambda d, m, w, args: d.enter_bootloader(int(args[0]), m, w),
    "writeboard": lambda d, m, w, args: d.write_expansion_board(int(args[0]), int(args[1]), int(args[2]), m, w),
    "clockwithconfig": lambda d, m, w, args: clock_with_configuration(d, args[0]),
}


def clock_with_configuration(d: DockProtocol, arg: str) -> Output:
    """C ABI 31: the setting changed, and read back as it was set. It sends nothing."""
    d.set_clock_with_configuration(arg == "1")
    assert d.clock_with_configuration is (arg == "1")
    return Output([], [])


def dock_answer(d: DockProtocol, op: str, args: list) -> list:
    """A dock query's answer, the trace's lines before the deadline."""
    if op == "identity":
        i = d.device_identity
        device = "none" if i is None else "\t".join(str(v) for v in astuple(i))
        config = d.configuration.hex() or "none"
        return [f"identity\t{d.mac_address or 'none'}\t{device}", f"configuration\t{config}"]
    if op == "namesunsupported":
        return [f"namesunsupported\t{d.names_unsupported or 'none'}"]
    if op == "clocksettime":
        ms = d.clock_set_time
        return [f"clocksettime\t{'none' if ms is None else bits(float(ms))}"]
    if op == "readnames":
        valid = d.read_names(bytes.fromhex(args[0]))
        r = d.names
        assert r.valid == valid
        return ["\t".join(["names", "1" if valid else "0", *(r.names[f] for f in NameField), d.names_problem or "none"])]
    if op == "buildnames":
        record = d.build_names(Names(*args[:4]))
        return [f"record\t{'none' if record is None else record.hex()}"]
    if op == "namecheck":
        field, text = NameField(int(args[0])), args[1]
        problem = d.name_problem(field, text) or "none"
        return [f"namecheck\t{d.name_limit(field)}\t{problem}\t{d.name_preview(field, text)}\t{d.stock_name(field)}"]
    # C ABI 36: the docked device's calibrations, their warnings and the rewritten bytes.
    if op == "calibrations":
        return calibration_lines(d.calibrations)
    if op == "calibrationwarnings":
        return calibration_warning_lines(d.calibration_warnings)
    if op == "rewrittenbytes":
        return [rewritten_bytes_line(d.config_rewritten_ranges)]
    if op == "hostcalibrations":
        return [host_calibrations_line(d, args[0], args[1])]
    return []


def host_calibrations_line(d: DockProtocol, dump: str, edits: str) -> str:
    """A ``hostcalibrations`` query's answer (C ABI 49): a new configuration of the docked device,
    given the card's calibration file (``-`` for none), then the edits in order: ``key=n``, or
    ``calibration:<sensor>:<range>:<time ms>=<15 values joined by ;>``. Its records taken, its
    bytes and the dump to write back."""
    with d.edit_configuration() as c:
        taken = c.apply_calibration_dump(b"" if dump == "-" else bytes.fromhex(dump))
        for edit in [] if edits == "-" else edits.split(","):
            name, value = edit.split("=", 1)
            if name.startswith("calibration:"):
                sensor, rng, time = (int(x) for x in name[len("calibration:") :].split(":"))
                v = [float(x) for x in value.split(";")]
                c.set_calibration_for_range(sensor, rng, v[0:3], v[3:6], v[6:15], time)
            else:
                c.set(name, int(value))
        back = c.calibration_dump()
        return f"hostcalibrations\t{taken}\t{c.bytes.hex()}\t{'none' if back is None else back.hex()}"


def dock_event_lines(events) -> list:
    """A dock's events in the trace's form: the protocol's, and its own two from their typed
    results."""
    lines = []
    for e in events:
        if e.type is EventType.EXPANSION_BOARD_MEMORY:
            lines.append(f"event\tmemory\t{bits(float(e.memory_offset))}\t{e.packet.hex()}")
        elif e.type is EventType.DOCK_RESULT:
            r = DockResult.of(e)
            lines.append(f"event\tdockresult\t{' '.join(bits(v) for v in r.values)}\t{r.message}")
        else:
            lines += event_lines([e], ())
    return lines


def replay_dock(lines: list) -> None:
    """A dock trace through DockProtocol."""
    with DockProtocol() as d:
        i = 1
        while i < len(lines):
            fields = lines[i].split("\t")
            assert fields[0] == "call", f"line {i + 1}"
            op, m, w, args = fields[1], int(fields[2]), int(fields[3]), fields[4:]
            got = dock_answer(d, op, args)
            out = DOCK_CALLS[op](d, m, w, args) if op in DOCK_CALLS else Output([], [])
            got += [f"write\t{x.hex()}" for x in out.writes]
            got += dock_event_lines(out.events)
            deadline = d.next_deadline
            got.append("deadline\tnone" if deadline is None else f"deadline\t{deadline}")
            end = i + 1
            while end < len(lines) and not lines[end].startswith("call\t"):
                end += 1
            assert got == lines[i + 1 : end], f"the output of the call on line {i + 1}"
            i = end


SMART_DOCK_CALLS = {
    "connect": lambda b, m, w, args: b.connect(m, w),
    "receive": lambda b, m, w, args: b.receive(bytes.fromhex(args[0]), m, w),
    "tick": lambda b, m, w, args: b.tick(m, w),
    "linklost": lambda b, m, w, args: b.link_lost(args[0], m, w),
    "readoccupancy": lambda b, m, w, args: b.read_occupancy(m, w),
    "readactiveslot": lambda b, m, w, args: b.read_active_slot(m, w),
    "selectslot": lambda b, m, w, args: b.select_slot(int(args[0]), SlotAccess(int(args[1])), m, w),
    "disconnectall": lambda b, m, w, args: b.disconnect_all_slots(m, w),
}


def smart_dock_event_lines(events) -> list:
    """A base's events in the trace's form: the protocol's, and its own four from their typed
    fields."""
    lines = []
    for e in events:
        if e.type is EventType.OCCUPANCY:
            lines.append(f"event\toccupancy\t{' '.join(bits(1.0 if held else 0.0) for held in e.occupancy)}")
        elif e.type is EventType.ACTIVE_SLOT:
            a = ActiveSlot.of(e)
            values = (0.0, -1.0) if a is None else (float(a.slot), float(a.access))
            lines.append(f"event\tactiveslot\t{' '.join(bits(v) for v in values)}")
        elif e.type is EventType.SMARTDOCK_RESTARTED:
            lines.append("event\trestarted")
        elif e.type is EventType.SMARTDOCK_RESULT:
            r = SmartDockResult.of(e)
            lines.append(f"event\tbaseresult\t{' '.join(bits(v) for v in r.values)}\t{r.message}")
        else:
            lines += event_lines([e], ())
    return lines


def replay_smart_dock(lines: list) -> None:
    """A smart dock trace through SmartDockProtocol, and a DockProtocol for its Shimmer's UART: a
    new one at each ``uartconnect``."""
    uart = None
    with SmartDockProtocol() as b:
        i = 1
        while i < len(lines):
            fields = lines[i].split("\t")
            assert fields[0] == "call", f"line {i + 1}"
            op, m, w, args = fields[1], int(fields[2]), int(fields[3]), fields[4:]
            if op.startswith("uart"):
                dock_op = op[len("uart") :]
                if dock_op == "connect":
                    if uart is not None:
                        uart.close()
                    uart = DockProtocol()
                out = DOCK_CALLS[dock_op](uart, m, w, args)
                got = [f"write\t{x.hex()}" for x in out.writes] + dock_event_lines(out.events)
                deadline = uart.next_deadline
            else:
                got = []
                if op == "base":
                    v = b.smartdock_version
                    version = "none" if v is None else "\t".join(str(x) for x in astuple(v))
                    got.append(f"base\t{version}\t{b.slot_count}")
                out = SMART_DOCK_CALLS[op](b, m, w, args) if op in SMART_DOCK_CALLS else Output([], [])
                got += [f"write\t{x.hex()}" for x in out.writes]
                got += smart_dock_event_lines(out.events)
                deadline = b.next_deadline
            got.append("deadline\tnone" if deadline is None else f"deadline\t{deadline}")
            end = i + 1
            while end < len(lines) and not lines[end].startswith("call\t"):
                end += 1
            assert got == lines[i + 1 : end], f"the output of the call on line {i + 1}"
            i = end
    if uart is not None:
        uart.close()


SPAN_CALLS = {
    "connect": lambda s, m, w, a: s.connect(m, w),
    "receive": lambda s, m, w, a: s.receive(bytes.fromhex(a[0]), m, w),
    "tick": lambda s, m, w, a: s.tick(m, w),
    "linklost": lambda s, m, w, a: s.link_lost(a[0] if a else "", m, w),
    "readsettings": lambda s, m, w, a: s.read_settings(m, w),
    "writesettings": lambda s, m, w, a: s.write_settings(SpanSettings(*(int(x) for x in a[:4])), m, w),
    "spectrumscan": lambda s, m, w, a: s.spectrum_scan(m, w),
    "send": lambda s, m, w, a: s.send(int(a[0]), bytes.fromhex(a[1] if len(a) > 1 else ""), m, w),
    "requestdata": lambda s, m, w, a: s.request_data(int(a[0]), m, w),
    "requeststatus": lambda s, m, w, a: s.request_status(int(a[0]), m, w),
    "startrecording": lambda s, m, w, a: s.start_recording(int(a[0]), int(a[1]), m, w),
    "stoprecording": lambda s, m, w, a: s.stop_recording(int(a[0]), m, w),
    "stopall": lambda s, m, w, a: s.stop_all(int(a[0]), m, w),
    "testcommand": lambda s, m, w, a: s.test_command(int(a[0]), int(a[1]), int(a[2]), m, w),
    "sync": lambda s, m, w, a: s.sync(int(a[0]), m, w),
}


def frame_values(f) -> list:
    return [f.destination, f.source, f.am, f.rssi_raw, f.rssi_dbm, f.monotonic_ms, f.wall_ms]


def span_event_lines(events) -> list:
    """A Span's events in the trace's form: the protocol's, and its own from their typed values."""
    lines = []
    for e in events:
        if e.type is EventType.SPAN_SETTINGS:
            st = SpanSettings.of(e)
            values = (st.channel, st.group, st.address, st.window_ticks)
            lines.append(f"event\tspansettings\t{' '.join(bits(float(v)) for v in values)}")
        elif e.type is EventType.SPECTRUM:
            values = (math.nan if v is None else v for v in e.spectrum)
            lines.append(f"event\tspectrum\t{' '.join(bits(v) for v in values)}")
        elif e.type is EventType.NODE_DATA:
            d, frame = NodeData.of(e), RadioFrame.of(e)
            values = frame_values(frame) + [d.gsr_range, d.gsr_adc, -1 if d.heart_rate is None else d.heart_rate]
            lines.append(f"event\tnodedata\t{' '.join(bits(float(v)) for v in values)}\t{frame.payload.hex()}")
        elif e.type is EventType.NODE_STATUS:
            st, frame = NodeStatus.of(e), RadioFrame.of(e)
            values = frame_values(frame) + [
                st.status,
                st.battery_adc,
                st.charger,
                -1 if st.used_kib is None else st.used_kib,
            ]
            lines.append(f"event\tnodestatus\t{' '.join(bits(float(v)) for v in values)}\t{frame.payload.hex()}")
        elif e.type is EventType.RADIO_FRAME:
            frame = RadioFrame.of(e)
            values = frame_values(frame)
            lines.append(f"event\tradioframe\t{' '.join(bits(float(v)) for v in values)}\t{frame.payload.hex()}")
        elif e.type is EventType.POWER_ON_RESET:
            lines.append("event\tpoweronreset")
        elif e.type is EventType.SPAN_RESULT:
            r = SpanResult.of(e)
            lines.append(f"event\tspanresult\t{' '.join(bits(v) for v in r.values)}\t{r.message}")
        else:
            lines += event_lines([e], ())
    return lines


def replay_span(lines: list) -> None:
    """A Span trace through one SpanProtocol. ``span`` asks for its version and settings; ``sweep``
    sets the sweep, which sends nothing."""
    with SpanProtocol() as s:
        i = 1
        while i < len(lines):
            fields = lines[i].split("\t")
            assert fields[0] == "call", f"line {i + 1}"
            op, m, w, args = fields[1], int(fields[2]), int(fields[3]), fields[4:]
            got = []
            if op == "span":
                v, st = s.span_version, s.settings
                version = "none" if v is None else "\t".join(str(x) for x in astuple(v))
                settings = "none" if st is None else "\t".join(str(x) for x in astuple(st))
                got.append(f"span\t{version}\t{settings}")
                out = Output([], [])
            elif op == "sweep":
                s.set_sweep(int(args[0]), int(args[1]))
                out = Output([], [])
            else:
                assert op in SPAN_CALLS, f"an unknown call {op!r} on line {i + 1}"
                out = SPAN_CALLS[op](s, m, w, args)
            got += [f"write\t{x.hex()}" for x in out.writes]
            got += span_event_lines(out.events)
            deadline = s.next_deadline
            got.append("deadline\tnone" if deadline is None else f"deadline\t{deadline}")
            end = i + 1
            while end < len(lines) and not lines[end].startswith("call\t"):
                end += 1
            assert got == lines[i + 1 : end], f"the output of the call on line {i + 1}"
            i = end
