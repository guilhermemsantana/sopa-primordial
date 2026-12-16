//! Imprime o hash do estado após 300 ticks de um mundo de referência.
//! Útil para conferir que uma otimização não mudou nenhum bit do resultado.
use sopa_motor::{Borda, ConfigMundo, Mundo, Regras};

fn main() {
    for borda in [Borda::Toroidal, Borda::Paredes] {
        let config = ConfigMundo {
            largura: 1500.0,
            altura: 1500.0,
            profundidade: 0.0,
            borda,
            semente: 2024,
        };
        let mut m = Mundo::novo(config, Regras::aleatorias(2024, 6, 40.0), 15_000).unwrap();
        let t = std::time::Instant::now();
        for _ in 0..300 {
            m.passo();
        }
        println!(
            "{borda:?}: {} ({:.1} ms/tick)",
            sopa_motor::hash::hex(&m.hash()),
            t.elapsed().as_secs_f64() * 1000.0 / 300.0
        );
    }
    // Química: a costa da Terra primitiva (2D, ou 3D se o TOML tiver profundidade).
    for arquivo in std::env::args().skip(1) {
        let texto = std::fs::read_to_string(&arquivo).expect("config");
        let cfg = sopa_motor::ConfigQuimica::de_toml(&texto).expect("toml");
        let mut m = Mundo::quimico(cfg).unwrap();
        let t = std::time::Instant::now();
        for _ in 0..500 {
            m.passo();
        }
        println!(
            "{arquivo}: {} ({:.1} ms/tick, {} vivas)",
            sopa_motor::hash::hex(&m.hash()),
            t.elapsed().as_secs_f64() * 1000.0 / 500.0,
            m.num_vivas()
        );
    }
}
