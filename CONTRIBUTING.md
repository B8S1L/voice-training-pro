# Contributing

Bug reports, translations, documentation fixes and code are all welcome.

## Reporting bugs and ideas

Open an [issue](https://github.com/B8S1L/voice-training-pro/issues) with your version, operating
system and steps to reproduce. For larger features, open an issue first to agree on the approach.

## Development setup

Install the [build requirements](docs/INSTALL.md#build-from-source), then:

```bash
git clone https://github.com/B8S1L/voice-training-pro.git
cd voice-training-pro
cargo run
```

[Architecture](docs/ARCHITECTURE.md) explains how the code fits together.

## Tests

```bash
cargo check --all-targets --locked
cargo test --locked
```

The tests use synthetic audio and need no sound card. Shared helpers are in `tests/common/`. To try
your real microphone and speakers:

```bash
cargo test live_audio -- --ignored --nocapture
```

The updater tests use a pretend server. To download and install the real latest release into a
temporary folder:

```bash
cargo test live_update -- --ignored --nocapture
```

CI runs the checks and tests on Linux and Windows for every pull request.

## Guidelines

- Keep changes working on both Linux and Windows.
- Add a test for new behavior and for fixed bugs.
- Keep allocations and locks out of audio callbacks.
- Preserve the privacy defaults: no telemetry, no audio saved without asking, and no network access
  the user didn't start.
- Older `settings.json` and `pack.json` files should keep loading.

## Translations

Interface text is written in English and looked up in `src/i18n_table.rs`.

1. Pass new text through `tr`, `trf` or one of the shared widgets.
2. Add a row with English, Spanish, French, German and Portuguese.
3. Keep the same `{0}`, `{1}` placeholders in every language.

```rust
["Input boost", "Amplificación de entrada", "Gain d'entrée", "Eingangsverstärkung", "Ganho de entrada"],
```

To add a language, extend `Lang` in `src/i18n.rs`, widen every row and add the language to
`packaging/windows/installer.nsi`.

## Clip Match packs

Add a pack setting by declaring a `Slot` in `src/packs.rs`. The editor picks it up automatically.
Translate its label and document it in `docs/PACKS.md`.

## Documentation

Update the matching page when behavior changes. Every release ships with patch notes and
documentation for what it adds.

| Change | Update |
| --- | --- |
| Major features | `README.md` |
| Training features and settings | `docs/GUIDE.md` |
| Installing, updating or requirements | `docs/INSTALL.md` |
| New error messages | `docs/TROUBLESHOOTING.md` |
| Game modes and options | `docs/CLIP-MATCH.md` |
| Packs | `docs/PACKS.md` |
| Stored files or network use | `docs/PRIVACY.md` |
| Internals | `docs/ARCHITECTURE.md` |
| Anything users will notice | `CHANGELOG.md` under `## [Unreleased]` |

Screenshots go in `docs/images/` at 1280×800. Use sample data and check that no personal device
names, paths or notes are visible.

## Pull requests

Keep each pull request focused, describe what changed and how you tested it, and include a
screenshot for visual changes. Contributions are accepted under the [MIT License](LICENSE).

Maintainers: see [Packaging and releases](packaging/README.md).
