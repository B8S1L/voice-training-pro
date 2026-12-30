# Repository notes

Read [CONTRIBUTING.md](CONTRIBUTING.md) before changing this project.

- Run `cargo test --locked` before finishing a change.
- New interface text needs a row in `src/i18n_table.rs` for every language.
- Record user-facing changes in `CHANGELOG.md` and update the matching page in `docs/`.
- Keep the code working on Linux and Windows.
- Clip Match pack settings are `Slot`s in `src/packs.rs` and are documented in `docs/PACKS.md`.
- Every release needs a `## [x.y.z] - YYYY-MM-DD` section in `CHANGELOG.md`. Update `Cargo.toml`,
  `Cargo.lock`, `CHANGELOG.md` and `packaging/aur/PKGBUILD` together.
- Before tagging a release, review everything since the previous tag. Make sure the patch notes list
  it all and that `README.md` and the pages in `docs/` describe what was added.
- When adding a file under `docs/`, list it for removal in `packaging/windows/installer.nsi`.
