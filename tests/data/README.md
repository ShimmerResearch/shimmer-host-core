# Test data: recordings and the Java driver's output

The Java driver in [Shimmer-Java-Android-API](https://github.com/ShimmerResearch/Shimmer-Java-Android-API)
is the reference. Everything here was recorded from real devices or produced by that driver, and
the tests require this core to reproduce the driver's results exactly, to the last bit.

| File | What it is | Produced by |
|---|---|---|
| `shimmer3r_2f31_handshake_stream10s.bytes.log` | Every BLE write and notification of a session with a Shimmer3R (LogAndStream v1.01.016): handshake, then 10 s of streaming at 51.2 Hz | Recorded from Shimmer3R-2F31 |
| `shimmer3_3e36_handshake_stream10s.bytes.log` | The same for a Shimmer3 (RN4678, LogAndStream v1.01.003), whose stream has gaps | Recorded from Shimmer3-3E36 |
| `java_shimmer3r_session.csv`, `java_shimmer3_session.csv` | Every channel, raw and calibrated, of every sample the Java driver's decoder produces when each recording is replayed | `API_00030_PythonReferenceTest` (there `java_reference.csv` and `java_reference_shimmer3.csv`) |
| `java_shimmer3r_calibration_dump.txt` | A crafted Shimmer3R calibration dump (real offsets, uneven sensitivities, off-diagonal alignment, a duplicate, an all-0xFF and an unknown record) and the decoder's output for synthetic packets | `API_00030_PythonReferenceTest` (there `java_calibration_reference.txt`) |
| `java_shimmer3_*.txt` | Four Shimmer3 cases the recordings never exercise: each sensor generation at its defaults and with a calibration dump, with temperature and pressure in the packet | `API_00031_Shimmer3DecodeReferenceTest` |

These copies were taken from branch `DEV-1134_shimmer3r_protocol_state_machine` at commit
`a109401b`. The Java tests that wrote them replayed each recording through the Java state machine
written for DEV-1134 on a simulated clock, which made even the PC-timestamp channels repeatable,
and decoded every packet with the driver's own `buildMsg`. They were removed with that state
machine, and are still at that commit. New references, for channels these files do not cover,
need an exporter that replays a recording through the driver (`ShimmerBluetooth`) itself.

The recordings are text: one line per write (TX) or notification (RX), with its time.
