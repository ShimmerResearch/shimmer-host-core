"""Opt-in physical USB configuration write/read-back/restore check.

Set HIL_USB_PORT to a Shimmer3R USB-C port or a Shimmer3 dock's serial port. This test
changes one reversible setting and always attempts to restore the original configuration.
"""

import asyncio
import os

import pytest


SETTING = "rtc_error_leds"


def writable_differences(expected: bytes, actual: bytes) -> list[int]:
    """Ignore only the configuration-file flag that the firmware owns."""
    if len(expected) != len(actual):
        return [-1]
    return [i for i, (a, b) in enumerate(zip(expected, actual))
            if (a ^ b) & (0xFE if i == 230 else 0xFF)]


@pytest.mark.writes_infomem
def test_usb_configuration_write_restore():
    asyncio.run(_check_usb_configuration_write_restore())


async def _check_usb_configuration_write_restore():
    port = os.environ.get("HIL_USB_PORT")
    if not port:
        pytest.skip("set HIL_USB_PORT to opt in to a physical USB write test")

    from device import make_session
    from links import Target, USB

    def session():
        return make_session(Target("Shimmer USB", USB, port), lambda _s, _message: None)

    async def write_and_check(s, data: bytes, value: int):
        before = s.configuration_writes
        s.write_configuration(data)
        async def completed():
            end = asyncio.get_running_loop().time() + 20
            while s.configuration_writes == before and asyncio.get_running_loop().time() < end:
                await asyncio.sleep(0.02)
            return s.configuration_writes > before
        assert await completed(), "no USB configuration write result"
        assert s.configuration_complete is True, s.configuration_result
        config, actual = s.edit_configuration()
        assert config is not None
        try:
            assert config.get(SETTING) == value
        finally:
            config.close()
        assert not writable_differences(data, actual), "USB configuration read-back differs"

    s = session()
    original = None
    original_value = None
    write_started = False
    try:
        assert await s.connect(), "USB handshake failed"
        config, original = s.edit_configuration()
        assert config is not None and original
        try:
            options = next((setting.options for setting in config.settings if setting.key == SETTING), ())
            assert {option.value for option in options} == {0, 1}, f"{SETTING} is unavailable"
            original_value = config.get(SETTING)
            config.set(SETTING, 1 - original_value)
            edited = config.bytes
        finally:
            config.close()
        assert len(writable_differences(original, edited)) == 1
        write_started = True
        try:
            await write_and_check(s, edited, 1 - original_value)
        finally:
            if not s.idle:
                await s.disconnect()
                s = session()
                assert await s.connect(), "USB reconnect for restoration failed; verify the unit manually"
            await write_and_check(s, original, original_value)
    finally:
        await s.disconnect()

    if write_started:
        s = session()
        try:
            assert await s.connect(), "USB reconnect after restore failed"
            config, actual = s.edit_configuration()
            assert config is not None
            try:
                assert config.get(SETTING) == original_value
            finally:
                config.close()
            assert not writable_differences(original, actual), "restoration differs on fresh USB read"
        finally:
            await s.disconnect()
