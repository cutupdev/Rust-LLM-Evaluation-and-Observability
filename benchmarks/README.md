# Benchmarks

Run Criterion benches after the workspace builds:

```bash
cargo bench -p evaluation
```

HTTP load tests can use k6 against a running API. Record the machine, dataset size, and actual results in `benchmarks/results/`. Do not invent numbers.

The latest measured Criterion results are in [results/metrics.md](results/metrics.md).
