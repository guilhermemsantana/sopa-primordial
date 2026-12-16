//! Testes de determinismo: mesma semente + mesmas regras + mesmos eventos
//! = mesmo hash, bit a bit, com qualquer número de threads.

use sopa_motor::{Borda, ConfigMundo, Evento, Interacao, Mundo, Regras};

fn mundo(borda: Borda, semente: u64) -> Mundo {
    let config = ConfigMundo {
        largura: 800.0,
        altura: 800.0,
        borda,
        semente,
    };
    let regras = Regras::aleatorias(semente, 5, 40.0);
    Mundo::novo(config, regras, 3_000).unwrap()
}

/// Roda `ticks` ticks aplicando um evento no meio, num pool com `threads` threads.
fn rodar(borda: Borda, semente: u64, ticks: u64, threads: usize) -> Vec<[u8; 32]> {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .unwrap();
    pool.install(|| {
        let mut m = mundo(borda, semente);
        let mut checkpoints = Vec::new();
        for _ in 0..ticks {
            if m.tick == ticks / 2 {
                m.aplicar(&Evento::DefinirInteracao {
                    a: 0,
                    b: 1,
                    interacao: Interacao {
                        forca: 0.9,
                        raio: 55.0,
                    },
                })
                .unwrap();
            }
            m.passo();
            if m.tick.is_multiple_of(100) {
                checkpoints.push(m.hash());
            }
        }
        checkpoints
    })
}

#[test]
fn duas_execucoes_dao_o_mesmo_hash() {
    let a = rodar(Borda::Toroidal, 7, 1_000, 4);
    let b = rodar(Borda::Toroidal, 7, 1_000, 4);
    assert_eq!(a, b);
}

#[test]
fn uma_thread_e_oito_threads_dao_o_mesmo_hash() {
    for borda in [Borda::Toroidal, Borda::Paredes] {
        let um = rodar(borda, 99, 1_000, 1);
        let oito = rodar(borda, 99, 1_000, 8);
        assert_eq!(um, oito, "divergência com borda {borda:?}");
    }
}

#[test]
fn sementes_diferentes_divergem() {
    let a = rodar(Borda::Toroidal, 1, 200, 2);
    let b = rodar(Borda::Toroidal, 2, 200, 2);
    assert_ne!(a, b);
}

#[test]
fn clonar_e_continuar_e_igual_a_rodar_direto() {
    let mut direto = mundo(Borda::Toroidal, 5);
    for _ in 0..300 {
        direto.passo();
    }
    let mut parcial = mundo(Borda::Toroidal, 5);
    for _ in 0..150 {
        parcial.passo();
    }
    // Simula "salvar e restaurar": reconstrói só a partir das partes do estado.
    let mut restaurado = Mundo::de_partes(
        parcial.config.clone(),
        parcial.regras.clone(),
        parcial.tick,
        parcial.proximo_id,
        parcial.epoca_layout,
        parcial.p.clone(),
    );
    for _ in 0..150 {
        restaurado.passo();
    }
    assert_eq!(direto.hash(), restaurado.hash());
}

#[test]
fn particulas_ficam_dentro_do_mundo() {
    for borda in [Borda::Toroidal, Borda::Paredes] {
        let mut m = mundo(borda, 3);
        for _ in 0..500 {
            m.passo();
        }
        let (w, h) = (m.config.largura, m.config.altura);
        assert!(
            m.p.x
                .iter()
                .all(|&x| (0.0..=w).contains(&x) && x.is_finite())
        );
        assert!(
            m.p.y
                .iter()
                .all(|&y| (0.0..=h).contains(&y) && y.is_finite())
        );
        assert!(m.p.consistente());
    }
}
