"""The report's bookkeeping for a unit that stops answering, and an item's runs: no hardware, so
these run in CI."""

from conftest import RECOVER_S, Session, Unit, cases_for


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
