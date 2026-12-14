"""The report's bookkeeping for a unit that stops answering, and an item's runs: no hardware, so
these run in CI."""

import pytest

from conftest import BLUETOOTH, RECOVER_S, TRANSPORTS, Session, Unit, cases_for, load_rig


def session():
    return Session("bench", [], ".", ".", 0.0)


UNIT = Unit("s3r-86f8", "shimmer3r", "EC06D80D86F8", transports=("ble", "classic"))


def test_a_hung_unit_fails_the_last_run_that_reached_it():
    s = session()
    s.record("stream.rest", "pass", "s3r-86f8 ble: fine")
    s.last_run[UNIT.name] = ("stream.rest", "ble")
    why = s.unit_hung(UNIT, "did not open")
    assert s.items["stream.rest"]["status"] == "fail"
    assert "after stream.rest over ble" in why
    assert f"{RECOVER_S:.0f} s later" in why
    assert s.unresponsive[UNIT.name] == why


def test_a_unit_that_never_answered_blames_no_run():
    s = session()
    why = s.unit_hung(UNIT, "did not open in 3 tries")
    assert s.items == {}
    assert "before any test" in why and "did not open in 3 tries" in why


BLE_ONLY = Unit("s3r-2f31", "shimmer3r", "E747AA7D2F31", transports=("ble",))


def runs(cases):
    return [f"{u.name}-{t}" for u, t in cases]


def test_an_item_runs_on_every_unit_and_transport():
    assert runs(cases_for([UNIT, BLE_ONLY], ("ble", "classic"))) == [
        "s3r-86f8-ble", "s3r-86f8-classic", "s3r-2f31-ble", "s3r-2f31-classic"]


def test_an_item_run_once_a_unit_takes_the_first_transport_the_unit_lists():
    assert runs(cases_for([UNIT, BLE_ONLY], ("classic", "ble"), once_per_unit=True)) == [
        "s3r-86f8-classic", "s3r-2f31-ble"]
    # Narrowed to a transport, it runs over that one
    assert runs(cases_for([UNIT], ("classic", "ble"), only_transports=["ble"], once_per_unit=True)) == [
        "s3r-86f8-ble"]
    # A unit that lists none of them still gets its run, to be reported not covered
    assert runs(cases_for([BLE_ONLY], ("classic",), once_per_unit=True)) == ["s3r-2f31-classic"]


def test_hil_usb_port_alone_gives_a_usb_unit(tmp_path):
    bench, units, _ = load_rig(tmp_path / "no-rig.toml", "/dev/cu.usbmodem1")
    assert [(u.name, u.transports, u.usb_port) for u in units] == [("usb", ("usb",), "/dev/cu.usbmodem1")]
    assert load_rig(tmp_path / "no-rig.toml", "")[1] == []


def test_a_rig_unit_lists_usb_with_its_port(tmp_path):
    rig = tmp_path / "rig.toml"
    rig.write_text('[[unit]]\nname = "s3r"\nplatform = "shimmer3r"\nmac = "EC06D80D86F8"\n'
                   'transports = ["ble", "usb"]\nusb_port = "COM7"\n', encoding="utf-8")
    _, units, _ = load_rig(rig, "/dev/cu.other")  # the rig's own USB unit wins over $HIL_USB_PORT
    assert [(u.name, u.usb_port) for u in units] == [("s3r", "COM7")]
    assert runs(cases_for(units, ("usb",))) == ["s3r-usb"]


def test_a_rig_unit_names_its_classic_port_on_macos_and_linux(tmp_path):
    rig = tmp_path / "rig.toml"
    unit = '[[unit]]\nname = "s3r"\nplatform = "shimmer3r"\nmac = "EC06D80D86F8"\ntransports = ["classic"]\n'
    rig.write_text(unit + 'classic_port = "/dev/rfcomm0"\n', encoding="utf-8")
    assert load_rig(rig)[1][0].classic_port() == "/dev/rfcomm0"  # as named: no lookup by MAC
    rig.write_text(unit, encoding="utf-8")
    assert load_rig(rig)[1][0].classic_port_path == ""  # Windows: found by the MAC, as before


def test_a_rig_unit_can_keep_windows_own_ble_interval(tmp_path):
    rig = tmp_path / "rig.toml"
    unit = '[[unit]]\nname = "s3r"\nplatform = "shimmer3r"\nmac = "EC06D80D86F8"\ntransports = ["ble"]\n'
    rig.write_text(unit, encoding="utf-8")
    assert load_rig(rig)[1][0].ble_short_interval is True
    rig.write_text(unit + "ble_short_interval = false\n", encoding="utf-8")
    assert load_rig(rig)[1][0].ble_short_interval is False
    rig.write_text(unit + 'ble_short_interval = "no"\n', encoding="utf-8")
    with pytest.raises(pytest.UsageError):
        load_rig(rig)


def test_usb_config_write_is_a_hil_item_that_writes():
    # Without the hil marker, conftest's report hook drops its result from report.json.
    import test_usb_config

    marks = {m.name: m for m in test_usb_config.test_usb_config_write.pytestmark}
    assert marks["hil"].args == ("usb.config_write",)
    assert marks["hil"].kwargs["transports"] == ("usb",)
    assert "writes_infomem" in marks  # never in a routine run


def test_only_the_usb_items_run_over_usb():
    usb_only = Unit("usb", "", "", transports=("usb",), usb_port="COM7")
    assert runs(cases_for([usb_only], BLUETOOTH)) == ["usb-ble", "usb-classic"]  # reported not covered
    assert "usb" not in BLUETOOTH and "usb" in TRANSPORTS


def test_an_items_status_is_kept_per_link_for_the_report():
    s = session()
    s.record("stream.rest", "pass", "u ble: fine", "ble")
    s.record("stream.rest", "fail", "u classic: silent", "classic")
    s.record("stream.rest", "not_covered", "v ble: no link", "ble")
    assert s.items["stream.rest"]["status"] == "fail"
    assert s.items["stream.rest"]["links"] == {"ble": "not_covered", "classic": "fail"}


def test_a_link_the_rig_does_not_give_a_unit_is_not_a_run_of_that_link():
    from conftest import NOT_COVERED, link_of_skip
    # Shimmer3 BE69 has no BLE link in the rig: its skip must not hide 2F31's BLE passes.
    assert link_of_skip(f"{NOT_COVERED}the rig lists no ble link for s3-be69", "ble") is None
    # Any other reason the case was not covered still counts against its link.
    assert link_of_skip(f"{NOT_COVERED}a known issue on the bench", "ble") == "ble"
    assert link_of_skip("Skipped: not_covered: the library cannot set the rate", "classic") == "classic"
