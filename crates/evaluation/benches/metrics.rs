use criterion::{criterion_group, criterion_main, Criterion};
use evaluation::{rouge_l, token_f1};

fn bench_metrics(c: &mut Criterion) {
    c.bench_function("rouge_l", |b| {
        b.iter(|| rouge_l("the quick brown fox jumps", "the quick brown dog jumps"))
    });
    c.bench_function("token_f1", |b| {
        b.iter(|| token_f1("the quick brown fox jumps", "the quick brown dog jumps"))
    });
}

criterion_group!(benches, bench_metrics);
criterion_main!(benches);
