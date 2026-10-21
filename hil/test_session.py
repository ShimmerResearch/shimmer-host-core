"""The report's bookkeeping for a unit that stops answering: no hardware, so these run in CI."""

from conftest import RECOVER_S, Session, Unit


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
