"""Which shimmer-logandstream library this package loads, and from where:
``python -m shimmer_logandstream``. Exits non-zero if the library cannot be loaded or used."""

import platform

from . import LogAndStreamProtocol, _native, library_version

print(f"platform: {platform.system()} {platform.machine()}, Python {platform.python_version()}")
print(f"library: shimmer-logandstream {library_version()}, ABI {_native.ABI_VERSION}, from {_native.lib().path}")
with LogAndStreamProtocol() as p:
    p.connect()
    print(f"a protocol connects: {p.state.name}")
