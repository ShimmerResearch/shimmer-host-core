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


def version_in(path: Path) -> str:
    """The first `version = "..."` line: the [package] or [project] table's, at the top."""
    found = re.search(r'^version = "([^"]+)"$', text(path), re.MULTILINE)
    assert found, f"{path} names no version"
    return found.group(1)


def test_the_package_version_is_the_cores():
    # One version line (docs/RELEASING.md): the release workflow refuses a tag whose version is
    # not both of these, so they are kept the same here, before anything is tagged.
    assert version_in(PACKAGE / "pyproject.toml") == version_in(REPOSITORY / "Cargo.toml"), (
        "bindings/python/pyproject.toml's version differs from Cargo.toml's"
    )


def test_the_release_workflow_builds_only_targets_build_wheel_knows():
    import importlib.util

    spec = importlib.util.spec_from_file_location("build_wheel", PACKAGE / "build_wheel.py")
    build_wheel = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(build_wheel)
    workflow = text(REPOSITORY / ".github" / "workflows" / "release-python.yml")
    targets = re.findall(r"target: ([a-z0-9_-]+)", workflow)
    assert targets, "release-python.yml builds no target"
    unknown = [t for t in targets if t not in build_wheel.TARGETS]
    assert not unknown, f"release-python.yml builds targets build_wheel.py does not know: {unknown}"
    # One wheel per platform tag: two targets with the same tag would make two wheels of one name.
    tags = [build_wheel.TARGETS[t][1] for t in targets]
    assert len(set(tags)) == len(tags), f"release-python.yml builds a platform twice: {tags}"
