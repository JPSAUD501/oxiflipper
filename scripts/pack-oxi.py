#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Builds oxi for one kind of computer, and packs it as a person downloads it.

    scripts/pack-oxi.py x86_64-unknown-linux-musl
    scripts/pack-oxi.py x86_64-pc-windows-msvc --tag v0.1.0

The archive has the program, its license and those of all that is inside of it. It goes to `target/oxi-release`, and its
path is the last line of the output. Nothing is published.
"""

import argparse
import gzip
import io
import json
import pathlib
import subprocess
import sys
import tarfile
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
PACKAGE = "oxiflipper-oxi"
LICENSES = ("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")

# The targets, and what a person calls that computer.
TARGETS = {
    "x86_64-unknown-linux-musl": "linux-x86_64",
    "aarch64-unknown-linux-musl": "linux-arm64",
    "x86_64-apple-darwin": "macos-intel",
    "aarch64-apple-darwin": "macos-apple",
    "x86_64-pc-windows-msvc": "windows-x86_64",
}


def packages_inside(target):
    """Every package that is part of the program on this target, and not only of its tests or of what builds it."""
    command = ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target]
    said = json.loads(subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE).stdout)
    packages = {package["id"]: package for package in said["packages"]}
    nodes = {node["id"]: node for node in said["resolve"]["nodes"]}
    todo = [number for number, package in packages.items() if package["name"] == PACKAGE]
    inside = set()
    while todo:
        number = todo.pop()
        if number in inside:
            continue
        inside.add(number)
        for dependency in nodes[number]["deps"]:
            if any(kind["kind"] is None for kind in dependency["dep_kinds"]):
                todo.append(dependency["pkg"])
    return [packages[number] for number in inside]


def licenses(packages):
    """What the others ask to be told with their work."""
    text = ["oxi is free software under the GNU GPL, version 3. These parts of it are the work of others.\n"]
    told = {}
    for package in sorted(packages, key=lambda package: (package["name"], package["version"])):
        if package["source"] is None:
            continue
        text.append("=" * 80)
        name = f"{package['name']} {package['version']}"
        text.append(f"{name}: {package['license'] or 'see below'}")
        text.append(f"{package['repository'] or ''}\n")
        folder = pathlib.Path(package["manifest_path"]).parent
        for file in sorted(folder.iterdir()):
            if file.is_file() and file.name.upper().startswith(LICENSES):
                content = file.read_text(encoding="utf-8", errors="replace")
                first = told.setdefault(content, name)
                text.append(content if first == name else f"{file.name}: the same text as for {first}.\n")
    return "\n".join(text)


def pack(files, folder, archive):
    """The same content gives the same bytes: no time, and no name of who built it."""
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive, "w") as whole:
            for name, content in files.items():
                whole.writestr(zipfile.ZipInfo(f"{folder}/{name}"), content, zipfile.ZIP_DEFLATED)
        return
    with open(archive, "wb") as raw, gzip.GzipFile("", "wb", mtime=0, fileobj=raw) as packed:
        with tarfile.open(fileobj=packed, mode="w") as whole:
            for name, content in files.items():
                entry = tarfile.TarInfo(f"{folder}/{name}")
                entry.size = len(content)
                entry.mode = 0o755 if name == "oxi" else 0o644
                whole.addfile(entry, io.BytesIO(content))


def main():
    arguments = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    arguments.add_argument("target", choices=TARGETS)
    arguments.add_argument("--tag", help="the tag of the release, which has to name the version of oxi and of the firmware")
    given = arguments.parse_args()

    packages = packages_inside(given.target)
    version = next(package["version"] for package in packages if package["name"] == PACKAGE)
    if given.tag is not None and given.tag != f"v{version}":
        sys.exit(f"The tag is {given.tag}, and Cargo.toml says that this is {version}. The tag has to be v{version}.")

    build = ["cargo", "build", "--locked", "--profile", "oxi", "--package", PACKAGE, "--target", given.target]
    subprocess.run(build, cwd=ROOT, check=True)

    is_windows = "windows" in given.target
    program = "oxi.exe" if is_windows else "oxi"
    folder = f"oxi-{version}-{TARGETS[given.target]}"
    files = {
        program: (ROOT / "target" / given.target / "oxi" / program).read_bytes(),
        "LICENSE": (ROOT / "LICENSE").read_bytes(),
        "LICENSES-OF-OTHERS.txt": licenses(packages).encode(),
    }
    archive = ROOT / "target" / "oxi-release" / f"{folder}{'.zip' if is_windows else '.tar.gz'}"
    archive.parent.mkdir(parents=True, exist_ok=True)
    pack(files, folder, archive)
    print(archive)


main()
