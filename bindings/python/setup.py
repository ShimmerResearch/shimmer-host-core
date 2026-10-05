"""The wheel carries a native library, so it is tagged for one platform (py3-none-<platform>)
rather than as pure Python. Everything else is in pyproject.toml."""

from platform import machine

from setuptools import setup
from setuptools.dist import Distribution

try:
    from setuptools.command.bdist_wheel import bdist_wheel
except ImportError:  # setuptools before 70.1
    from wheel.bdist_wheel import bdist_wheel


class PlatformDistribution(Distribution):
    """Platform-specific, though it compiles nothing: the library is built by cargo."""

    def has_ext_modules(self):
        return True


class PlatformWheel(bdist_wheel):
    def get_tag(self):
        # Any Python 3, no Python ABI (ctypes), this platform. A universal2 Python (macOS) would
        # tag the wheel universal2, but the library is built for one architecture: this one's.
        _, _, platform = super().get_tag()
        if platform.endswith("_universal2"):
            platform = platform[: -len("universal2")] + machine()
        return "py3", "none", platform


setup(distclass=PlatformDistribution, cmdclass={"bdist_wheel": PlatformWheel})
