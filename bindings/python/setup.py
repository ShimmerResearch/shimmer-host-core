"""The wheel carries a native library, so it is tagged for one platform (py3-none-<platform>)
rather than as pure Python. Everything else is in pyproject.toml."""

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
        # Any Python 3, no Python ABI (ctypes), this platform.
        _, _, platform = super().get_tag()
        return "py3", "none", platform


setup(distclass=PlatformDistribution, cmdclass={"bdist_wheel": PlatformWheel})
