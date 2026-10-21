"""The report's bookkeeping for a unit that stops answering, and the order the items run in: no
hardware, so these run in CI."""

from conftest import RECOVER_S, Session, Unit, run_order


def session():
    return Session("bench", [], ".", ".", 0.0)


UNIT = Unit("s3r-86f8", "shimmer3r", "EC06D80D86F8", transports=("ble", "classic"))
OTHER = Unit("s3-3e36", "shimmer3", "E8EB1B713E36", transports=("classic", "ble"))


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


class Item:
    """As much of a collected pytest item as run_order reads."""

    def __init__(self, unit=None, transport=None, switch=False):
        self.case = (unit.name, transport, switch) if unit else None
        if unit:
            self.callspec = type("CallSpec", (), {"params": {"case_params": (unit, transport)}})()
        self._marker = type("Marker", (), {"kwargs": {"switch": True} if switch else {}})()

    def get_closest_marker(self, name):
        return self._marker


def test_each_units_items_run_by_radio_with_the_switch_between():
    collected = [
        Item(UNIT, "ble"), Item(UNIT, "classic"), Item(OTHER, "classic"), Item(OTHER, "ble"),
        Item(UNIT, "ble"), Item(UNIT, "classic"),
        Item(UNIT, "classic", switch=True), Item(OTHER, "ble", switch=True),
        Item(),  # a check that needs no hardware
    ]
    order = {UNIT.name: 0, OTHER.name: 1}

    ran = [item.case for _, item in sorted(enumerate(collected), key=lambda e: run_order(e[1], e[0], order))]

    assert ran == [
        None,
        ("s3r-86f8", "ble", False), ("s3r-86f8", "ble", False),
        ("s3r-86f8", "classic", True), ("s3r-86f8", "classic", False), ("s3r-86f8", "classic", False),
        ("s3-3e36", "classic", False),
        ("s3-3e36", "ble", True), ("s3-3e36", "ble", False),
    ]
