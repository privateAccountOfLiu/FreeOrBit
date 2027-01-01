# FreeOrBit fuzz targets

This is an intentionally separate `cargo-fuzz` workspace so nightly/libFuzzer dependencies do not affect normal builds.

```powershell
cargo install cargo-fuzz
cargo +nightly fuzz run template_json -- -max_total_time=60
cargo +nightly fuzz run structure -- -max_total_time=60
cargo +nightly fuzz run pe -- -max_total_time=60
cargo +nightly fuzz run search_pattern -- -max_total_time=60
cargo +nightly fuzz run edits -- -max_total_time=60
```

Every target has an explicit input/operation bound. Corpus/crash output under `fuzz/artifacts` and `fuzz/corpus` is intentionally not part of the regular workspace.
