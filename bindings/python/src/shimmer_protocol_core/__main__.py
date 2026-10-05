"""Which protocol core this package loads, and from where: ``python -m shimmer_protocol_core``.
Exits non-zero if the library cannot be loaded or used."""

import platform

from . import LogAndStreamProtocolCore, _native, core_version

print(f"platform: {platform.system()} {platform.machine()}, Python {platform.python_version()}")
print(f"core: {core_version()}, ABI {_native.ABI_VERSION}, from {_native.lib().path}")
with LogAndStreamProtocolCore() as p:
    p.connect()
    print(f"a protocol connects: {p.state.name}")
