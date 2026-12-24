# Contributing to Eclipse

Use a current stable Rust toolchain, Node.js 24 with npm, Python 3.11+ for the tests and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/) for your desktop. Windows ARM64 builds require the matching MSVC and Windows SDK resource compiler. Run commands at the repository root.

```sh
npm ci --ignore-scripts
npm run dev
```

## Check a change

The ignored `installed_pair_trials` test is optional. It sends a fixed classification and a short chat prompt only to a currently running local supervisor pair. It fails if the pair is unavailable and never starts or switches models. Run it explicitly with `cargo test --manifest-path src-tauri/Cargo.toml --locked installed_pair_trials -- --ignored --nocapture` when you want to exercise the live integrations.

```sh
npm run check
python -B -m unittest discover -s tests -p "test_*.py"
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --locked --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
```

The host tests use mocks. The Rust API tests use a temporary loopback HTTP server. The optional CLI account, N1X telemetry, installed supervisor and WSL integration tests are ignored by default. On suitable Windows hardware, select each explicitly by its test name. The WSL probe requires `ECLIPSE_SMOKE_WSL` set to the distribution name and a working local Docker engine. It uses a temporary Linux home.

For the interface tests, install Playwright for Python with Chromium in an isolated environment. Run `python tests/ui_smoke.py`, `python tests/spark_ui.py` and `python tests/desktop_ui.py`. They use synthetic IPC responses. Pass `--screenshots` to refresh the previews. The Spark and desktop tests accept a staging directory for English and German captures. Review images before publishing them.

## Build a package

```sh
npm run build -- --ci --bundles nsis -- --locked
npm run build -- --ci --bundles deb,appimage -- --locked
npm run build -- --ci --target universal-apple-darwin --bundles dmg -- --locked
```

Choose the command matching your build host. Universal Mac builds require both Apple Rust targets. See the [package workflow](.github/workflows/packages.yml) for examples. The workflow only produces artifacts and has read-only repository permissions. Publishing is a separate maintainer action. See [release signing and the updater contract](docs/updates.md#publish-a-release) before distributing a build or a fork.

If GitHub cannot allocate a macOS Arm runner, choose **Rebuild only the universal Mac package on an Intel runner** in the manual workflow. This skips Windows and Linux. Both Mac build hosts produce the same two target architectures. The workflow verifies the signature and both slices inside the mounted disk image.

Before a release, review the lockfiles and security scan, examine the staged content and final binaries for personal paths or secrets, verify installers on supported machines, and publish SHA-256 checksums alongside the release notes. Do not add credentials, local host identifiers or model weights.

## Pull requests

Explain the use case, affected transport and test evidence. Keep server controls explicit, preserve the vLLM-only boundary and add regression coverage. Do not add arbitrary shell command fields. Keep screenshots synthetic and remove personal information. Report security issues through [the private process](SECURITY.md).
