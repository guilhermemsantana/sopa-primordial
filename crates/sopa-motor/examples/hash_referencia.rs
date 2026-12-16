//! Imprime o hash do estado após 300 ticks de um mundo de referência.
//! Útil para conferir que uma otimização não mudou nenhum bit do resultado.
use sopa_motor::{Borda, ConfigMundo, Mundo, Regras};

fn main() {
    for borda in [Borda::Toroidal, Borda::Paredes] {
        let config = ConfigMundo {
            largura: 1500.0,
            altura: 1500.0,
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
}
