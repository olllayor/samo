# Vendored copy of tinyasr

Source: https://github.com/dkaraush/tinyasr at commit 39021c5372df3d311c9968583c60331e03ab097b.

`src/`, `include/` and `LICENSE` are unmodified, except for one added method, `rare_words` in `src/lib.rs` and `src/model.rs` (marked `samo:`). It makes tinyasr's own choice of rare words usable together with a fixed vocabulary. `Cargo.toml` lost its packaging lines and its release profile, because the workspace sets the profile, and it no longer warns about unused code.

It is copied in because the upstream repository carries about 1.3 GB of model files, and the version on crates.io (0.1.0) predates vocabulary biasing.

To update, copy those paths from a newer commit, then update `REVISION` and the checksums in `core/src/catalog.rs`.
