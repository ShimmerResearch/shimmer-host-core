## A multi-slot base (Base6, Base15)

`hil/base_hil.py` tests the Python binding's base link (`bindings/HOST.md`, the base's link): its
`SmartDockProtocol` on the base's command port, and a `DockProtocol` on the Shimmer's UART for each
slot the base selects. It is its own program, not a pytest test, and writes nothing to the base or
to a Shimmer.

```
python hil/base_hil.py --command-port COM5 --uart-port COM7     # Windows: channels B and D
python hil/base_hil.py --command-port /dev/cu.usbserial-XXXXB --uart-port /dev/cu.usbserial-XXXXD
python hil/base_hil.py --command-port COM5 --uart-port COM7 --checkout <another checkout>
```

It needs `pyserial`, the library built (`cargo build --release`, or `SHIMMER_LOGANDSTREAM_LIBRARY`
naming it), a base on USB, and a Shimmer docked in at least one slot for the select items. Close
Consensys, or anything else holding the base's ports, first. It prints PASS, FAIL or NOT_COVERED per
item, writes `hil/out/<time>-base/report.json` in this suite's format, with the base's version and
occupancy under `base` and each docked Shimmer under `units`, and `logs/base.log`. It exits non-zero
if an item failed.

| Item | What it does | Fails when |
|---|---|---|
| `base.connect` | Opens the command port and connects: the base's version (`SDV$`), then its occupancy (`SDQ$`) | Not READY within 5 s (nothing answers `SDV$` in 1 s, or an answer that is not a base's); no version; a slot count other than 6 or 15; no occupancy of every slot |
| `base.active_slot` | Reads the slot routed to the Shimmer's UART (`SDP$`) | The request does not complete, or completes with no slot reported |
| `base.select` | For each slot holding a Shimmer: selects it without its SD card (`SDP,NN$`) and lets it settle (1.5 s); connects its Shimmer over the dock protocol on the Shimmer's UART; reads its battery and its configuration; then releases every slot (`SDD$`). One run per slot, the unit resting 8 s (`--settle`) between slots | The select does not complete or routes another slot; the Shimmer is not READY over the dock protocol; no battery, or one outside 3.0-4.5 V; the configuration read does not complete; the release does not complete or leaves a slot routed |
| `base.select_sd` | The first held slot with its SD card (`SDC,NN$`), settled (6 s); its Shimmer connected over the dock protocol; released. The card shows up on the host as a USB drive while selected; nothing reads it | As `base.select`'s select, connect and release |
| `base.release` | Releases every slot (`SDD$`), then reads the routed slot | Either does not complete; a slot is still routed |

A base that does not connect leaves the other items `not_covered`. With no slot holding a Shimmer,
`base.select` and `base.select_sd` are `not_covered`. A slot whose Shimmer fails is released all the
same, so the next slot starts clean. `--write` is accepted for the opt-in write items to come; none
exists yet, and it reports `base.config_write` as `not_covered`.

**Finding channels B and D.** A base is an FTDI FT4232H (USB 0403:6011): one cable, four serial
ports, channels A to D. The command port is channel **B** and the Shimmer's UART channel **D**;
A and C are the bootloaders and are never opened.

- **Windows:** the four ports are four COM ports. In Device Manager, a port's *Details* tab,
  *Hardware Ids*, holds `MI_01` for channel B and `MI_03` for channel D (`MI_00` A, `MI_02` C). Or,
  in Python: `python -c "from serial.tools import list_ports; [print(p.device, p.hwid) for p in list_ports.comports() if 'VID:PID=0403:6011' in p.hwid]"`,
  whose `LOCATION` ends in `x.1` for B and `x.3` for D. They are usually consecutive, B the second of
  the four and D the fourth.
- **macOS:** `ls /dev/cu.usbserial-*` lists four ports sharing a serial number, ending `A` to
  `D`: B is the one ending `B`, D the one ending `D`.
- **Linux:** four `/dev/ttyUSB*` ports; `udevadm info /dev/ttyUSBn | grep ID_USB_INTERFACE_NUM` gives
  `01` for B and `03` for D.

A port given as the command port that is not one fails `base.connect` at once: nothing answers
`SDV$`.

**Offline.** `hil/test_base_offline.py` runs every item against a scripted base and the dock traces'
Shimmer (`conformance/traces/dock_capture_view.trace`), and `base.connect` against the recorded
Base6 and Base15, opening no port: `python -m pytest hil/test_base_offline.py`.

**Later:**
- Opt-in write items behind `--write`: a configuration write over the dock, read back over a fresh
  select of the same slot, then restored.
- The SD card's drive while `base.select_sd` holds it: seen by the host, and a file read.
- Finding channels B and D by the ports' USB interface, so only the base need be named.
- A Shimmer's battery while it charges in the base, against its charger status.
