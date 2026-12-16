# The Web Serial runner's fixes on a Mac: the unit's name checked, the port count saved

- **When:** 2026-12-15
- **Commit:** `4061bebe` (`main`), with this PR's changes to `examples/capture/hil-serial.mjs`,
  its tests and the capture README uncommitted on top
- **Where:** macmini-m4, Darwin 25.6.0 (a Mac mini (Apple M4), macOS 26.6.2)
- **Toolchains:** Node v26.13.0; Chrome/159.0.8154.59
- **Unit:** Shimmer3R-EB67, Shimmer3R ECG/EMG/Resp (SR47-8-1), LogAndStream v1.01.031, on its USB-C
  port

| What | Result |
|---|---|
| `node --test examples/capture/hil-serial.test.mjs` | 10 of 10 passed, the new `--unit` test among them |
| `npm run typecheck`, `npm test` (in `bindings/typescript`) | typecheck clean; 639 of 639 passed |
| `hil-serial.mjs --transport usb --unit Shimmer3R-3B67` on EB67 | `usb.connect` **failed**, as intended: "--unit Shimmer3R-3B67 is not this unit: its MAC is E7E04EC1EB67, so its name ends EB67"; `usb.reads` and `usb.greyed_out` not covered |
| `hil-serial.mjs --transport usb --unit Shimmer3R-EB67` on EB67, 8 s later | `usb.connect`, `usb.reads` and `usb.greyed_out` passed (battery 3.74 V, 36 %, charging) |
| The saved port count, evaluated on the capture page in the bench Chrome that had allowed EB67's port, in REPL mode as the runner evaluates | the old expression, `navigator.serial.getPorts().then((p) => p.length)`, returned `{}`; the new one, `(await navigator.serial.getPorts()).length`, returned `1` |

**Not run:** `--allow` itself with the new expression, which needs a person at the chooser; the
expression was checked in the same Chrome and page instead. `--transport base`: no base on this Mac.

## What it means

- **Over USB, a run can no longer be credited to another unit.** A `--unit` name holding four hex
  digits that are not the end of the MAC fails `usb.connect`, so the run fails rather than passing
  under the wrong name, as the first USB run of the day did
  ([its record](2026-12-15-macmini-m4-hil-web-usb.md)).
- **The count `--allow` saves and prints is a number again.** In REPL mode, an expression that is a
  promise comes back as the promise object, which serializes as `{}`. Nothing read the count back,
  so no run was affected.
