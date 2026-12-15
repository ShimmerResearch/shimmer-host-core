"""sd.abort: an SD download aborted partway, then the next command at once, whose reply must be its
own. The abort's ACK and the window's closing frame (SD_FILE_STATUS) can come in either order: a
Shimmer3R still sending the window ACKs the abort and then closes the window, while one that has
already sent the whole window, as it often has with tens of kilobytes in flight, closes it and then
only ACKs the abort. A host that ends the download on the closing frame alone takes that late ACK as the
next command's reply. Reads the card; writes nothing to it or to the unit."""

import time

import pytest

from checks import sd_abort_order

WINDOW = 128 * 1024
# A file of at least half a window and at most 1 MB, a few seconds a download. In a file of one
# window or less, "short of a window's end" is short of the end of what that window sends.
SIZES = (64 * 1024, 1024 * 1024)
# The longest path the device takes in an SD command; a session's longer names are left alone.
PATH_MAX = 96
# Where each download is aborted, by the bytes held. Mid-window, the unit is usually still sending
# when the abort reaches it, and its ACK comes first. Just short of a window's end, or of the file's,
# it has usually sent the whole window, and the closing frame comes first; at the file's end, that
# frame says the file is complete.
AIMS = (("mid-window", lambda size: 40 * 1024),
        ("short of a window's end", lambda size: min(WINDOW, size) - 2 * 1024),
        ("short of the file's end", lambda size: size - 8 * 1024))
ROUNDS = 2
# The library ends an abort once it has the ACK and the closing frame, or 2 s with no data frame of
# the window, at most 20 s after the abort: a Shimmer3R sends what its 32 KB TX ring holds first,
# about 2 s over a slow BLE link.
RESULT_WITHIN_S = 21.0
STATUS_UNAVAILABLE, STATUS_BUSY, XFER_HOST_ABORT = 0xF0, 0xF1, 2
ORDER = {"ack": "an ACK first", "status": "the closing frame first", "": "neither seen"}


@pytest.mark.quick
@pytest.mark.hil("sd.abort")
def test_sd_abort(case, host_run):
    from shimmer_host_core.logandstream import LogAndStreamProtocol, SdResult

    if not hasattr(LogAndStreamProtocol, "sd_abort"):
        pytest.skip("not_covered: the library under test has no SD file transfer")

    async def scenario(h):
        from host import HostError
        from shimmer_host_core import EventType, State

        def results(before):
            return [SdResult.of(e) for e in h.events[before:] if e.type is EventType.SD_RESULT]

        async def call(out, seconds):
            before = len(h.events)
            await h.apply(out)
            if not await h.run(lambda: results(before) and h.p.state is State.READY, seconds):
                raise HostError(f"no SD result within {seconds:g} s (state {h.p.state.name})")
            return results(before)[-1]

        async def listing(path):
            entries = []
            while True:
                r = await call(h.p.sd_list_directory(path, len(entries)), 10)
                if not r.complete:
                    raise HostError(f"listing {path}: {r.message}")
                entries += r.entries
                if r.figures[1] != 1 or not r.entries:
                    return entries

        # The card: a Shimmer3 has none to read, and a unit docked, on USB, logging or sensing
        # refuses it. Each is the bench's, not the library's.
        first = await call(h.p.sd_list_directory("data", 0), 10)
        if not first.complete:
            if first.status in (None, STATUS_UNAVAILABLE, STATUS_BUSY):
                return {"not_covered": f"the card cannot be read: {first.message}. The item needs a "
                                       "Shimmer3R, undocked, neither logging nor sensing"}
            raise HostError(f"listing data/: {first.message}")
        path, size = "", 0
        for trial in (e for e in await listing("data") if e.directory):
            for session in (e for e in await listing(f"data/{trial.name}") if e.directory):
                for f in await listing(f"data/{trial.name}/{session.name}"):
                    if (not f.directory and not f.name_truncated and SIZES[0] <= f.size <= SIZES[1]
                            and not f.name.upper().startswith("AUDIO")  # the microphone's files
                            and len(f"data/{trial.name}/{session.name}/{f.name}") <= PATH_MAX):
                        path, size = f"data/{trial.name}/{session.name}/{f.name}", f.size
                        break
                if path:
                    break
            if path:
                break
        if not path:
            return {"not_covered": f"no file of {SIZES[0]} to {SIZES[1]} bytes in a session under data/"}
        case.note(f"{path}, {size} bytes")

        problems, orders = [], []
        for n in range(ROUNDS):
            for label, aim in AIMS:
                at = aim(size)
                where = f"aborted {label} (byte {at})"
                before = len(h.events)
                h.received = bytearray()
                held, looked = 0, before

                def bytes_held():
                    nonlocal held, looked
                    for e in h.events[looked:]:
                        if e.type is EventType.SD_DATA:
                            held = max(held, e.sd_offset + len(e.packet))
                    looked = len(h.events)
                    return held

                await h.apply(h.p.sd_download(path, 0))
                await h.run(lambda: bytes_held() >= at or results(before), 60)
                if results(before) and results(before)[-1].complete and h.p.state is State.READY:
                    # The file's last bytes and its end came in one read: nothing left to abort.
                    case.say(f"{where}: the download was complete before the abort could be sent")
                    orders.append(None)
                    continue
                if results(before) or bytes_held() < at:
                    ended = results(before)[-1].message if results(before) else f"state {h.p.state.name}"
                    problems.append(f"{where}: the download did not reach byte {at}: {ended}")
                    return {"problems": problems, "orders": orders}

                abort_at, sent = len(h.received), time.monotonic()
                out = h.p.sd_abort()
                wrote = list(out.writes)
                await h.apply(out)
                if not wrote:
                    problems.append(f"{where}: the abort sent nothing while downloading")
                ended = await h.run(lambda: results(before) and h.p.state is State.READY, RESULT_WITHIN_S)
                took_ms = (time.monotonic() - sent) * 1000
                order = sd_abort_order(bytes(h.received), abort_at, h.p.crc_mode)
                h.received = None
                if not ended:
                    problems.append(f"{where}: no result and READY within {RESULT_WITHIN_S:g} s of the abort "
                                    f"(state {h.p.state.name})")
                    return {"problems": problems, "orders": orders}
                r = results(before)[-1]
                orders.append(order)
                case.say(f"{where}: {ORDER[order]}; {r.message}, {took_ms:.0f} ms after the abort")
                if r.complete:
                    if int(r.figures[0]) != size:
                        problems.append(f"{where}: complete at byte {int(r.figures[0])} of {size}")
                elif r.status != XFER_HOST_ABORT:
                    problems.append(f"{where}: ended other than aborted: {r.message}")
                if int(r.figures[0]) != bytes_held():
                    problems.append(f"{where}: the result says to resume at byte {int(r.figures[0])}, "
                                    f"where the bytes delivered end at {bytes_held()}")

                # A second abort, the download over, sends nothing; then the next command at once.
                again = h.p.sd_abort()
                if again.writes:
                    problems.append(f"{where}: a second abort, the download over, sent "
                                    f"{', '.join(bytes(w).hex() for w in again.writes)}")
                await h.apply(again)
                asked = len(h.events)
                await h.apply(h.p.read_status())
                try:
                    answered = await h.run(lambda: any(e.type is EventType.STATUS for e in h.events[asked:])
                                           and h.p.state is State.READY, 6)
                except HostError as e:
                    problems.append(f"{where}, {ORDER[order]}: the status read after it: {e}")
                    return {"problems": problems, "orders": orders}
                if not answered:
                    problems.append(f"{where}: no status reply within 6 s of the abort's result")
                errors = [e.message for e in h.events[before:] if e.type is EventType.ERROR]
                if errors:
                    problems.append(f"{where}: {'; '.join(errors)}")
                discarded = [e.message for e in h.events[before:] if e.type is EventType.DISCARDED]
                if discarded:
                    case.say(f"{where}: discarded {'; '.join(discarded)}")
        return {"problems": problems, "orders": orders}

    outcome = host_run(scenario)
    if "not_covered" in outcome:
        pytest.skip(f"not_covered: {outcome['not_covered']}")
    orders = [o for o in outcome["orders"] if o is not None]
    late = len(outcome["orders"]) - len(orders)
    case.note(f"{len(orders)} aborts: the closing frame first in {orders.count('status')}, "
              f"an ACK first in {orders.count('ack')}"
              + (f", neither seen in {orders.count('')}" if "" in orders else "")
              + (f"; {late} download(s) complete before the abort could be sent" if late else ""))
    if not orders and not outcome["problems"]:
        pytest.fail("no download was still under way to abort")
    problems = outcome["problems"]
    assert not problems, "; ".join(problems)
