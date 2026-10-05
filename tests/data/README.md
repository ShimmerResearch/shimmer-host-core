# Test data: recordings and the Java driver's output

The Java driver in [Shimmer-Java-Android-API](https://github.com/ShimmerResearch/Shimmer-Java-Android-API)
is the reference. Everything here was recorded from real devices or produced by that driver, and
the tests require this core to reproduce the driver's results exactly, to the last bit.

| File | What it is | Produced by |
|---|---|---|
| `shimmer3r_2f31_handshake_stream10s.bytes.log` | Every BLE write and notification of a session with a Shimmer3R (LogAndStream v1.1.16): handshake, then 10 s of streaming at 51.2 Hz | Recorded from Shimmer3R-2F31 |
| `shimmer3_3e36_handshake_stream10s.bytes.log` | The same for a Shimmer3 (RN4678, LogAndStream v1.1.3), whose stream has gaps | Recorded from Shimmer3-3E36 |
| `java_shimmer3r_session.csv`, `java_shimmer3_session.csv` | Every channel, raw and calibrated, of every sample the Java state machine decodes when replayed against each recording | `API_00030_PythonReferenceTest` (there `java_reference.csv` and `java_reference_shimmer3.csv`) |
| `java_shimmer3r_calibration_dump.txt` | A crafted Shimmer3R calibration dump (real offsets, uneven sensitivities, off-diagonal alignment, a duplicate, an all-0xFF and an unknown record) and the decoder's output for synthetic packets | `API_00030_PythonReferenceTest` (there `java_calibration_reference.txt`) |
| `java_shimmer3_*.txt` | Four Shimmer3 cases the recordings never exercise: each sensor generation at its defaults and with a calibration dump, with temperature and pressure in the packet | `API_00031_Shimmer3DecodeReferenceTest` |

The Java tests live in `ShimmerDriverPC/src/test/java/com/shimmerresearch/protocol/` and write their
current output under `ShimmerDriverPC/build/`. When the Java decoder changes, rerun them and copy
the new files here. These copies were taken from branch `DEV-1134_shimmer3r_protocol_state_machine`
at commit `a109401b`.

The recordings are text: one line per write (TX) or notification (RX), with its time.
