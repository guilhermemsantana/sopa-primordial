//! Roda a química sem interface e imprime contagens por grupo e zona.
//!
//! ```sh
//! cargo run --release -p sopa-motor --example quimica -- config/terra-primitiva.toml 18000 1000
//! ```

use std::time::Instant;

use sopa_motor::quimica::config::ZONAS;
use sopa_motor::quimica::metricas;
use sopa_motor::{ConfigQuimica, Mundo};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let caminho = args
        .get(1)
        .map(String::as_str)
        .unwrap_or("config/terra-primitiva.toml");
    let ticks: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(18_000);
    let a_cada: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1_000);
    let texto = std::fs::read_to_string(caminho).expect("ler configuração");
    let cfg = ConfigQuimica::de_toml(&texto).unwrap_or_else(|e| panic!("{e}"));
    let nomes: Vec<String> = cfg.especies.iter().map(|e| e.nome.clone()).collect();
    let nomes_reacoes: Vec<String> = cfg.reacoes.iter().map(|r| r.nome.clone()).collect();
    let mut m = Mundo::quimico(cfg).expect("mundo");
    let grupos = m.quimica.as_ref().unwrap().tab.grupos.clone();
    println!("{} partículas, grupos: {:?}", m.num_vivas(), grupos);
    let inicio = Instant::now();
    let mut ultimo = Instant::now();
    while m.tick < ticks {
        m.passo();
        if m.tick.is_multiple_of(a_cada) {
            let ms = ultimo.elapsed().as_secs_f64() * 1000.0 / a_cada as f64;
            ultimo = Instant::now();
            let mt = metricas::calcular(&m).unwrap();
            println!(
                "\n== tick {} | vivas {} | {:.2} ms/tick | maior {:.0} Da | erro de massa {:.3e} | energia {:.0}",
                m.tick, mt.vivas, ms, mt.maior_massa, mt.erro_massa, mt.energia_total
            );
            for (z, linha) in mt.por_zona.iter().enumerate() {
                if linha.iter().all(|&v| v == 0) {
                    continue;
                }
                let s: Vec<String> = grupos
                    .iter()
                    .zip(linha)
                    .filter(|(_, v)| **v > 0)
                    .map(|(g, v)| format!("{g} {v}"))
                    .collect();
                println!("  {:<10} {}", ZONAS[z], s.join(", "));
            }
            let s: Vec<String> = nomes
                .iter()
                .zip(&mt.contagem)
                .filter(|(_, v)| **v > 0)
                .map(|(n, v)| format!("{n} {v}"))
                .collect();
            println!("  espécies: {}", s.join(", "));
            let r: Vec<String> = nomes_reacoes
                .iter()
                .zip(&mt.reacoes)
                .filter(|(_, v)| **v > 0)
                .map(|(n, v)| format!("{n} {v}"))
                .collect();
            println!("  reações: {}", r.join(", "));
        }
    }
    println!("\ntotal {:.1} s", inicio.elapsed().as_secs_f64());
}
