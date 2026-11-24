# A base's commands sent again (DEV-1548): the bench Base6, through the Python binding

- **When:** 2026-11-24, 18:27 to 18:33
- **Commit:** `8a65fdb`, the `DEV-1548_smart_dock_retry` branch. The library is 0.1.0, ABI 25, built with Rust 1.99.0 and the GNU host.
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Python 3.10.11, pyserial
- **Base:** a Base6 on firmware 0.1.0 (`SDV$`: `V,2,1,0,1,0`). The command port was channel B and the Shimmer's UART channel D.
- **Units:** four Shimmer3s on LogAndStream v1.01.010, in slots 1 to 4. Slots 5 and 6 were empty.

  | Slot | Unit |
  |---|---|
  | 1 | B8B6 |
  | 2 | A615, a Bridge Amplifier+ (SR49-3-1) |
  | 3 | 67A0, an IMU (SR31-9-1) |
  | 4 | D1E8, a GSR+ (SR48-3-0) |

## `hil/base_hil.py`, four runs

`python hil/base_hil.py --command-port <channel B> --uart-port <channel D>` ran four times in a row, about 60 s each.

| Item | Result |
|---|---|
| `base.connect` | passed, 4 of 4: a Base6, firmware 0.1.0, 6 slots, with slots 1 to 4 holding a Shimmer |
| `base.active_slot` | passed, 4 of 4: no slot routed |
| `base.select` | passed, 16 of 16 (4 slots in each run). Each slot settled in 1.9 s. Each Shimmer was READY over the dock protocol, read a battery of 4.16 to 4.19 V and a 384-byte configuration, then was released |
| `base.select_sd` | passed, 4 of 4: slot 1 with its SD card, settled in 7.5 s, then released |
| `base.release` | passed, 4 of 4: every slot released, and the base says none is routed |

**The base refused nothing in these runs.** None of the four logs has a `DISCARDED` event. That is about 60 base commands, each taken on its first try.

That morning, the same base had refused most of the HIL harness's slot commands. The likely difference is pacing:
- **The library waits.** It sends a command only once the last one has been answered and, after a slot change, has settled (1.5 s, or 6 s with the SD card).
- **So it never writes into the base's busy window.** DEV-1552 measured that window as 50 to 100 ms after an `SDC` reply.

So these runs show the normal path working on real firmware. They do not exercise the resend; the next section does.

## The resend, against the base's firmware

A script, not kept in the repository, drove the Python binding's `SmartDockProtocol` on the command port. It mangled only the first try of each command below, in the two ways the base's UART loses a byte while its main loop is busy (`smartdock-firmware`, `CBase6/main.c`, `USCI_A0_ISR`):
- **First byte lost:** the base answers `E` at the `$`.
- **`$` lost:** the base gives no answer.

Every later try was written whole.

| Command | First try sent as | What the base did | How the call ended |
|---|---|---|---|
| `SDQ$` | `DQ$` | `E` after 31 ms | complete on try 2 of 8: slots 1 to 4 hold a Shimmer |
| `SDP$` | `SDP` | no answer | sent again after 1000 ms with no answer, then complete on try 2 of 8: no slot routed |
| `SDP,02$` | `DP,02$` | `E` | complete on try 2 of 8: slot 2 routed, settled 1500 ms |
| `SDD$` | `DD$` | `E` | complete on try 2 of 8: no slot routed |

- **Each failed try was one `DISCARDED` event,** for example `SDQ$: refused (E), try 1 of 8; sent again in 2000 ms`. The next try went 2000 ms later.
- **The `$`-less fragment did no harm.** The base answered the whole `SDP$` that followed it 3 s later.
- **The base was left as found.** `SDQ$` and `SDP$`, sent whole afterwards, read `Q,111100` and no slot routed.

## Not run

| What | Why |
|---|---|
| A base refusing one command 8 or more times in a row | not seen at the library's pace. The HIL harness has seen it on this base and retries 15 times. The library would end such a call REFUSED after the eighth try, 14 s in |
| The Base15 | not connected to this laptop in this sitting |
| The other bindings' base links | only the Python binding has a base runner on Windows. The Web Serial runner (`hil-serial.mjs`) was not run |
