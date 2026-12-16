"""What the package ships, beyond its code: the licence a wheel carries and the page PyPI shows."""

from __future__ import annotations

import re
from pathlib import Path

PACKAGE = Path(__file__).resolve().parent.parent
REPOSITORY = PACKAGE.parent.parent


def text(path: Path) -> str:
    return path.read_text(encoding="utf-8").replace("\r\n", "\n")


def test_the_wheel_carries_the_repositorys_own_licence():
    # The licence's condition 2: a binary redistribution reproduces it. A wheel can take only a
    # file inside this folder (pyproject.toml's license-files), so this folder keeps a copy.
    assert text(PACKAGE / "LICENSE") == text(REPOSITORY / "LICENSE"), (
        "bindings/python/LICENSE differs from the repository's LICENSE: copy it again"
    )


def test_the_pypi_page_links_only_to_absolute_addresses():
    # PyPI shows PYPI.md away from the repository, so a relative link there leads nowhere.
    links = re.findall(r"\]\(([^)]+)\)", text(PACKAGE / "PYPI.md"))
    relative = [link for link in links if not link.startswith(("https://", "#"))]
    assert not relative, f"PYPI.md links to relative addresses: {relative}"
