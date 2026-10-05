# shimmer-protocol-core for Python

The Shimmer LogAndStream protocol (Shimmer3 from LogAndStream v1.1.3, and Shimmer3R) and the device
model behind it, from the protocol core: the same implementation as every other language, loaded
with `ctypes` through its C ABI (`include/shimmer_protocol.h`). No dependencies; Python 3.9 on.

```python
from shimmer_protocol_core import EventType, LogAndStreamProtocolCore

with LogAndStreamProtocolCore() as p:
    out = p.connect()                    # once the link is open
    out = p.receive(notification)        # every chunk of bytes from the device, in order
    if p.next_deadline is not None and monotonic_ms() >= p.next_deadline:
        out = p.tick()
    for w in out.writes:                 # send each to the device, in order
        ...
    for e in out.events:                 # then deliver the events
        if e.type is EventType.SAMPLE:
            ax = e.values[p.channel_index("Accel_LN_X")]
```

Every call takes the time on two clocks, `monotonic_ms` (timeouts) and `wall_ms` (the device's
clock, the samples' PC timestamps), and both default to now. A protocol serves one link and is not
thread-safe; in asyncio, call it from the event loop.

The transport is the host's. `examples/stream_ble.py` is a whole host over bleak (Windows, macOS,
Linux):

```
pip install bleak
python examples/stream_ble.py Shimmer3R-2F31 10
```

## Develop and test

The package looks for the core's library in `SHIMMER_PROTOCOL_LIBRARY` (the file or its
directory), then inside the package (`lib/`, where a wheel carries it), then in this checkout's
`target/release`.

```
cargo build --release                  # at the repository root
cd bindings/python
python -m pip install pytest
python -m pytest                       # every conformance trace, and the API
```

A wheel is one platform's: copy that platform's library into `src/shimmer_protocol_core/lib/`, then
`python -m pip wheel . -w dist --no-deps` (tagged `py3-none-<platform>`). CI builds one per OS and
loads each from a clean environment (`python -m shimmer_protocol_core` prints which library it
loaded).
