"""Builds the package's wheel for one platform, with a platform tag PyPI takes, and checks it.

    python build_wheel.py                                  this machine, from target/release
    python build_wheel.py --target aarch64-unknown-linux-gnu

With --target it builds the library for that Rust target first, then tags the wheel for it:

    x86_64-pc-windows-msvc, x86_64-pc-windows-gnu   win_amd64
    aarch64-pc-windows-msvc                         win_arm64
    x86_64-apple-darwin                             macosx_10_12_x86_64   (on a Mac)
    aarch64-apple-darwin                            macosx_11_0_arm64     (on a Mac)
    x86_64-unknown-linux-gnu                        manylinux_2_17_x86_64
    aarch64-unknown-linux-gnu                       manylinux_2_17_aarch64

A Linux library is built against glibc 2.17 with cargo-zigbuild, from any OS. A macOS library is
built for the oldest macOS the tag names. Without --target the wheel takes this machine's tag, as
CI's wheel does; PyPI refuses that tag on Linux (``linux_*``).

The checks: the tag, one library and the right one, the licence, and ``twine check --strict``
(the metadata, and that PyPI can show PYPI.md). Needs twine, and for a Linux target ziglang and
cargo-zigbuild (``pip install twine ziglang cargo-zigbuild``) and the target's standard library
(``rustup target add <target>``).
"""

from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

PACKAGE = Path(__file__).resolve().parent
ROOT = PACKAGE.parent.parent
LIB_DIR = PACKAGE / "src" / "shimmer_host_core" / "lib"
LICENSE_EXPRESSION = "LicenseRef-Shimmer-Hardware"

WINDOWS, LINUX, MACOS = "shimmer_host_core.dll", "libshimmer_host_core.so", "libshimmer_host_core.dylib"

# Rust target: (the library's file, the wheel's platform tag).
TARGETS = {
    "x86_64-pc-windows-msvc": (WINDOWS, "win_amd64"),
    "x86_64-pc-windows-gnu": (WINDOWS, "win_amd64"),
    "aarch64-pc-windows-msvc": (WINDOWS, "win_arm64"),
    "x86_64-apple-darwin": (MACOS, "macosx_10_12_x86_64"),
    "aarch64-apple-darwin": (MACOS, "macosx_11_0_arm64"),
    "x86_64-unknown-linux-gnu": (LINUX, "manylinux_2_17_x86_64"),
    "aarch64-unknown-linux-gnu": (LINUX, "manylinux_2_17_aarch64"),
}


class BuildError(Exception):
    pass


def this_machines_library() -> str:
    if sys.platform == "win32":
        return WINDOWS
    return MACOS if sys.platform == "darwin" else LINUX


def build_library(target: str, toolchain: str | None) -> Path:
    """Builds the library for ``target`` with cargo, and returns its path."""
    library, platform = TARGETS[target]
    cargo = ["cargo"] + ([f"+{toolchain}"] if toolchain else [])
    env = dict(os.environ)
    if platform.startswith("manylinux_"):
        glibc = ".".join(platform.split("_")[1:3])
        command = cargo + ["zigbuild", "--release", "--lib", "--target", f"{target}.{glibc}"]
    else:
        if platform.startswith("macosx_"):
            env["MACOSX_DEPLOYMENT_TARGET"] = ".".join(platform.split("_")[1:3])
        command = cargo + ["build", "--release", "--lib", "--target", target]
    print("+", " ".join(command), flush=True)
    if subprocess.run(command, cwd=ROOT, env=env).returncode != 0:
        raise BuildError(f"cargo failed for {target}")
    return ROOT / "target" / target / "release" / library


def build_wheel(library: Path, platform: str | None, out: Path) -> Path:
    """Puts ``library`` in the package, alone, and builds the wheel into ``out``."""
    if not library.is_file():
        raise BuildError(f"no library at {library}: build it first (cargo build --release)")
    # Start clean: a library left in lib/, or in setuptools' build/ from an earlier wheel, would
    # go into this one too.
    shutil.rmtree(LIB_DIR, ignore_errors=True)
    shutil.rmtree(PACKAGE / "build", ignore_errors=True)
    LIB_DIR.mkdir(parents=True)
    shutil.copy2(library, LIB_DIR / library.name)

    env = dict(os.environ)
    env.pop("SHIMMER_WHEEL_PLATFORM", None)
    if platform:
        env["SHIMMER_WHEEL_PLATFORM"] = platform
    out.mkdir(parents=True, exist_ok=True)
    command = [sys.executable, "-m", "pip", "wheel", ".", "-w", str(out), "--no-deps"]
    print("+", " ".join(command), f"(SHIMMER_WHEEL_PLATFORM={platform or 'this machine'})", flush=True)
    if subprocess.run(command, cwd=PACKAGE, env=env).returncode != 0:
        raise BuildError("pip wheel failed")
    # The wheel just written, among any other platforms' wheels already in ``out``.
    wheels = sorted(out.glob("shimmer_host_core-*.whl"), key=lambda p: p.stat().st_mtime)
    if not wheels:
        raise BuildError(f"pip wheel made no wheel in {out}")
    return wheels[-1]


def highest_glibc(data: bytes) -> tuple[int, ...]:
    """The newest glibc symbol version a Linux library asks for."""
    found = {tuple(int(n) for n in m.groups() if n) for m in re.finditer(rb"GLIBC_(\d+)\.(\d+)(?:\.(\d+))?", data)}
    return max(found, default=(0,))


def check(wheel: Path, library_name: str, platform: str | None) -> list[str]:
    """What is wrong with the wheel; empty if nothing."""
    problems = []
    if platform and not wheel.name.endswith(f"-py3-none-{platform}.whl"):
        problems.append(f"{wheel.name} is not tagged py3-none-{platform}")
    with zipfile.ZipFile(wheel) as z:
        names = z.namelist()
        libraries = [n for n in names if n.startswith("shimmer_host_core/lib/")]
        if libraries != [f"shimmer_host_core/lib/{library_name}"]:
            problems.append(f"the wheel's libraries are {libraries}, not just {library_name}")
        if not any(re.fullmatch(r"[^/]+\.dist-info/licenses/LICENSE", n) for n in names):
            problems.append("the wheel carries no LICENSE")
        metadata = next((n for n in names if n.endswith(".dist-info/METADATA")), None)
        if metadata is None or f"License-Expression: {LICENSE_EXPRESSION}" not in z.read(metadata).decode():
            problems.append(f"the wheel's metadata has no License-Expression: {LICENSE_EXPRESSION}")
        if platform and platform.startswith("manylinux_") and libraries:
            needs = highest_glibc(z.read(libraries[0]))
            allowed = tuple(int(n) for n in platform.split("_")[1:3])
            if needs > allowed:
                problems.append(
                    f"the library needs glibc {'.'.join(map(str, needs))}, newer than the tag's {'.'.join(map(str, allowed))}"
                )
    twine = subprocess.run([sys.executable, "-m", "twine", "check", "--strict", str(wheel)])
    if twine.returncode != 0:
        problems.append("twine check --strict failed (is twine installed?)")
    return problems


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--target", choices=sorted(TARGETS), help="build the library for this Rust target first")
    parser.add_argument("--toolchain", help="the rustup toolchain to build with, e.g. 1.99.0-x86_64-pc-windows-gnu")
    parser.add_argument("--library", type=Path, help="without --target: the library to put in the wheel")
    parser.add_argument("--out", type=Path, default=PACKAGE / "dist", help="where the wheel goes (dist/)")
    args = parser.parse_args(argv)
    try:
        if args.target:
            library_name, platform = TARGETS[args.target]
            library = build_library(args.target, args.toolchain)
        else:
            library_name, platform = this_machines_library(), None
            library = args.library or ROOT / "target" / "release" / library_name
        wheel = build_wheel(library, platform, args.out)
        problems = check(wheel, library_name, platform)
    except BuildError as e:
        print(f"build_wheel: {e}", file=sys.stderr)
        return 1
    for p in problems:
        print(f"build_wheel: {wheel.name}: {p}", file=sys.stderr)
    if not problems:
        print(f"build_wheel: {wheel} passed its checks")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
