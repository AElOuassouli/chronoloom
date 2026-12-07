"""Build the project site into site/_build.

The page is site/index.html with two markers filled in: the overview example,
HTML-escaped, and the version of the chronoloom crate. The chronoloom API
documentation built by rustdoc goes under rust/. Run from the repository root:

    python3 site/build.py
"""

import html
import os
import shutil
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "site"
BUILD = SITE / "_build"
MANIFEST = ROOT / "chronoloom" / "Cargo.toml"
EXAMPLE = "chronoloom/examples/overview.rs"
EXAMPLE_MARKER = f"<!-- example: {EXAMPLE} -->"
VERSION_MARKER = "<!-- version -->"
# Copied as they are when present, besides index.html.
ASSETS = ("style.css", "chronoloom.svg")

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


def fill(page: str, marker: str, content: str) -> str:
    """Replace every `marker` in `page` with `content`.

    Raises:
        BuildError: `page` holds no `marker`.
    """
    if marker not in page:
        raise BuildError(f"site/index.html has no marker {marker}")
    return page.replace(marker, content)


def write_page() -> None:
    """Write index.html with its markers filled in, and the assets beside it."""
    page = (SITE / "index.html").read_text(encoding="utf-8")
    example = (ROOT / EXAMPLE).read_text(encoding="utf-8")
    code = f'<pre><code class="language-rust">{html.escape(example)}</code></pre>'
    page = fill(page, EXAMPLE_MARKER, code)
    page = fill(page, VERSION_MARKER, html.escape(crate_version()))
    (BUILD / "index.html").write_text(page, encoding="utf-8")
    for asset in ASSETS:
        if (SITE / asset).is_file():
            shutil.copy2(SITE / asset, BUILD / asset)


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
        BUILD.mkdir(parents=True)
        write_page()
        write_api_docs()
    except (BuildError, OSError, tomllib.TOMLDecodeError) as error:
        print(f"site build failed: {error}", file=sys.stderr)
        return 1
    print(f"site built in {BUILD.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
