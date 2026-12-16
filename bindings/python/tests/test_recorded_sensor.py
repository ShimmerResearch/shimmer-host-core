"""The recorded sensor (the library's, C ABI 25) through this binding: as a Verisense, on its own link;
as a Shimmer3R, under Session, with the state a replay cannot give and its module update channel;
and the test hooks (bindings/HOST.md) on both. What it answers is the core's, and tests/recorded.rs
holds it to that; these hold the binding to carrying out what the core says, in order and on time."""

from __future__ import annotations

import asyncio
import threading
import time
from pathlib import Path

import pytest
from trace_link import TRACES, trace_text

from shimmer_host_core import RecordedSensor, State, TraceSensor, _native
from shimmer_host_core.logandstream import DeviceStatus, Session, SessionError

FAST = 0.1
LIBRARY_TRACES = TRACES.parent / "library-traces"


def verisense(**options) -> RecordedSensor:
    """The recorded Verisense: what a host does on connecting first, then the bootstrap, the
    calibration read and the stream."""
    return RecordedSensor(
        [
            (LIBRARY_TRACES / "verisense_session_host_view.trace").read_text(encoding="utf-8"),
            trace_text("verisense_session_bootstrap"),
            trace_text("verisense_session_calibration_read"),
            trace_text("verisense_session_streaming"),
        ],
        **options,
    )


def write_now(link: TraceSensor, data: bytes) -> None:
    """Writes at once, inside the callback that asked for it: ``write`` has nothing to wait for, so
    it ends at its first step."""
    with pytest.raises(StopIteration):
        link.write(data).send(None)


async def opened(link: TraceSensor):
    """Every chunk a link sends, as it comes, and every loss."""
    received: list = []
    lost: list = []
    await link.open(received.append, lost.append)
    return received, lost


def test_the_recorded_codes_are_the_header_s() -> None:
    header = (Path(__file__).resolve().parents[3] / "include" / "shimmer_host_core.h").read_text()
    defined = {}
    for line in header.splitlines():
        fields = line.split()
        if len(fields) >= 3 and fields[0] == "#define" and fields[1].startswith("SHIMMER_RECORDED_"):
            defined[fields[1][len("SHIMMER_") :]] = int(fields[2])
    assert len(defined) == 17
    for name, value in defined.items():
        assert getattr(_native, name) == value, name


def test_what_it_answers_is_said_by_its_traces_and_a_text_that_is_no_trace_is_refused() -> None:
    sensor = verisense()
    assert (sensor.protocol, sensor.verisense, sensor.name) == ("Verisense", True, "Verisense (recorded)")
    assert sensor.link().verisense
    assert RecordedSensor([trace_text("dock_capture_view")]).protocol == "dock"
    assert RecordedSensor([trace_text("smart_dock_connect_base6")]).protocol == "smart_dock"
    shimmer = RecordedSensor([trace_text("shimmer3r_session")], name="bench")
    assert (shimmer.protocol, shimmer.name, shimmer.link().description) == ("LogAndStream", "bench", "Recorded")
    # A trace with no header line is a protocol trace's writes and receives.
    assert RecordedSensor(["write\t01\ncall\treceive\t10\t\tff02\n"]).protocol == "LogAndStream"
    with pytest.raises(ValueError, match="not a trace"):
        RecordedSensor(["hello"])
    with pytest.raises(ValueError, match="not a trace"):
        RecordedSensor([trace_text("shimmer3r_session"), trace_text("verisense_session_bootstrap")])


def test_a_request_is_answered_in_turn_as_recorded_then_by_its_header() -> None:
    async def go():
        link = verisense().link()
        received, _ = await opened(link)

        async def battery() -> int:
            before = len(received)
            await link.write(bytes.fromhex("1c0000"))
            await asyncio.sleep(0.06)
            assert len(received) == before + 1
            reply = received[before]
            assert reply[0] == 0x3C
            return reply[13] | reply[14] << 8

        # STATUS2, as a host's connection read it three times: 3950, 3945 and 3940 mV, the last again.
        assert [await battery() for _ in range(4)] == [3950, 3945, 3940, 3940]
        # A clock set is never recorded exactly: its header answers it, with the recorded ACK.
        received.clear()
        await link.write(bytes.fromhex("2507001122334455667788"))
        await asyncio.sleep(0.06)
        assert [r.hex() for r in received] == ["450000"]
        await link.close()
        assert link.writes == [bytes.fromhex("1c0000")] * 4 + [bytes.fromhex("2507001122334455667788")]

    asyncio.run(go())


def test_a_stream_is_cut_to_whole_messages_and_a_stop_ends_it_after_the_message_in_flight() -> None:
    async def go():
        link = verisense().link()
        received, _ = await opened(link)
        await link.write(bytes.fromhex("2a010001"))
        await asyncio.sleep(0.1)
        stream = b"".join(received).hex()
        # Its ACK, then two whole stream messages of 0x40 bytes, nothing cut.
        assert stream.startswith("4a00003a4000")
        assert len(stream) // 2 == 3 + 2 * (3 + 0x40)
        await link.close()

        # A stop as the first message's first chunk arrives: the rest of that message, then what the
        # recording sent after the stop, and nothing more of the stream.
        late = TraceSensor([trace_text("verisense_session_streaming")])
        got: list = []

        def on_bytes(b: bytes) -> None:
            got.append(b)
            if b[0] == 0x3A and len(got) == 2:
                write_now(late, bytes.fromhex("2a010002"))

        await late.open(on_bytes, lambda _: None)
        await late.write(bytes.fromhex("2a010001"))
        await asyncio.sleep(0.15)
        whole = b"".join(got).hex()
        message = whole[6 : 6 + 2 * (3 + 0x40)]
        assert message.startswith("3a4000") and len(message) == 2 * (3 + 0x40), "the message in flight, whole"
        after = whole[6 + len(message) :]
        assert after.startswith("3a2c00") and after.endswith("4a0000"), after
        await late.close()

    asyncio.run(go())


def test_the_hooks_hold_until_released_fail_the_next_once_and_drop_the_link() -> None:
    async def go():
        device = verisense()
        link = device.link()
        received, lost = await opened(link)

        hold = link.hold_replies(0x1C)
        await link.write(bytes.fromhex("1c0000"))
        await asyncio.sleep(0.06)
        assert (hold.held, received) == (1, [])
        # Other requests are answered meanwhile.
        await link.write(bytes.fromhex("150000"))
        await asyncio.sleep(0.06)
        assert [r[0] for r in received] == [0x35]
        hold.release()
        assert hold.held == 0
        await asyncio.sleep(0.06)
        assert [r[0] for r in received] == [0x35, 0x3C]

        # The next calibration read NACKed; the one after it answered as recorded.
        received.clear()
        device.fail_next([0x1D, 0x00, 0x00], [0x7D, 0x00, 0x00])
        await link.write(bytes.fromhex("1d0000"))
        await asyncio.sleep(0.03)
        await link.write(bytes.fromhex("1d0000"))
        await asyncio.sleep(0.06)
        assert received[0].hex() == "7d0000" and received[1][0] == 0x3D

        # Sent unasked, as given: a Verisense's bytes are not framed.
        received.clear()
        device.push(b"\x01\x02")
        await asyncio.sleep(0.03)
        assert received == [b"\x01\x02"]

        assert device.drop("out of range") is True
        assert lost == ["out of range"] and link.closed
        with pytest.raises(ConnectionError):
            await link.write(bytes.fromhex("1c0000"))
        assert device.drop() is False, "none open"
        with pytest.raises(ValueError):
            device.hold_replies(b"")

    asyncio.run(go())


def test_a_hold_set_before_a_connection_holds_its_writes_and_a_closed_link_s_are_not_answered() -> None:
    async def go():
        device = verisense()
        hold = device.hold_replies(0x13)
        first = device.link()
        received, _ = await opened(first)
        await first.write(bytes.fromhex("130000"))
        await first.close()
        second = device.link()
        again, _ = await opened(second)
        await second.write(bytes.fromhex("130000"))
        assert hold.held == 2
        hold.release()
        await asyncio.sleep(0.06)
        assert received == [], "the closed link's write unanswered"
        assert again[0][0] == 0x33
        assert device.writes == [bytes.fromhex("130000")] * 2
        await second.close()

    asyncio.run(go())


def test_a_link_reopened_is_answered_from_each_write_s_first_recording_again() -> None:
    async def go():
        link = verisense().link()
        received, _ = await opened(link)
        for _ in range(2):
            await link.write(bytes.fromhex("1c0000"))
            await asyncio.sleep(0.06)
        link.reopen()
        await link.write(bytes.fromhex("1c0000"))
        await asyncio.sleep(0.06)
        assert [r[13] | r[14] << 8 for r in received] == [3950, 3945, 3950]
        await link.close()
        with pytest.raises(ConnectionError):
            link.reopen()

    asyncio.run(go())


def test_writes_are_answered_in_the_order_they_were_made() -> None:
    """GET_SHIMMER_VERSION twice, then GET_FW_VERSION, all made before a reply has come, are answered in
    that order, as a device answers, though GET_FW_VERSION's reply was recorded sooner after its write
    (DEV-1741). The later two are answered as the replies before them are reported sent, so this
    binding carries out what reporting a send gives."""

    async def go():
        link = RecordedSensor([trace_text("shimmer3r_session")]).link()
        received, _ = await opened(link)
        for write in ("3f", "3f", "2e"):
            await link.write(bytes.fromhex(write))
        expected = "ff250a" + "ff250a" + "ff2f030001000110"
        deadline = time.monotonic() + 5
        while len(b"".join(received)) < len(expected) // 2 and time.monotonic() < deadline:
            await asyncio.sleep(0.01)
        assert b"".join(received).hex() == expected
        await link.close()

    asyncio.run(go())


def test_the_hooks_act_on_the_recorded_shimmer3r_from_another_thread_a_held_read_and_a_drop() -> None:
    device = RecordedSensor([trace_text("shimmer3r_session"), trace_text("status_read_on_demand_while_ready")],
                            pace=FAST)
    link = device.link()
    with Session(link) as s:
        assert s.state is State.READY
        # GET_VBATT (0x95) held: the read waits until it is released.
        hold = link.hold_replies(0x95)
        read = []
        reader = threading.Thread(target=lambda: read.append(s.read_battery()))
        reader.start()
        time.sleep(0.2)
        assert (hold.held, read) == (1, [])
        hold.release()
        reader.join(5)
        assert read and read[0].percent == 100.0

        link.drop("switched off")
        assert link.closed
        with pytest.raises(SessionError, match="switched off"):
            s.read_battery()


def test_what_a_replay_cannot_give_the_device_keeps_across_links() -> None:
    device = RecordedSensor(
        [trace_text(name) for name in ("shimmer3r_session", "status_read_on_demand_while_ready",
                                       "red_led_toggled", "config_bytes_written")],
        pace=FAST,
    )
    statuses = []

    def on_event(e) -> None:
        if DeviceStatus.of(e) is not None:
            statuses.append(DeviceStatus.of(e).red_led_on)

    with Session(device.link(), on_event=on_event) as s:
        assert s.read_status().red_led_on is False
        assert s.toggle_led().complete
        assert s.read_status().red_led_on is True, "the toggled LED, in the status"
        # A status the device pushes, framed for the link (the handshake's 1-byte checksum).
        pushed = len(statuses)
        device.push([0x8A, 0x71, 0x25 | 0x80, 0x00])
        deadline = time.monotonic() + 2
        while len(statuses) == pushed and time.monotonic() < deadline:
            time.sleep(0.01)
        assert len(statuses) > pushed, "the pushed status"

        # A configuration written reads back as written: a byte the recordings never wrote.
        config = bytearray(s.configuration)
        config[3] ^= 0x04
        result = s.write_configuration(bytes(config))
        assert result.complete, result
        assert s.configuration[3] == config[3]
    # The device keeps its state across links: the LED stays on, the configuration as written.
    with Session(device.link()) as again:
        assert again.read_status().red_led_on is True
        assert again.configuration[3] == config[3]


IMAGE = bytes((i * 7 + 3) & 0xFF for i in range(1300))
NEW_VERSION = "CYW20820 app=v01.04.18.18, stack=0x00000000, protocol=0x0104, hardware=0xf1"


def test_its_module_update_channel_takes_an_image_and_the_module_restarts_on_its_new_version() -> None:
    device = RecordedSensor([trace_text("if820_shimmer3r_v1_01_022"), trace_text("bt_version_read")], pace=FAST)
    device.set_version_after_update(NEW_VERSION)
    link = device.link()
    with Session(link) as s:
        old = s.read_bluetooth_module_version()
        assert old != NEW_VERSION
        progress = []
        r = s.update_module(IMAGE, on_progress=lambda sent, total: progress.append(sent))
        assert r.complete, r.message
        assert (r.bytes, r.service) == (1300, "plain")
        assert progress[-1] == 1300
        # After a good VERIFY the module restarts, which drops the link.
        deadline = time.monotonic() + 2
        while not link.closed and time.monotonic() < deadline:
            time.sleep(0.01)
        assert link.closed
    with Session(device.link()) as again:
        assert again.read_bluetooth_module_version() == NEW_VERSION


def test_its_module_update_channel_can_refuse_verify() -> None:
    device = RecordedSensor([trace_text("if820_shimmer3r_v1_01_022")], pace=FAST)
    device.set_update_options(refuse_verify=True)
    with Session(device.link()) as s:
        r = s.update_module(IMAGE)
        assert not r.complete and r.status == 3, r
        assert s.state is State.READY


def test_its_module_update_channel_stalls_on_long_writes_and_restarts_late() -> None:
    # A data write over 200 bytes is never written: the update drops the link, reconnects and goes
    # on at a write size that is written. The write left stalled fails with the link, as over GATT.
    device = RecordedSensor([trace_text("if820_shimmer3r_v1_01_022"), trace_text("bt_version_read")], pace=FAST)
    device.set_version_after_update(NEW_VERSION)
    device.set_update_options(stall_above=200, late_restart=True)
    said = []
    with Session(device.link()) as s:
        r = s.update_module(IMAGE, on_status=said.append)
        assert r.complete, r.message
        assert r.chunk <= 200 and any("stalled" in line for line in said), said
    # Restarted late: the old version for one more connection, then the new.
    with Session(device.link()) as again:
        assert again.read_bluetooth_module_version() != NEW_VERSION
    with Session(device.link()) as again:
        assert again.read_bluetooth_module_version() == NEW_VERSION
