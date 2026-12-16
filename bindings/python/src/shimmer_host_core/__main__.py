"""Which shimmer-host-core library this package loads, and from where:
``python -m shimmer_host_core``. Exits non-zero if the library cannot be loaded or used."""

import platform

from . import _native, library_version
from .logandstream import LogAndStreamProtocol

print(f"platform: {platform.system()} {platform.machine()}, Python {platform.python_version()}")
print(f"library: shimmer-host-core {library_version()}, ABI {_native.ABI_VERSION}, from {_native.lib().path}")
with LogAndStreamProtocol() as p:
    p.connect()
    print(f"a protocol connects: {p.state.name}")
