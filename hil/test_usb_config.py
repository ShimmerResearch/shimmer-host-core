"""usb.config_write: a reversible configuration write over USB, read back, restored, and read again
on a fresh link (hil/SPEC.md).

Over the dock protocol, through a Shimmer3R's USB-C port or a Shimmer3 dock's serial port: the
rig's `usb_port` for a unit that lists the `usb` transport, or $HIL_USB_PORT for a unit of its
own. It writes, so it runs only when asked for (`-m writes_infomem`). It toggles one setting,
`rtc_error_leds`, and restores the original whatever happened to the write; a failure of the write
and a failure of the restore are reported separately.
"""

import asyncio

import pytest

SETTING = "rtc_error_leds"
# The firmware owns byte 230 bit 0, its configuration file's flag: hil/SPEC.md, the byte-230 rule.
FIRMWARE_OWNED = {230: 0x01}
RESULT_S = 20


def writable_differences(expected: bytes, actual: bytes) -> list:
    """The bytes that differ, leaving out the bits the firmware owns (hil/SPEC.md, the byte-230
    rule). Bytes of another length differ as a whole: [-1]."""
    if len(expected) != len(actual):
        return [-1]
    return [i for i, (a, b) in enumerate(zip(expected, actual))
            if (a ^ b) & (0xFF & ~FIRMWARE_OWNED.get(i, 0))]


def test_the_byte_230_rule_leaves_out_only_the_configuration_file_flag():
    original = bytes(384)
    assert writable_differences(original, original[:230] + b"\x01" + original[231:]) == []
    assert writable_differences(original, original[:230] + b"\x02" + original[231:]) == [230]
    assert writable_differences(original, original[:12] + b"\x01" + original[13:]) == [12]
    assert writable_differences(original, original[:-1]) == [-1]


@pytest.mark.writes_infomem
@pytest.mark.hil("usb.config_write", transports=("usb",))
def test_usb_config_write(case, request):
    problems = asyncio.run(_write_and_restore(case, request.config.hil))
    assert not problems, "; ".join(problems)


async def _write_and_restore(case, hil) -> list:
    from device import make_session
    from links import USB, Target

    def session():
        return make_session(Target(f"{case.unit.name} USB", USB, case.unit.usb_port),
                            lambda _s, message: case.say(message))

    async def connect(s, why):
        if not await s.connect():
            raise AssertionError(f"{why}: the USB handshake failed ({s.last_error})")
        hil.identify(case.unit, s.summary)

    def read(s):
        config, data = s.edit_configuration()
        if config is None:
            raise AssertionError("no configuration to edit")
        try:
            options = {o.value for st in config.settings if st.key == SETTING for o in st.options}
            return config.get(SETTING), data, options
        finally:
            config.close()

    async def write_and_check(s, data: bytes, value: int, what: str):
        before = s.configuration_writes
        s.write_configuration(data)
        end = asyncio.get_running_loop().time() + RESULT_S
        while s.configuration_writes == before and asyncio.get_running_loop().time() < end:
            if not s.active:  # the link was lost: say so now, not after the timeout
                raise AssertionError(f"{what}: the link was lost ({s.last_error})")
            await asyncio.sleep(0.02)
        if s.configuration_writes == before:
            raise AssertionError(f"{what}: no write result in {RESULT_S} s")
        if s.configuration_complete is not True:
            raise AssertionError(f"{what}: {s.configuration_result}")
        case.say(f"{what}: {s.configuration_result}")
        got, actual, _ = read(s)
        if got != value:
            raise AssertionError(f"{what}: {SETTING} reads back {got}, not {value}")
        if writable_differences(data, actual):
            raise AssertionError(f"{what}: the read-back differs at {writable_differences(data, actual)}")

    problems = []
    s = session()
    try:
        await connect(s, "connect")
        value, original, options = read(s)
        if options != {0, 1}:
            return [f"{SETTING} is not an on/off setting on this unit ({sorted(options)})"]
        config, _ = s.edit_configuration()
        try:
            config.set(SETTING, 1 - value)
            edited = config.bytes
        finally:
            config.close()
        if len(writable_differences(original, edited)) != 1:
            return ["the edit changed more than one byte"]

        try:
            await write_and_check(s, edited, 1 - value, f"write {SETTING} {1 - value}")
        except Exception as e:
            problems.append(f"write: {e}")
        # The restore runs whatever the write did: firmware can store a write whose result is lost.
        try:
            if not s.idle:
                await s.disconnect()
                s = session()
                await connect(s, "reconnect to restore")
            await write_and_check(s, original, value, f"restore {SETTING} {value}")
        except Exception as e:
            problems.append(f"restore: {e}; check the unit's configuration by hand")
    finally:
        await s.disconnect()

    # A fresh link reads what the unit kept.
    s = session()
    try:
        await connect(s, "fresh link after the restore")
        got, actual, _ = read(s)
        if got != value or writable_differences(original, actual):
            problems.append(f"fresh read: {SETTING} {got}, differs at {writable_differences(original, actual)}")
        else:
            case.note(f"{SETTING} toggled {value} -> {1 - value} -> {value}, read back each time and on a fresh link")
    except Exception as e:
        problems.append(f"fresh read: {e}")
    finally:
        await s.disconnect()
    return problems
