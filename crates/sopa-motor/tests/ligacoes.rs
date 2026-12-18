//! Testes das ligações covalentes: polímeros (RNA, peptídeos) e lipídios.

use sopa_motor::quimica::config::{Composto, Inicial, ModoAmbiente, Zona};
use sopa_motor::quimica::ligacoes::{self, NENHUMA};
use sopa_motor::quimica::{agregados, metricas};
use sopa_motor::{ConfigQuimica, Mundo};

const TERRA: &str = include_str!("../../../config/terra-primitiva-2d.toml");

/// Bancada: ambiente uniforme, sem fontes nem sumidouros, com a composição dada.
fn bancada(agua: f32, lado: f32, inicial: &[(&str, u32)]) -> ConfigQuimica {
    let mut c = ConfigQuimica::de_toml(TERRA).expect("terra-primitiva-2d.toml válido");
    c.mundo.largura = lado;
    c.mundo.altura = lado;
    c.ambiente.modo = ModoAmbiente::Uniforme;
    c.ambiente.zonas.insert(
        "uniforme".into(),
        Zona {
            agua,
            temperatura: 298.0,
            uv: 0.0,
            adsorcao: Default::default(),
        },
    );
    c.energia.fixa = Some(100.0);
    c.injecoes.clear();
    c.escapes.clear();
    c.sumidouros.clear();
    c.inicial = inicial
        .iter()
        .map(|&(e, q)| Inicial {
            especie: e.into(),
            quantidade: q,
            zona: "tudo".into(),
        })
        .collect();
    c
}

fn rodar(cfg: ConfigQuimica, ticks: u64) -> Mundo {
    let mut m = Mundo::quimico(cfg).expect("mundo");
    for _ in 0..ticks {
        m.passo();
    }
    m
}

fn tipo_ligacao(m: &Mundo, nome: &str) -> usize {
    m.quimica
        .as_ref()
        .unwrap()
        .config()
        .ligacoes
        .iter()
        .position(|l| l.nome == nome)
        .unwrap()
}

/// Ligações [formadas, quebradas] de um tipo.
fn contagem(m: &Mundo, nome: &str) -> [u64; 2] {
    m.quimica.as_ref().unwrap().estado.contagem_ligacoes[tipo_ligacao(m, nome)]
}

const NUCLEOTIDEOS: [(&str, u32); 2] = [("CMP", 150), ("UMP", 150)];

#[test]
fn rna_se_forma_na_secagem_e_quase_nao_em_agua_livre() {
    // Pouco tempo: antes de a secagem esgotar as pontas livres (lá a taxa
    // comprimida já satura em poucas centenas de ticks).
    let seco = rodar(bancada(0.3, 200.0, &NUCLEOTIDEOS), 100);
    let molhado = rodar(bancada(1.0, 200.0, &NUCLEOTIDEOS), 100);
    let (s, w) = (
        contagem(&seco, "fosfodiester")[0],
        contagem(&molhado, "fosfodiester")[0],
    );
    assert!(s > 20, "na secagem formam-se ligações: {s}");
    assert!(s > 5 * w.max(1), "seco {s} vs água livre {w}");
}

#[test]
fn hidrolise_de_dimero_e_mais_frequente_em_agua_livre() {
    // Dímeros prontos, sem formação: só a quebra age.
    let cfg = |agua: f32| {
        let mut c = bancada(agua, 200.0, &[("dimero", 300)]);
        c.compostos.push(Composto {
            nome: "dimero".into(),
            rotulo: "CMP-UMP".into(),
            contas: vec!["CMP".into(), "UMP".into()],
            justificativa: "teste".into(),
        });
        for l in &mut c.ligacoes {
            l.formacao = None;
            // A taxa base calibrada é lenta (fitas longas duram); aqui só
            // interessa a dependência da água, então a base sobe para 3e-5.
            if l.dirigida {
                l.quebra.probabilidade = 3e-5;
            }
        }
        c
    };
    let agua_livre = rodar(cfg(1.0), 3000);
    let seca = rodar(cfg(0.4), 3000);
    let (a, s) = (
        contagem(&agua_livre, "fosfodiester")[1],
        contagem(&seca, "fosfodiester")[1],
    );
    assert!(a > 3 * s.max(1), "água livre {a} vs seca {s}");
}

#[test]
fn ligacoes_respeitam_valencia_simetria_e_nao_fecham_ciclos() {
    let m = rodar(
        bancada(
            0.2,
            150.0,
            &[
                ("CMP", 150),
                ("UMP", 150),
                ("glicina", 150),
                ("alanina", 150),
                ("acido_graxo", 50),
            ],
        ),
        4000,
    );
    let q = m.quimica.as_ref().unwrap();
    assert!(contagem(&m, "fosfodiester")[0] > 0 && contagem(&m, "peptidica")[0] > 0);
    for i in 0..m.p.len() {
        let l = q.lig[i];
        let n = ligacoes::quantas(l);
        assert!(
            n <= q.tab.valencia[m.p.tipo[i] as usize],
            "valência excedida em {i}"
        );
        for &j in &l {
            if j != NENHUMA {
                assert!(
                    ligacoes::ligadas(&q.lig, j as usize, i),
                    "ligação assimétrica {i}-{j}"
                );
                assert!(q.tab.ligacao(m.p.tipo[i], m.p.tipo[j as usize]).is_some());
            }
        }
        if n > 0 {
            // Toda molécula é uma cadeia aberta: as pontas têm uma ligação só.
            let c = ligacoes::molecula(&q.lig, i);
            assert_eq!(ligacoes::quantas(q.lig[c[0]]), 1);
            assert_eq!(ligacoes::quantas(q.lig[*c.last().unwrap()]), 1);
        }
    }
}

#[test]
fn massa_se_conserva_com_ligacoes() {
    let m = rodar(
        bancada(
            0.3,
            150.0,
            &[
                ("CMP", 100),
                ("UMP", 100),
                ("glicina", 100),
                ("acido_graxo", 30),
            ],
        ),
        3000,
    );
    let mt = metricas::calcular(&m).unwrap();
    assert!(mt.ligacoes.iter().map(|c| c[0]).sum::<u64>() > 20);
    assert!(
        mt.erro_massa.abs() < 0.01,
        "erro de massa {}",
        mt.erro_massa
    );
}

#[test]
fn acidos_graxos_formam_agregados_com_as_caudas_por_dentro() {
    let m = rodar(bancada(1.0, 150.0, &[("acido_graxo", 400)]), 3000);
    let a = agregados::calcular(&m);
    assert_eq!(a.lipidios, 400);
    assert!(
        a.fracao_agregada > 0.6,
        "agregados: {:.2}",
        a.fracao_agregada
    );
    assert!(
        a.razao_cabeca_cauda > 1.5,
        "cabeças/caudas: {:.2}",
        a.razao_cabeca_cauda
    );
}
