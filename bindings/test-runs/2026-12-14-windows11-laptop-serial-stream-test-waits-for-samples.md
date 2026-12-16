# The serial-link stream test waits for its samples, not 1 s (DEV-1740)

- **When:** 2026-12-14
- **Commit:** this change, on C ABI 40 (`main` at `430af68b`)
- **Where:** a Windows 11 laptop with 32 logical cores, Windows 11 Pro 10.0.26200
- **Toolchains:** Rust 1.99.0 (GNU), the core built with `cargo build --release`; .NET SDK 10.0.405 (the tests on
  net8.0)
- **Hardware:** none

DEV-1739's loaded runs ([run](2026-12-14-windows11-laptop-serial-end-and-reconnect-tests.md)) saw C#
`TheHandshakeAndAStreamOverASerialLinkAgainstTheRecordedShimmer3R` (`SessionTests.cs`) fail once in 32, with every
process pinned to 2 busy cores: "0 samples in 1 s". The handshake and the start's ACK had passed. That run asked
whether it was one more fixed wait, or packets lost or never sent. It is a fixed wait. No library behaviour changed
here: one test changed. The load runs also found a real defect in the recorded sensor, which is not fixed here
(DEV-1741, below).

## What the test depended on

The test opens a session over `SerialLink` on the tests' `SensorStream`, which carries the recorded sensor's bytes.
It starts streaming, waits a fixed `Task.Delay(1000)`, and expects more than 20 samples.

Each packet reaches the session on two threads:

1. **The recorded sensor's own thread** (`OrderedScheduler`). At the START write the recorded sensor schedules the
   whole recorded stream, each packet at its recorded time after the write: the ACK at 77 ms, the first data at
   256 ms, then a chunk about every 120 ms.
2. **`SerialLink`'s read loop,** a thread-pool task, which passes each chunk to the session.

`StartStreamingAsync` completes on the ACK, so the test's second covers the packets due between about 0.25 s and
1.1 s after the START write. If either thread does not run for that whole second, the test counts 0. Nothing is
lost: when the recorded sensor's thread runs again it sends every packet that has fallen due, in order, and the read
loop passes each one on. The load runs below saw both threads held up, each on its own, for over 0.6 s.

**Nothing on the path loses or withholds a packet:**

- The recorded sensor cancels what it has scheduled only at a stop, a close or a drop (`src/recorded.rs`: `close`,
  `drop_link`, and a STOP in `answer`). It drops a packet falling due only after a cancel, or once its link is over
  (`RecordedDevice.Deliver`). Neither happens in this test.
- `SensorStream`'s channel is unbounded, and its reads return each chunk whole.
- The read loop passes on every chunk it reads, until the stream ends or the link is closed.
- The protocol writes nothing during a stream's first second. The streaming keep-alive is off unless a host turns it
  on, and its period is 2 s (`STREAM_KEEP_ALIVE_PERIOD_MS`).

**Fix:** the test awaits its 21st sample, at most 15 s (as long as the file's `Within`), instead of counting after
1 s. If the samples do not come, it fails with the count it has.

## Tests

### The failure, forced, before and after

A scratch stream like `SensorStream`, deleted afterwards, held one of the two threads for 1.1 s after the start's
ACK. Scratch copies of the test, as on `main` and as fixed, ran over it, 3 times each:

| Held | `main`'s | Fixed |
|---|---|---|
| the read loop: its next read after the ACK sleeps 1.1 s | failed 3 of 3: "0 samples in 1 s", as in DEV-1739's run | passed 3 of 3 |
| the recorded sensor's thread: it sleeps 1.1 s after sending the ACK | failed 3 of 3: "0 samples in 1 s" | passed 3 of 3 |

### What load does to the path

A scratch copy of the test (the probe), deleted afterwards, timestamped each packet as the recorded sensor sent it
and as the read loop read it, and each sample, and counted the samples in the test's second. Every process and the
CPU-bound processes were pinned to 2 cores.

| Run | Result |
|---|---|
| As in DEV-1739's run: `SessionTests` and the probe, 32 runs, 8 at a time, 2 CPU-bound processes, on 2 cores (affinity mask 3) | 32 of 32. The probe counted 36 to 42 samples in its second. A packet waited at most 42 ms between being sent and being read |
| Heavier: the real test and the probe on their own, 16 at a time, 4 CPU-bound processes, on 2 cores (mask 0xC); stopped after 73 runs | the real test failed 5 times: 3 with too few samples in 1 s (11, 11, 5), 2 in the handshake (below). The probe saw too few samples 4 times (11, 11, 5, 5) and the handshake failure 3 times |

In the heavier run the probe's count in the second spread from 5 to 122: 36 or 42 in 41 of 71 runs, 20 or fewer
in 4. A count over 51 (the stream's rate is 51.2 Hz) is a backlog arriving at once after a held-up start.

The probe's timelines of the four runs with too few samples:

- **Three times the recorded sensor's thread sent nothing,** for 618 ms, over 720 ms and over 730 ms, inside the
  test's second. In the first, it then sent the five overdue chunks together, in order, 22 ms before the count.
  The read loop passed them on 4 ms after the count, which had seen 11 samples.
- **Once the recorded sensor sent every chunk on time,** and the read loop read none of them for over 770 ms, until
  after the count.
- The thread pool had at most one item waiting throughout, so the threads were not starved of pool threads: the
  operating system did not run them.

### After the fix

The same two loads again, with the fixed test, a scratch copy of `main`'s test, and the probe, which now records
its count in the second and then awaits the 21st sample as the fixed test does:

| Run | Result |
|---|---|
| Heavier, as above: the fixed test, `main`'s copy and the probe, 80 runs, 16 at a time, 4 CPU-bound processes, on 2 cores (mask 0xC) | the fixed test 79 of 80: its one failure was in the handshake, "no ACK to INQUIRY within 2000 ms" (below). `main`'s copy 78 of 80: "11 samples in 1 s" once, and DEV-1741's handshake failure once. The probe 80 of 80, its count in the second from 23 to 109 |
| As in DEV-1739's run: `SessionTests` (33 tests), 32 runs, 8 at a time, 2 CPU-bound processes, on 2 cores (mask 3) | 32 of 32 |

The tests of one class run one after another in a process, so the fixed test and `main`'s copy never met the same
stall. The forced runs above are what show the fixed test outlasting one.

### Full suite

The test diff applies cleanly on DEV-1738's and DEV-1739's branches.

| Run | Result |
|---|---|
| `cargo build --release` | built |
| C#, `dotnet test` | library 516, Capture 55, Capture UI 7: all passed; no warning from the changed file |

## Found, not changed here

- **The recorded sensor can answer two writes out of order: DEV-1741.** Under the heavier load, tests failed in the
  handshake with "expected response 0x65 to GET_DAUGHTER_CARD_ID, got 0x25": 4 of 146 runs before the fix (the
  real test and the probe), and 1 of 240 after it (`main`'s copy). GET_SHIMMER_VERSION's reply was more than 2 s
  late, so the protocol sent it again. The recorded sensor times each reply from the write it answers, so the reply
  to the next command (GET_FW_VERSION, recorded 18 ms after its write) came before the second GET_SHIMMER_VERSION
  reply (31 ms). That second reply then came while
  GET_DAUGHTER_CARD_ID waited, where the protocol no longer drops it. A real device answers in the order it is
  written to, and there the protocol drops the second reply while GET_FW_VERSION waits. A scratch stream that held
  the first reply until the protocol had sent the command again failed 3 of 3 the same way. The fix belongs in the
  recorded sensor, not in the test or the protocol.
- **A stall over 2 s outlasts the protocol's command timeout.** The real test failed in the handshake twice under
  the heavier load, once before the fix and once after: "no ACK to GET_DAUGHTER_CARD_ID within 2000 ms" and "no
  ACK to INQUIRY within 2000 ms". That is the library's 2 s command timeout working as it does against a device
  that answers late. A test can't wait that out without a change to the library's timeout, so it stays. It took
  four CPU-bound processes and sixteen test processes on two cores, and DEV-1739's load never showed it.
- **`TheHandshakeAgainstTheRecordedShimmer3RThenAStreamAndAStop`** in the same file streams over the recorded
  sensor's own link for a fixed 1.5 s and expects more than 30 samples. Its packets reach the session on the
  recorded sensor's thread alone, so only one thread can hold it up, but a hold of 1.5 s fails it the same way. It
  has not failed in any run so far.
- **The other fixed waits** that DEV-1739's run counted (25 `Task.Delay` in the C# tests, 43 `sleep` in the
  TypeScript tests) are still not audited.

## Not run

- macOS and Linux: CI runs them.
- The other bindings: no other binding's code or tests changed. Their recorded sensors time replies the same way
  (DEV-1741), but the test changed here is C#'s alone.
- No HIL: no hardware path changed.
