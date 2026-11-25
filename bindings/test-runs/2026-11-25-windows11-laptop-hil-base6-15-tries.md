# A base's commands sent up to 15 times (DEV-1548): the bench Base6, through the Python binding

- **When:** 2026-11-25, 13:49 to 13:54
- **Commit:** `f27f96f`, the `DEV-1548_smart_dock_retry` branch, with `SmartDockProtocol`'s `TRIES` at 15. The library is 0.1.0, ABI 25, built with Rust 1.99.0 and the GNU host. Its offline base tests (`hil/test_base_offline.py`, which expect "try 1 of 15") passed 11 of 11 against the same build first.
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Python 3.10.11, pyserial
- **Base:** the bench Base6, firmware 0.1.0 (`SDV$`: hardware 2, identifier 1). The command port was channel B and the Shimmer's UART was channel D.
- **Units:** the four Shimmer3s of the [24 Nov runs](2026-11-24-windows11-laptop-hil-base6.md), idle on LogAndStream v1.01.010, in slots 1 to 4. Slots 5 and 6 were empty.

  | Slot | Unit |
  |---|---|
  | 1 | B8B6 |
  | 2 | A615, a Bridge Amplifier+ (SR49-3-1) |
  | 3 | 67A0, an IMU (SR31-9-1) |
  | 4 | D1E8, a GSR+ (SR48-3-0) |

## `hil/base_hil.py`, four runs

`python hil/base_hil.py --command-port <channel B> --uart-port <channel D>` ran four times in a row, 79 s each.

| Item | Result |
|---|---|
| `base.connect` | passed, 4 of 4: a Base6, firmware 0.1.0, 6 slots, with slots 1 to 4 holding a Shimmer |
| `base.active_slot` | passed, 4 of 4: no slot routed |
| `base.select` | passed, 16 of 16 (4 slots in each run). Each slot settled in 1.9 s. Each Shimmer was READY over the dock protocol, read a battery of 4.16 to 4.19 V and a 384-byte configuration, and was released |
| `base.select_sd` | passed, 4 of 4: slot 1 with its SD card, settled in 7.5 s, then released |
| `base.resend` | passed, 16 of 16 (4 commands in each run). `SDQ$`, `SDP,01$` and `SDD$`, each first sent short its first byte, got `E`. `SDP$`, first sent short its `$`, got no answer within 1000 ms. Each was sent again 2000 ms later and taken on try 2 of 15 with a whole command's answer: slots 1 to 4 hold a Shimmer; slot 1 routed and settled 1500 ms, the Shimmer's UART its Shimmer's; slot 1 routed; then none |
| `base.release` | passed, 4 of 4: every slot released, and the base says none is routed |

**The base refused nothing else.** Each run's log has exactly four `DISCARDED` events, each `try 1 of 15`: the four cut tries. Every other command was taken on its first try, as on 24 Nov at 8 tries. The library's pacing keeps its commands out of the base's busy window (DEV-1552: 50 to 100 ms after an `SDC` reply).

So 15 tries changes nothing a working base shows. These runs confirm that the 15-tries build drives real firmware, and that a refused or unanswered first try is reported against 15 and sent again 2 s later. A run of more than 8 refusals in a row, which is why `TRIES` went to 15, did not happen here. Tries 3 to 15 are covered by the core's tests and the `smart_dock_*` traces ([run](2026-11-25-windows11-laptop-base-commands-15-tries.md)), not by this base.

Nothing was written to any unit and none was reset: the dock reads were READY, the version, the battery and the configuration. The base was left with no slot routed.

## Not run

| What | Why |
|---|---|
| A base refusing one command more than 8 times in a row | not seen at the library's pace, at 8 tries or at 15 |
| The Base15 | run later the same afternoon ([run](2026-11-25-windows11-laptop-hil-base15-15-tries.md)) |
| The other bindings' base links | only the Python binding has a base runner on Windows. The Web Serial runner (`hil-serial.mjs`) was not run |
