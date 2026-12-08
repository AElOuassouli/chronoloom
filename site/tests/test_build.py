"""Tests for `strip_hidden_lines`, which decides what the site shows of a chapter."""

import pytest
from build import strip_hidden_lines


def test_hidden_lines_dropped_from_rust_block() -> None:
    text = (
        "```rust\n"
        "# use chronoloom::Timestamp;\n"
        "#\n"
        "let start = Timestamp::new(0);\n"
        "```\n"
    )
    assert strip_hidden_lines(text) == "```rust\nlet start = Timestamp::new(0);\n```\n"


def test_indented_hidden_lines_dropped() -> None:
    text = "  ```rust\n  # fn main() {\n  let x = 1;\n  #\n  ```\n"
    assert strip_hidden_lines(text) == "  ```rust\n  let x = 1;\n  ```\n"


def test_text_outside_blocks_untouched() -> None:
    text = "# A heading\n\n#\n# Another heading\nSome text.\n"
    assert strip_hidden_lines(text) == text


def test_text_between_rust_blocks_untouched() -> None:
    text = "```rust\n# hidden\nshown\n```\n# Heading\n```rust\nmore\n```\n"
    expected = "```rust\nshown\n```\n# Heading\n```rust\nmore\n```\n"
    assert strip_hidden_lines(text) == expected


@pytest.mark.parametrize("language", ["python", "toml", "sh", "", "rusty"])
def test_other_languages_untouched(language: str) -> None:
    text = f"```{language}\n# a comment\n#\nline\n```\n"
    assert strip_hidden_lines(text) == text


def test_tilde_fence() -> None:
    text = "~~~rust\n# hidden\nshown\n~~~\n"
    assert strip_hidden_lines(text) == "~~~rust\nshown\n~~~\n"


def test_tilde_fence_of_other_language_untouched() -> None:
    text = "~~~python\n# a comment\n~~~\n"
    assert strip_hidden_lines(text) == text


def test_backtick_line_does_not_close_tilde_block() -> None:
    text = "~~~rust\n```\n# hidden\n~~~\n# Heading\n"
    assert strip_hidden_lines(text) == "~~~rust\n```\n~~~\n# Heading\n"


def test_shorter_fence_does_not_close_block() -> None:
    text = "````rust\n```\n# hidden\n````\n# Heading\n"
    assert strip_hidden_lines(text) == "````rust\n```\n````\n# Heading\n"


def test_fence_with_info_does_not_close_block() -> None:
    text = "```rust\n```text\n# hidden\n```\n# Heading\n"
    assert strip_hidden_lines(text) == "```rust\n```text\n```\n# Heading\n"


def test_crlf_line_endings() -> None:
    text = "```rust,ignore\r\n# hidden\r\n#\r\nshown\r\n```\r\n# Heading\r\n"
    expected = "```rust\r\nshown\r\n```\r\n# Heading\r\n"
    assert strip_hidden_lines(text) == expected


def test_attributes_kept() -> None:
    text = "```rust\n#![allow(unused)]\n#[derive(Debug)]\nstruct Reading;\n```\n"
    assert strip_hidden_lines(text) == text


@pytest.mark.parametrize(
    "info",
    ["rust,ignore", "rust,no_run", "rust,should_panic", "rust,ignore,edition2021"],
)
def test_rustdoc_options_removed_from_info(info: str) -> None:
    text = f"```{info}\n# hidden\nshown\n```\n"
    assert strip_hidden_lines(text) == "```rust\nshown\n```\n"


def test_info_with_spaces_around_kept_as_rust() -> None:
    text = "```  rust,ignore  \nshown\n```\n"
    assert strip_hidden_lines(text) == "```rust\nshown\n```\n"


def test_unclosed_block_drops_hidden_lines_to_the_end() -> None:
    text = "```rust\n# hidden\nshown\n"
    assert strip_hidden_lines(text) == "```rust\nshown\n"


def test_last_line_without_newline() -> None:
    text = "```rust\n# hidden\nshown\n```"
    assert strip_hidden_lines(text) == "```rust\nshown\n```"


def test_empty_text() -> None:
    assert strip_hidden_lines("") == ""
