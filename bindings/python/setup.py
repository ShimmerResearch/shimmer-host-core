"""The wheel carries a native library, so it is tagged for one platform (py3-none-<platform>)
rather than as pure Python. Everything else is in pyproject.toml.

The platform is this machine's, unless SHIMMER_WHEEL_PLATFORM names another. build_wheel.py sets
it, for the tags PyPI takes: a Linux wheel must say which manylinux it meets (PyPI refuses
``linux_*``), a macOS wheel the oldest macOS its library was built for, and a library built for
another machine (a cross build) that machine's tag."""

import os
import re
from platform import machine

from setuptools import setup
from setuptools.command.bdist_wheel import bdist_wheel
from setuptools.dist import Distribution

PLATFORM_ENV = "SHIMMER_WHEEL_PLATFORM"


class PlatformDistribution(Distribution):
    """Platform-specific, though it compiles nothing: the library is built by cargo."""

    def has_ext_modules(self):
        return True


class PlatformWheel(bdist_wheel):
    def get_tag(self):
        # Any Python 3, no Python ABI (ctypes), one platform.
        _, _, platform = super().get_tag()
        named = os.environ.get(PLATFORM_ENV)
        if named:
            if not re.fullmatch(r"[a-z0-9_]+", named):
                raise ValueError(f"{PLATFORM_ENV}={named!r} is not a wheel platform tag")
            return "py3", "none", named
        # A universal2 Python (macOS) would tag the wheel universal2, but the library is built for
        # one architecture: this one's.
        if platform.endswith("_universal2"):
            platform = platform[: -len("universal2")] + machine()
        return "py3", "none", platform


setup(distclass=PlatformDistribution, cmdclass={"bdist_wheel": PlatformWheel})
