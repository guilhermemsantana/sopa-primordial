//! Benchmark do tick: quantos ticks por segundo com 10, 20 e 50 mil partículas.
//!
//! Rode com `cargo bench -p sopa-motor`. O relatório HTML fica em
//! `target/criterion/`. A meta do projeto é 50 mil partículas a 30+ ticks/s.

use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use sopa_motor::{Borda, ConfigMundo, Mundo, Regras};
use std::hint::black_box;

/// Mundo com densidade de referência: cerca de 30 vizinhos por partícula
/// antes de aglomerar (lado = sqrt(n * π r² / 30)).
pub fn mundo_referencia(n: u32) -> Mundo {
    let raio = 40.0f32;
    let lado = ((n as f32) * core::f32::consts::PI * raio * raio / 30.0).sqrt();
    let config = ConfigMundo {
        largura: lado,
        altura: lado,
        profundidade: 0.0,
        borda: Borda::Toroidal,
        semente: 1234,
    };
    let regras = Regras::aleatorias(1234, 6, raio);
    let mut m = Mundo::novo(config, regras, n).unwrap();
    // Aquece: deixa formar aglomerados, que é o caso típico (e mais caro).
    for _ in 0..200 {
        m.passo();
    }
    m
}

fn bench_passo(c: &mut Criterion) {
    let mut grupo = c.benchmark_group("passo");
    grupo.sample_size(20);
    for n in [10_000u32, 20_000, 50_000] {
        let mut m = mundo_referencia(n);
        grupo.throughput(Throughput::Elements(1));
        grupo.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| {
                m.passo();
                black_box(m.tick);
            })
        });
    }
    grupo.finish();
}

criterion_group!(benches, bench_passo);
criterion_main!(benches);
