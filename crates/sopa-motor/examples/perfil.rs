//! Mede quanto tempo cada parte do tick leva num mundo aglomerado.
use sopa_motor::{Borda, ConfigMundo, Mundo, Regras};

fn main() {
    let n: u32 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(50_000);
    let raio = 40.0f32;
    let lado = ((n as f32) * std::f32::consts::PI * raio * raio / 30.0).sqrt();
    let config = ConfigMundo {
        largura: lado,
        altura: lado,
        profundidade: 0.0,
        borda: Borda::Toroidal,
        semente: 1234,
    };
    let mut m = Mundo::novo(config, Regras::aleatorias(1234, 6, raio), n).unwrap();
    for _ in 0..200 {
        m.passo();
    }
    // Vizinhos visitados vs. dentro do raio.
    let (mut visitados, mut dentro) = (0u64, 0u64);
    let w = lado;
    let cel = (w / raio).floor();
    let tam = w / cel;
    let mut celulas: std::collections::BTreeMap<(i32, i32), Vec<usize>> = Default::default();
    for i in 0..m.p.len() {
        celulas
            .entry(((m.p.x[i] / tam) as i32, (m.p.y[i] / tam) as i32))
            .or_default()
            .push(i);
    }
    let c = cel as i32;
    for i in (0..m.p.len()).step_by(10) {
        let (cx, cy) = ((m.p.x[i] / tam) as i32, (m.p.y[i] / tam) as i32);
        for dy in -1..=1 {
            for dx in -1..=1 {
                if let Some(v) = celulas.get(&((cx + dx).rem_euclid(c), (cy + dy).rem_euclid(c))) {
                    for &j in v {
                        visitados += 1;
                        let mut ddx = (m.p.x[j] - m.p.x[i]).abs();
                        let mut ddy = (m.p.y[j] - m.p.y[i]).abs();
                        if ddx > w / 2.0 {
                            ddx = w - ddx;
                        }
                        if ddy > w / 2.0 {
                            ddy = w - ddy;
                        }
                        if ddx * ddx + ddy * ddy < raio * raio {
                            dentro += 1;
                        }
                    }
                }
            }
        }
    }
    let amostra = (m.p.len() / 10) as f64;
    println!(
        "vizinhos visitados/partícula: {:.0}, dentro do raio: {:.0}",
        visitados as f64 / amostra,
        dentro as f64 / amostra
    );
    let t = std::time::Instant::now();
    for _ in 0..50 {
        m.passo();
    }
    println!("{:.1} ms/tick", t.elapsed().as_secs_f64() * 1000.0 / 50.0);
}
