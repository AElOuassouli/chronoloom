.DEFAULT_GOAL := help

# Two independent libraries, each with its own makefile. Targets here fan out
# to both so `make lint` / `make test` still cover the whole repo.
PROJECTS := chronoloom chronoloompy

CORE_MANIFEST := chronoloom/Cargo.toml
EXT_MANIFEST := chronoloompy/rust/Cargo.toml

# pyo3's build script locates its interpreter from $VIRTUAL_ENV, so whatever
# venv happens to be active in the caller's shell hijacks the binding build --
# including a stale one still pointing at a path that no longer exists (an
# activated shell keeps its old export across a directory rename). PYO3_PYTHON
# takes precedence over $VIRTUAL_ENV, so pin it to the Python library's own
# venv. Empty when there is no venv -- the Rust-only CI jobs never create one
# and must keep using pyo3's own discovery.
EXT_VENV_PYTHON := $(wildcard $(CURDIR)/chronoloompy/.venv/bin/python)
ifneq ($(EXT_VENV_PYTHON),)
export PYO3_PYTHON := $(EXT_VENV_PYTHON)
endif

define for_each
	@for p in $(PROJECTS); do \
		printf '\033[1m==> %s\033[0m\n' "$$p"; \
		$(MAKE) --no-print-directory -C "$$p" $(1) || exit 1; \
	done
endef

setup: ## Create the dev environment and install git hooks
	$(MAKE) -C chronoloompy install
	uv run --project chronoloompy pre-commit install

fmt: ## Format both projects
	$(call for_each,fmt)

lint: ## Lint and type-check both projects
	$(call for_each,lint)

test: ## Test both projects
	$(call for_each,test)

clean: ## Remove build artifacts and caches from both projects
	$(call for_each,clean)

# Rust-only slices. The pre-commit hooks fire on .rs changes and use these so
# they do not pay for the Python toolchain.
fmt-rust: ## Format Rust in both crates
	cargo fmt --manifest-path $(CORE_MANIFEST) --all
	cargo fmt --manifest-path $(EXT_MANIFEST) --all

lint-rust: ## Check formatting and run clippy on both crates
	cargo fmt --manifest-path $(CORE_MANIFEST) --all -- --check
	cargo clippy --manifest-path $(CORE_MANIFEST) --all-targets -- -D warnings
	cargo fmt --manifest-path $(EXT_MANIFEST) --all -- --check
	cargo clippy --manifest-path $(EXT_MANIFEST) --all-targets -- -D warnings

test-rust: ## Run both crates' Rust tests
	cargo test --manifest-path $(CORE_MANIFEST)
	cargo test --manifest-path $(EXT_MANIFEST)

site: ## Build the project site into site/_build with Zensical (needs uv)
	uv run --locked --project site python site/build.py

# The site's links point at folders (guide/), so it must be served, not opened
# as files. Override the port with `make site-serve SITE_PORT=8200`.
SITE_PORT ?= 8123

site-serve: site ## Build the site, then serve site/_build on 127.0.0.1, port SITE_PORT (default 8123), until Ctrl-C (needs uv)
	uv run --locked --project site python -m http.server $(SITE_PORT) --bind 127.0.0.1 --directory site/_build

logo: ## Redraw the logo SVGs of site/docs/assets from the grids of site/logo.py (needs uv)
	uv run --locked --project site python site/logo.py

test-site: ## Test site/build.py with pytest (needs uv)
	uv run --locked --project site pytest site/tests

# site/pyproject.toml extends the ruff settings of chronoloompy, and site/ is
# linted with the ruff chronoloompy's lockfile pins, from its dev group alone
# (the library itself is not built).
SITE_RUFF := uv run --locked --project chronoloompy --only-group dev ruff
lint-site: ## Lint and format-check site/ with the ruff settings of chronoloompy (needs uv)
	$(SITE_RUFF) check site
	$(SITE_RUFF) format --check site

# Releases deliberately do NOT use for_each. The two libraries are versioned and
# tagged independently, and a tag releases exactly one of them, so every target
# here names its library. Each bumps the version, dates the changelog's
# Unreleased section, refreshes the lockfile, then commits and tags -- without
# pushing. See .github/scripts/release.py.
chronoloom-release-fix: ## Release chronoloom: bump patch, commit and tag
	$(MAKE) --no-print-directory -C chronoloom release-fix

chronoloom-release-minor: ## Release chronoloom: bump minor, commit and tag
	$(MAKE) --no-print-directory -C chronoloom release-minor

chronoloom-release-major: ## Release chronoloom: bump major, commit and tag
	$(MAKE) --no-print-directory -C chronoloom release-major

chronoloompy-release-fix: ## Release chronoloompy: bump patch, commit and tag
	$(MAKE) --no-print-directory -C chronoloompy release-fix

chronoloompy-release-minor: ## Release chronoloompy: bump minor, commit and tag
	$(MAKE) --no-print-directory -C chronoloompy release-minor

chronoloompy-release-major: ## Release chronoloompy: bump major, commit and tag
	$(MAKE) --no-print-directory -C chronoloompy release-major

help:
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | sort | awk 'BEGIN {FS = ":.*?## "}; {printf "\033[36m%-25s\033[0m %s\n", $$1, $$2}'

.PHONY: setup fmt lint test clean fmt-rust lint-rust test-rust site site-serve logo test-site lint-site chronoloom-release-fix chronoloom-release-minor chronoloom-release-major chronoloompy-release-fix chronoloompy-release-minor chronoloompy-release-major help
