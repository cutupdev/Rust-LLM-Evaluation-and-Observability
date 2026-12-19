# Metric benchmark results

Measured on 2026-12-19.

## Environment

- OS: Windows 10.0.26200
- CPU: Intel Core i5-8500 @ 3.00 GHz
- RAM: 16 GB
- rustc: 1.100.1
- Command: `cargo bench -p evaluation --bench metrics`
- Profile: bench / optimized
- Inputs: `"the quick brown fox jumps"` vs `"the quick brown dog jumps"`

## Results

| Benchmark | Median time |
| --- | --- |
| `rouge_l` | 4.0433 µs |
| `token_f1` | 3.6815 µs |

Criterion reported:

- `rouge_l`: `[4.0124 µs 4.0433 µs 4.0794 µs]`
- `token_f1`: `[3.6627 µs 3.6815 µs 3.7002 µs]`

These numbers describe in-process metric calculation only. They are not HTTP throughput or production capacity claims.
