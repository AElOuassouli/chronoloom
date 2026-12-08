# Releasing

The two libraries are versioned and released independently. A tag releases
exactly one of them, chosen by its prefix:

| Tag | Workflow | Publishes to |
| --- | --- | --- |
| `chronoloom-v<version>` | [`cd-chronoloom.yml`](../.github/workflows/cd-chronoloom.yml) | crates.io |
| `chronoloompy-v<version>` | [`cd-chronoloompy.yml`](../.github/workflows/cd-chronoloompy.yml) | PyPI (wheels and sdist) |

An unprefixed `v*` tag does nothing.

## Cutting a release

From a clean checkout of `main`, run one of:

```sh
make chronoloom-release-fix      # or -minor / -major
make chronoloompy-release-fix    # or -minor / -major
```

(equivalently `make -C <library> release-fix` from inside a library). The
script, [`.github/scripts/release.py`](../.github/scripts/release.py):

1. bumps the version in the library's manifest (`chronoloom/Cargo.toml` or
   `chronoloompy/pyproject.toml`);
2. dates the changelog's `# Unreleased` heading, turning it into
   `# <version> - <date>`;
3. refreshes the lockfile (`chronoloom/Cargo.lock` or `chronoloompy/uv.lock`),
   since both embed the version and CI runs with `UV_LOCKED=1`;
4. commits and creates an annotated tag.

Nothing is pushed: the script prints the `git push` to run, and the command to
undo the release. It refuses to start, before touching any file, unless it runs
on `main` with a clean tree and a non-empty `# Unreleased` section.

## What the workflow checks

Before publishing, each workflow refuses the release if:

- the tagged commit is not on `main`;
- the tag does not match the version in the manifest;
- the changelog has no section for that version.

Publishing then pauses for a manual approval in the `crates-io` or `pypi` GitHub
environment. Both registries use Trusted Publishing (OIDC): no registry token is
stored in the repository secrets. Once published, the workflow creates the
GitHub Release with the changelog section as its notes.

Every change to `chronoloom` also runs `cargo publish --dry-run` in CI, because a
published crate version is permanent and cannot be reused.

## The project site

After a successful `chronoloom` release, the
[`pages`](../.github/workflows/pages.yml) workflow builds the project site from
the new tag and deploys it to GitHub Pages. It runs `site/build.py` through uv
(`uv run --locked --project site python site/build.py`, as `make site` does):
the Zensical pages of `site/`, the guide from `chronoloom/guide/` and the
home and overview examples. The site links the API references, on docs.rs and PyPI,
which publish them with each release. A fix to the pages alone does not need a
release: run `pages` by hand with `ref` set to the branch or commit holding the
fix; `site/` then comes from that ref, the guide and the examples from the
newest `chronoloom-v*` tag, so the pages must not describe API newer than that
tag. Nor may the nav of that ref's `site/zensical.toml` list a guide chapter the
tag does not have: `site/build.py` then stops on the missing chapter, so release
the chapter first, or keep the ref's nav to the chapters the tag holds.

The first deploy needs a `chronoloom` release whose tag holds `site/` (with its
uv project and `site/build.py`) and `examples/home.rs`. Until then, the
guide is read in `chronoloom/guide/` in the repository, and the README's links
to the site do not resolve yet.

The repository must deploy Pages from GitHub Actions, a one-time setting:
Settings → Pages → Source: GitHub Actions.

## Exposing a core change to Python

`chronoloompy/rust` depends on the released `chronoloom` crate, not on the
`chronoloom/` directory. A change to the core therefore reaches Python in two
releases:

1. land the change in `chronoloom` and release it (`chronoloom-v*`);
2. bump the `chronoloom` requirement in
   [`chronoloompy/rust/Cargo.toml`](../chronoloompy/rust/Cargo.toml), adapt the
   binding, and release `chronoloompy` (`chronoloompy-v*`).

Until step 2, `make test` at the root still passes, because each library is
tested against what it actually builds against.
