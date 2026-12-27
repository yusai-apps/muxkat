"""Collects the license texts of every crate that ends up in the Muxkat binaries into one file.

Usage: python scripts/third-party-licenses.py OUTPUT
"""

import json
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TARGETS = ["x86_64-pc-windows-msvc", "aarch64-apple-darwin"]
LICENSE_FILE = re.compile(r"^(licen[sc]e|copying|copyright|notice|unlicense)", re.IGNORECASE)

APACHE_TEXT = ROOT / "vendor/gpui/LICENSE-APACHE"
MIT_TEXT = """Copyright (c) {holder}

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute,
sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT
OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""


def shipped_packages(target):
    command = ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target]
    result = subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE)
    metadata = json.loads(result.stdout)
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    pending, shipped = [metadata["resolve"]["root"]], set()
    while pending:
        package = pending.pop()
        if package in shipped:
            continue
        shipped.add(package)
        for dependency in nodes[package]["deps"]:
            if any(kind["kind"] is None for kind in dependency["dep_kinds"]):
                pending.append(dependency["pkg"])
    members = set(metadata["workspace_members"])
    return [p for p in metadata["packages"] if p["id"] in shipped - members]


def license_texts(package):
    folder = Path(package["manifest_path"]).parent
    files = [p for p in sorted(folder.iterdir()) if p.is_file() and LICENSE_FILE.match(p.name)]
    if package["license_file"]:
        files.append(folder / package["license_file"])
    if files:
        return [f.read_text(encoding="utf-8", errors="replace").strip() for f in dict.fromkeys(files)]
    # Some crates are published without their license file, so the text comes from the declared license.
    if "Apache-2.0" in package["license"]:
        return [APACHE_TEXT.read_text(encoding="utf-8").strip()]
    if "MIT" in package["license"]:
        return [MIT_TEXT.format(holder=", ".join(package["authors"]) or f"the {package['name']} authors")]
    sys.exit(f"{package['name']} has no license file. Add the text of {package['license']} to this script.")


def main(output):
    packages = {(p["name"], p["version"]): p for t in TARGETS for p in shipped_packages(t)}
    undeclared = [name for (name, _), p in packages.items() if not (p["license"] or p["license_file"])]
    if undeclared:
        sys.exit(f"No license declared by: {', '.join(undeclared)}. Check these crates by hand.")

    crates_by_text = defaultdict(list)
    lines = ["Muxkat includes the following third-party software.", ""]
    for (name, version), package in sorted(packages.items()):
        title = f"{name} {version}"
        details = [title, package["license"], package["repository"], ", ".join(package["authors"])]
        lines.append(" | ".join(filter(None, details)))
        for text in license_texts(package):
            crates_by_text[text].append(title)
    for text, crates in crates_by_text.items():
        lines += ["", "=" * 80, ", ".join(crates), "=" * 80, "", text]
    Path(output).write_text("\n".join(lines) + "\n", encoding="utf-8")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
