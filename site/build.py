"""Build the project site into site/_build.

The site is a Zensical project, site/zensical.toml with its pages in site/docs.
The build copies the chapters of chronoloom/guide into site/docs/guide, without
the lines rustdoc hides, passes the version of the chronoloom crate to the
templates as extra.version, runs Zensical, then puts the chronoloom API
documentation built by rustdoc under rust/. Run from the repository root, in
the uv project of site/:

    uv run --project site python site/build.py
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "site"
BUILD = SITE / "_build"
CONFIGURATION = SITE / "zensical.toml"
# The tracked configuration with extra.version added; removed after the build.
GENERATED_CONFIGURATION = SITE / "zensical.generated.toml"
GUIDE_SOURCE = ROOT / "chronoloom" / "guide"
GUIDE = SITE / "docs" / "guide"
MANIFEST = ROOT / "chronoloom" / "Cargo.toml"

# The opening or closing line of a fenced code block: its indentation, its
# fence (three or more backticks or tildes) and its info string.
FENCE = re.compile(r"^(?P<indent>\s*)(?P<fence>`{3,}|~{3,})\s*(?P<info>.*?)\s*$")

REDIRECT = """<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta http-equiv="refresh" content="0; url=chronoloom/index.html">
<title>chronoloom API documentation</title>
</head>
<body>
<p><a href="chronoloom/index.html">chronoloom API documentation</a></p>
</body>
</html>
"""


class BuildError(Exception):
    """A step of the build failed; the message says which and why."""


def crate_version() -> str:
    """The `version` of the chronoloom crate, read from its Cargo.toml."""
    with MANIFEST.open("rb") as manifest:
        version = tomllib.load(manifest).get("package", {}).get("version")
    if not isinstance(version, str):
        raise BuildError(f"{MANIFEST} has no [package] version")
    return version


def is_rust(info: str) -> bool:
    """Whether a fence's info string marks Rust: `rust`, or `rust,` and options."""
    language = info.split(maxsplit=1)[0] if info else ""
    return language == "rust" or language.startswith("rust,")


def is_hidden(line: str) -> bool:
    """Whether rustdoc hides this line of a Rust block: `#` alone or `# ` first.

    `#[` and `#!` start attributes, which rustdoc shows.
    """
    content = line.strip()
    return content == "#" or content.startswith("# ")


def strip_hidden_lines(text: str) -> str:
    """`text` with the hidden lines of its Rust blocks dropped.

    Every Rust block's opening fence is written as `rust`, without the options
    rustdoc reads (`ignore`, `no_run`...), which the site does not know.
    """
    lines = []
    # The fence of the open block, and whether that block is Rust.
    opening: str | None = None
    rust = False
    for line in text.splitlines(keepends=True):
        match = FENCE.match(line)
        if opening is None:
            if match is not None:
                opening = match["fence"]
                rust = is_rust(match["info"])
                if rust:
                    ending = line[len(line.rstrip("\r\n")) :]
                    lines.append(f"{match['indent']}{opening}rust{ending}")
                    continue
        elif (
            match is not None
            and not match["info"]
            and match["fence"][0] == opening[0]
            and len(match["fence"]) >= len(opening)
        ):
            opening = None
            rust = False
        elif rust and is_hidden(line):
            continue
        lines.append(line)
    return "".join(lines)


def prepare_guide() -> None:
    """Copy the guide's chapters into site/docs/guide, hidden lines dropped.

    The folder is generated: cleared first. A missing or empty
    chronoloom/guide gives an empty guide, not an error.
    """
    if GUIDE.exists():
        shutil.rmtree(GUIDE)
    chapters = sorted(GUIDE_SOURCE.glob("*.md")) if GUIDE_SOURCE.is_dir() else []
    if not chapters:
        return
    GUIDE.mkdir(parents=True)
    for chapter in chapters:
        text = chapter.read_text(encoding="utf-8")
        (GUIDE / chapter.name).write_text(strip_hidden_lines(text), encoding="utf-8")


def write_configuration() -> None:
    """Write the tracked configuration with the crate version as extra.version."""
    text = CONFIGURATION.read_text(encoding="utf-8")
    if "extra" in tomllib.loads(text).get("project", {}):
        message = f"{CONFIGURATION} sets [project.extra], which the build writes"
        raise BuildError(message)
    # A JSON string is a valid TOML basic string.
    version = json.dumps(crate_version())
    generated = f"{text.rstrip()}\n\n[project.extra]\nversion = {version}\n"
    GENERATED_CONFIGURATION.write_text(generated, encoding="utf-8")


def write_pages() -> None:
    """Build the site with Zensical, which writes site/_build."""
    zensical = shutil.which("zensical")
    if zensical is None:
        message = "zensical is not installed or not on the PATH: run through uv"
        raise BuildError(message)
    try:
        # Every argument is fixed here or found by shutil.which: none comes
        # from input, which is what S603 guards against.
        subprocess.run(
            [zensical, "build", "--config-file", str(GENERATED_CONFIGURATION)],
            check=True,
            # Where the snippet paths of zensical.toml start.
            cwd=SITE,
        )
    except subprocess.CalledProcessError as error:
        status = error.returncode
        raise BuildError(f"zensical build failed with exit status {status}") from error
    if not (BUILD / "index.html").is_file():
        raise BuildError(f"zensical build wrote no index.html in {BUILD}")


def write_api_docs() -> None:
    """Build the chronoloom API documentation and copy it under rust/."""
    target = Path(os.environ.get("CARGO_TARGET_DIR", MANIFEST.parent / "target"))
    documentation = (target if target.is_absolute() else ROOT / target) / "doc"
    # Only this run's documentation: none left from earlier runs or other crates.
    if documentation.exists():
        shutil.rmtree(documentation)
    cargo = shutil.which("cargo")
    if cargo is None:
        raise BuildError("cargo is not installed or not on the PATH")
    manifest = str(MANIFEST)
    try:
        # Every argument is fixed here or found by shutil.which: none comes
        # from input, which is what S603 guards against.
        subprocess.run(
            [cargo, "doc", "--no-deps", "--all-features", "--manifest-path", manifest],
            check=True,
            cwd=ROOT,
        )
    except subprocess.CalledProcessError as error:
        status = error.returncode
        raise BuildError(f"cargo doc failed with exit status {status}") from error
    if not (documentation / "chronoloom" / "index.html").is_file():
        message = f"cargo doc wrote no chronoloom/index.html under {documentation}"
        raise BuildError(message)
    shutil.copytree(documentation, BUILD / "rust")
    (BUILD / "rust" / "index.html").write_text(REDIRECT, encoding="utf-8")


def main() -> int:
    """Build the site; 0 on success, 1 with a message on standard error."""
    try:
        if BUILD.exists():
            shutil.rmtree(BUILD)
        prepare_guide()
        write_configuration()
        try:
            write_pages()
        finally:
            GENERATED_CONFIGURATION.unlink(missing_ok=True)
        # After Zensical, which may clear site/_build before it writes.
        write_api_docs()
    except (BuildError, OSError, tomllib.TOMLDecodeError) as error:
        print(f"site build failed: {error}", file=sys.stderr)
        return 1
    print(f"site built in {BUILD.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
