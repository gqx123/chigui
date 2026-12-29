# Contributing to Chigui

Thanks for helping make precise 2D drawings programmable!

## Development setup

```bash
git clone https://github.com/gqx123/chigui.git
cd chigui
cargo build --release
cargo test --workspace
python3 tests/acceptance.py          # uses target/release/chigui (or CHIGUI_BIN)
```

- Rust stable is required. The only runtime crate dependency is `serde_json`.
- Python 3 plus optional `ezdxf` is used by the black-box acceptance script; DXF audit checks are skipped automatically when `ezdxf` is not installed.
- No machine-specific absolute paths are allowed in source, docs, examples or tests: `tests/acceptance.py` scans for them and the release packager rejects them.

## Before opening a pull request

1. Keep the change focused and explain the user-visible reason in the PR description.
2. Run:
   - `cargo test --workspace` (must be warning-free)
   - `cargo build --release --workspace`
   - `python3 tests/acceptance.py` (all checks pass when Chigui's sibling Sculta checkout is available; otherwise bridge checks report SKIP)
3. If you change drawing output, attach a before/after SVG or screenshot.
4. If you add a CLI flag, MCP tool or diagnostic code, update `SPEC_JSON`, `chigui help`, `README.md`/`README.zh-CN.md` and the relevant tests.
5. Do not add non-text/binary build artifacts to git; releases are produced by GitHub Actions.

## Code map

| Path | Contents |
| --- | --- |
| `crates/chigui-core` | Geometry, entities, dimension graphics, hatch, transactions, validation, lint |
| `crates/chigui-lang` | Chigui-Pipe lexer/evaluator, `project`, assertions, rollback |
| `crates/chigui-bridge` | 3D → 2D projection, HLR, section ingestion, auto dimensions and layout |
| `crates/chigui-dxf` / `crates/chigui-svg` | DXF R2010 and SVG 1.1 writers |
| `crates/chigui-cli` | CLI, MCP server, spec JSON, workspace confinement |

## Commit style

Short imperative subjects are preferred, e.g. `fix: keep circle callout text inside sheet`, `feat: add angular dimension`.

## License

By contributing, you agree that your contributions are licensed under the Apache License 2.0 (see `LICENSE`).