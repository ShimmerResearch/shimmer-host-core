# A base's commands sent up to 15 times (DEV-1548): a Base15, through the Python binding

- **When:** 2026-11-25, 14:26 to 14:36
- **Commit:** `26caa52`, the `DEV-1548_smart_dock_retry` branch, with `SmartDockProtocol`'s `TRIES` at 15. The library is the same build as the [bench Base6 run](2026-11-25-windows11-laptop-hil-base6-15-tries.md) (no change under `src/` since `e88d697`): 0.1.0, ABI 25, Rust 1.99.0 with the GNU host.
- **Where:** a Windows 11 laptop, Windows 11 Pro 10.0.26200
- **Toolchains:** Python 3.10.11, pyserial
- **Base:** a Base15 on firmware 0.1.0 (`SDV$`: hardware 1, identifier 1), 15 slots. The command port was channel B and the Shimmer's UART was channel D.
- **Units:** six Shimmer3s, idle, in six of the 15 slots:

  | Slot | Unit |
  |---|---|
  | 1 | D1E8, a GSR+ (SR48-3-0), LogAndStream v1.01.010 |
  | 3 | A615, a Bridge Amplifier+ (SR49-3-1), v1.01.010 |
  | 4 | 67A0, an IMU (SR31-9-1), v1.01.010 |
  | 6 | B8B6, v1.01.010 |
  | 14 | 2A50, v1.01.010 |
  | 15 | 2C16, a Bridge Amplifier+ (SR8-4-0), v1.01.009 |

## `hil/base_hil.py`, four runs

`python hil/base_hil.py --command-port <channel B> --uart-port <channel D>` ran four times, about 106 s each. A fifth run, started between the second and third, was stopped seconds in, before it had routed a slot.

| Item | Result |
|---|---|
| `base.connect` | passed, 4 of 4: a Base15, firmware 0.1.0, 15 slots, with slots 1, 3, 4, 6, 14 and 15 holding a Shimmer |
| `base.active_slot` | passed, 4 of 4: no slot routed |
| `base.select` | passed in run 4: each of the six slots settled in 2.2 to 2.3 s, its Shimmer READY over the dock protocol, a battery of 4.15 to 4.19 V and a 384-byte configuration read, then released. **Failed in runs 1 to 3, on two units, not on the base.** B8B6 (slot 6) in runs 1 to 3 and 2A50 (slot 14) in runs 1 and 2 did not answer the dock: no reply to READ MAIN_PROCESSOR MAC within 500 ms. Each of those slot changes was taken; only the Shimmer was silent. B8B6 answered after it was power-cycled, and 2A50 after it was reseated, both by hand at about 14:31, while run 3 was under way. Every other slot passed in every run |
| `base.select_sd` | passed, 4 of 4: slot 1 with its SD card, settled in 7.8 to 7.9 s, then released |
| `base.resend` | passed, 16 of 16 (4 commands in each run). `SDQ$`, `SDP,01$` and `SDD$`, each first sent short its first byte, got `E`. `SDP$`, first sent short its `$`, got no answer within 1000 ms. Each was sent again 2000 ms later and taken on try 2 of 15 with a whole command's answer: slots 1, 3, 4, 6, 14 and 15 hold a Shimmer; slot 1 routed and settled 1500 ms, the Shimmer's UART its Shimmer's; slot 1 routed; then none |
| `base.release` | passed, 4 of 4: every slot released, and the base says none is routed |

**The base refused nothing else.** On the command port, each run's log has exactly four `DISCARDED` events, each `try 1 of 15`: the four cut tries. The other `DISCARDED` events in runs 1 to 3 are on the Shimmer's UART: the silent units' MAC reads, asked once more before the connect failed.

So the Base15 behaves as the bench Base6 did that afternoon: at the library's pace every whole command is taken on its first try, and a refused or unanswered first try is reported against 15 and sent again 2 s later. Its slot changes settle a little slower: 2.2 to 2.3 s, against the Base6's 1.9 s (7.8 to 7.9 s with the SD card, against 7.5 s).

Nothing was written to any unit and none was reset by these runs: the dock reads were READY, the version, the battery and the configuration. The base was left with no slot routed.

## Not run

| What | Why |
|---|---|
| A base refusing one command more than once in a row | not seen at the library's pace, on either base. Tries 3 to 15 are covered by the core's tests and the `smart_dock_*` traces ([run](2026-11-25-windows11-laptop-base-commands-15-tries.md)) |
| The other bindings' base links | only the Python binding has a base runner on Windows. The Web Serial runner (`hil-serial.mjs`) was not run |
