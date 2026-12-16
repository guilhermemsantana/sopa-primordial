//! A química no mundo 3D padrão (`config/terra-primitiva.toml`).

use sopa_motor::quimica::metricas;
use sopa_motor::{ConfigQuimica, Evento, Mundo};

const TERRA_3D: &str = include_str!("../../../config/terra-primitiva.toml");

fn terra_3d() -> ConfigQuimica {
    ConfigQuimica::de_toml(TERRA_3D).expect("terra-primitiva.toml válido")
}

#[test]
fn mundo_3d_conserva_massa_e_usa_o_eixo_z() {
    let mut m = Mundo::quimico(terra_3d()).unwrap();
    let prof = m.config.profundidade;
    assert!(prof > 0.0);
    for _ in 0..600 {
        m.passo();
    }
    let mt = metricas::calcular(&m).unwrap();
    let total: u64 = mt.reacoes.iter().sum();
    assert!(
        total > 200,
        "a química deveria estar ativa ({total} reações)"
    );
    let b = &m.quimica.as_ref().unwrap().estado.balanco;
    assert!(
        mt.erro_massa.abs() < 1e-6 * b.massa_inicial + 0.05,
        "erro de massa {} Da",
        mt.erro_massa
    );
    let vivas: Vec<usize> = (0..m.p.tipo.len())
        .filter(|&i| m.p.tipo[i] != 255)
        .collect();
    assert!(vivas.iter().all(|&i| (0.0..=prof).contains(&m.p.z[i])));
    let fundo = vivas.iter().filter(|&&i| m.p.z[i] < prof / 2.0).count();
    let frac = fundo as f32 / vivas.len() as f32;
    assert!(
        (0.4..0.6).contains(&frac),
        "moléculas espalhadas em z ({frac})"
    );
}

#[test]
fn quimica_3d_e_deterministica_com_qualquer_numero_de_threads() {
    let rodar_em = |threads: usize| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap()
            .install(|| {
                let mut m = Mundo::quimico(terra_3d()).unwrap();
                let mut hashes = Vec::new();
                for _ in 0..300 {
                    if m.tick == 150 {
                        m.aplicar(&Evento::Injetar {
                            especie: "CMP".into(),
                            quantidade: 100,
                            x: 100.0,
                            y: 90.0,
                            z: 240.0,
                            raio: 30.0,
                        })
                        .unwrap();
                    }
                    m.passo();
                    if m.tick.is_multiple_of(100) {
                        hashes.push(m.hash());
                    }
                }
                hashes
            })
    };
    assert_eq!(rodar_em(1), rodar_em(8));
}

#[test]
fn nucleotideos_assentam_na_superficie_da_argila() {
    let mut cfg = terra_3d();
    cfg.injecoes.clear();
    let mut m = Mundo::quimico(cfg).unwrap();
    let a = &m.quimica.as_ref().unwrap().config().ambiente;
    let plano = a.superficie + a.poca_profundidade + 3.0;
    // No meio da poça, longe do fundo.
    let y = a.superficie + a.poca_profundidade * 0.3;
    m.aplicar(&Evento::Injetar {
        especie: "CMP".into(),
        quantidade: 60,
        x: 100.0,
        y,
        z: 240.0,
        raio: 10.0,
    })
    .unwrap();
    let t = m
        .quimica
        .as_ref()
        .unwrap()
        .config()
        .indice_especie("CMP")
        .unwrap();
    let dist_media = |m: &Mundo| {
        let ys: Vec<f32> = (0..m.p.tipo.len())
            .filter(|&i| m.p.tipo[i] == t)
            .map(|i| (m.p.y[i] - plano).abs())
            .collect();
        ys.iter().sum::<f32>() / ys.len() as f32
    };
    let antes = dist_media(&m);
    for _ in 0..600 {
        m.passo();
    }
    let depois = dist_media(&m);
    assert!(
        depois < antes * 0.5 && depois < 8.0,
        "CMP deveria ir para o fundo da poça: {antes} -> {depois}"
    );
}
