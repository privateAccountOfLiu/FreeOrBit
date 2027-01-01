# Performance baselines

These are local, single-run measurements, not acceptance thresholds. Repeat
the command on the target machine before drawing conclusions from small timing
differences.

## Script search streaming (2026-09-26)

Run on Windows PowerShell:

```powershell
$env:FREEORBIT_BENCH_MIB = '8'
$env:FREEORBIT_BENCH_SCRIPT_ONLY = '1'
cargo run --release -p freeorbit-core --example performance_baseline
```

The deterministic 8 MiB document has a first-match pattern at offset zero and
no match for the full-range pattern. Measurements on the same host:

| Operation | Whole-range copy | Shared 64 KiB streaming scanner |
| --- | ---: | ---: |
| Full-range no-match | 17.104 ms | 17.114 ms |
| First match at offset zero | 1.848 ms | 14.800 µs |

The first-match result now reads and charges one 64 KiB chunk, even when the
requested range is 8 MiB. Full-range search still scans all requested bytes.
Tests assert a 64 KiB maximum read request, budget enforcement before reads,
overlay visibility and matching across chunk boundaries. Timing differences
are illustrative; the bounded memory and access behavior are contractual.
