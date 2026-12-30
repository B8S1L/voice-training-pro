# Contributing notes

- Every release must have a written `## [x.y.z] - YYYY-MM-DD` section in `CHANGELOG.md` that
  describes what was added, changed and fixed. The release workflow publishes that section as the
  GitHub release notes.
- When bumping the version, update `Cargo.toml`, `Cargo.lock`, `CHANGELOG.md` and
  `packaging/aur/PKGBUILD` together.
- Run `cargo test --locked` before tagging a release.
- New interface text needs a row in `src/i18n_table.rs` for every supported language.
- Keep `README.md` and `docs/` in step with user-facing changes.
- Keep the code working on both Linux and Windows.
- Clip Match pack settings are declared as `Slot`s in `src/packs.rs`. Keep `docs/CLIP-MATCH.md` current.
