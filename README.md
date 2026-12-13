# musicalPracticeTracker
An app to replace my usage of Andante with a better solution for me 

A practice tracker for guitar and piano: menu-bar timer, many tags per session, and stats
by piece, artist, key and more. It imports Andante history and syncs repertoire with
PersonalSite.

## Status

Step 1 (data model and Andante import) lives in `crates/practice-core`. See
[docs/DESIGN.md](docs/DESIGN.md).

## Develop

```bash
cargo test
# Optional: check against your own Andante exports (never commit them)
ANDANTE_GUITAR_CSV=~/path/Guitar.csv ANDANTE_PIANO_CSV=~/path/Piano.csv \
  cargo test --test real_exports -- --nocapture
```
