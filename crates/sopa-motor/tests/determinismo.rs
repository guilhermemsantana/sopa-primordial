//! Testes de determinismo: mesma semente + mesmas regras + mesmos eventos
//! = mesmo hash, bit a bit, com qualquer número de threads.

use sopa_motor::{Borda, ConfigMundo, Evento, Interacao, Mundo, Regras};

fn mundo(borda: Borda, semente: u64) -> Mundo {
    mundo_com(borda, semente, 0.0)
}

/// Com `profundidade > 0`, um mundo 3D (cubo menor, com densidade parecida).
fn mundo_com(borda: Borda, semente: u64, profundidade: f32) -> Mundo {
    let lado = if profundidade > 0.0 { 300.0 } else { 800.0 };
    let config = ConfigMundo {
        largura: lado,
        altura: lado,
        profundidade,
        borda,
        semente,
    };
    let regras = Regras::aleatorias(semente, 5, 40.0);
    Mundo::novo(config, regras, 3_000).unwrap()
}

/// Roda `ticks` ticks aplicando um evento no meio, num pool com `threads` threads.
fn rodar(borda: Borda, semente: u64, ticks: u64, threads: usize) -> Vec<[u8; 32]> {
    rodar_com(borda, semente, ticks, threads, 0.0)
}

fn rodar_com(
    borda: Borda,
    semente: u64,
    ticks: u64,
    threads: usize,
    profundidade: f32,
) -> Vec<[u8; 32]> {
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .unwrap();
    pool.install(|| {
        let mut m = mundo_com(borda, semente, profundidade);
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

#[test]
fn em_3d_uma_thread_e_oito_threads_dao_o_mesmo_hash() {
    for borda in [Borda::Toroidal, Borda::Paredes] {
        let um = rodar_com(borda, 42, 600, 1, 300.0);
        let oito = rodar_com(borda, 42, 600, 8, 300.0);
        assert_eq!(um, oito, "divergência em 3D com borda {borda:?}");
    }
}

#[test]
fn em_3d_particulas_ficam_dentro_e_se_movem_em_z() {
    for borda in [Borda::Toroidal, Borda::Paredes] {
        let mut m = mundo_com(borda, 3, 300.0);
        let z0 = m.p.z.clone();
        for _ in 0..300 {
            m.passo();
        }
        let d = m.config.profundidade;
        assert!(
            m.p.z
                .iter()
                .all(|&z| (0.0..=d).contains(&z) && z.is_finite())
        );
        let moveram = m.p.z.iter().zip(&z0).filter(|(a, b)| a != b).count();
        assert!(moveram > m.p.len() / 2, "só {moveram} se moveram em z");
        assert!(m.p.consistente());
    }
}

#[test]
fn mundo_2d_nao_grava_profundidade_no_json() {
    let m = mundo(Borda::Paredes, 1);
    let json = serde_json::to_string(&m.config).unwrap();
    assert!(!json.contains("profundidade"), "{json}");
}
