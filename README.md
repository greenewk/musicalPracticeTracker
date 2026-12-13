# musicalPracticeTracker
An app to replace my usage of Andante with a better solution for me 

A practice tracker for guitar and piano: menu-bar timer, many tags per session, and stats
by piece, artist, key and more. It imports Andante history and syncs repertoire with
PersonalSite.

## Status

- `crates/practice-core`: data model, timer, Andante import, stats and export (Rust, SQLite). See [docs/DESIGN.md](docs/DESIGN.md).
- `app`: the Tauri 2 Mac app. It has a menu-bar timer, a global-hotkey quick switcher (default ⌃⌥M), session review, journal, tag manager, stats by any attribute, Andante import with merge review, and CSV/JSON export.

## Run it on a Mac

One-time setup (no Xcode needed):

```bash
xcode-select --install                       # Apple Command Line Tools
curl --proto '=https' -sSf https://sh.rustup.rs | sh
brew install node                            # or install Node 22 from nodejs.org
```

Then:

```bash
cd app
npm install
npm run tauri dev      # run in development
npm run tauri build    # build "Practice Tracker.app" into target/release/bundle/macos
```

The database lives at `~/Library/Application Support/com.greenewk.practicetracker/practice.db`.

## Develop

```bash
cargo test -p practice-core
# Optional: check against your own Andante exports (never commit them)
ANDANTE_GUITAR_CSV=~/path/Guitar.csv ANDANTE_PIANO_CSV=~/path/Piano.csv \
  cargo test -p practice-core --test real_exports -- --nocapture
# Load exports into a database from the command line
cargo run -p practice-core --example import_andante -- practice.db guitar ~/path/Guitar.csv
```
