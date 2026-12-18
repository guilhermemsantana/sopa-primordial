//! Etapa 3: sequência, pareamento de bases e cópia por molde.

use sopa_motor::quimica::config::{Composto, Inicial, ModoAmbiente, Zona};
use sopa_motor::quimica::ligacoes::{self, NENHUMA};
use sopa_motor::{ConfigQuimica, Mundo};

const TERRA: &str = include_str!("../../../config/terra-primitiva-2d.toml");

/// Bancada: zona uniforme de água a `temperatura`, com moldes e monômeros.
fn bancada(temperatura: f32, molde: &str, copias: u32, monomeros: u32) -> ConfigQuimica {
    let mut c = ConfigQuimica::de_toml(TERRA).expect("terra-primitiva-2d.toml válido");
    c.mundo.largura = 300.0;
    c.mundo.altura = 300.0;
    c.ambiente.modo = ModoAmbiente::Uniforme;
    c.ambiente.zonas.insert(
        "uniforme".into(),
        Zona {
            agua: 1.0,
            temperatura,
            uv: 0.0,
            adsorcao: Default::default(),
        },
    );
    c.energia.fixa = Some(100.0);
    c.injecoes.clear();
    c.escapes.clear();
    c.sumidouros.clear();
    let nomes = |l: char| match l {
        'A' => "AMP",
        'G' => "GMP",
        'C' => "CMP",
        _ => "UMP",
    };
    c.compostos.push(Composto {
        nome: "molde".into(),
        rotulo: "molde".into(),
        contas: molde.chars().map(|l| nomes(l).to_string()).collect(),
        justificativa: "teste".into(),
    });
    c.inicial = vec![Inicial {
        especie: "molde".into(),
        quantidade: copias,
        zona: "tudo".into(),
    }];
    for e in ["AMP", "GMP", "CMP", "UMP"] {
        c.inicial.push(Inicial {
            especie: e.into(),
            quantidade: monomeros,
            zona: "tudo".into(),
        });
    }
    c.inicial.push(Inicial {
        especie: "Mg".into(),
        quantidade: 200,
        zona: "tudo".into(),
    });
    c
}

fn rodar(cfg: ConfigQuimica, ticks: u64) -> Mundo {
    let mut m = Mundo::quimico(cfg).expect("mundo");
    for _ in 0..ticks {
        m.passo();
    }
    m
}

fn complemento(s: &str) -> String {
    s.chars()
        .rev()
        .map(|c| match c {
            'A' => 'U',
            'U' => 'A',
            'G' => 'C',
            _ => 'G',
        })
        .collect()
}

#[test]
fn fitas_injetadas_tem_sentido_e_sequencia() {
    let m = rodar(bancada(298.0, "GGCAU", 5, 0), 1);
    let q = m.quimica.as_ref().unwrap();
    let mut vistas = 0;
    for i in 0..m.p.len() {
        if q.lig[i][ligacoes::ANTERIOR] == NENHUMA && q.lig[i][ligacoes::SEGUINTE] != NENHUMA {
            assert_eq!(q.sequencia(&m.p, i), "GGCAU");
            vistas += 1;
        }
    }
    assert_eq!(vistas, 5);
}

/// Bancada só com cópia guiada: a ligação livre fica 100x mais rara e o fator
/// do molde 100x maior, então a taxa guiada é a mesma do mundo padrão.
fn bancada_copia(molde: &str) -> ConfigQuimica {
    let mut cfg = bancada(298.0, molde, 30, 150);
    let k = cfg.ligacoes.iter().position(|l| l.dirigida).unwrap();
    cfg.ligacoes[k].formacao.as_mut().unwrap().probabilidade *= 0.01;
    cfg.pareamento.as_mut().unwrap().fator_molde *= 100.0;
    cfg
}

/// Fitas novas (≥ 3 letras, diferentes do molde), da ponta 5' para a 3'.
fn fitas_novas(m: &Mundo, molde: &str) -> Vec<String> {
    let q = m.quimica.as_ref().unwrap();
    (0..m.p.len())
        .filter(|&i| {
            let l = q.lig[i];
            l[ligacoes::ANTERIOR] == NENHUMA && l[ligacoes::SEGUINTE] != NENHUMA
        })
        .map(|i| q.sequencia(&m.p, i))
        .filter(|s| s.len() >= 3 && s != molde)
        .collect()
}

#[test]
fn molde_guia_copias_complementares() {
    let molde = "GCAUGCAU";
    let m = rodar(bancada_copia(molde), 4000);
    let cp = &m.quimica.as_ref().unwrap().estado.pareamento;
    // Fidelidade por ligação: as duas letras novas em par Watson–Crick.
    let fiel = cp.ligacoes_molde_corretas as f64 / cp.ligacoes_molde.max(1) as f64;
    let comp = complemento(molde);
    let novas = fitas_novas(&m, molde);
    let certos = novas.iter().filter(|s| comp.contains(s.as_str())).count();
    println!(
        "pares {} soltos {} molde {} fiel {fiel:.3} fitas {} certas {certos}",
        cp.formados,
        cp.soltos,
        cp.ligacoes_molde,
        novas.len()
    );
    assert!(cp.ligacoes_molde > 50, "poucas ligações por molde");
    // ~0,84 por ligação ≈ 8% de erro por letra (oscilante G–U conta como erro),
    // na faixa da cópia sem enzima medida em laboratório.
    assert!(fiel > 0.75, "fidelidade {fiel}");
    assert!(
        novas.len() >= 5 && certos * 2 >= novas.len(),
        "{certos}/{}",
        novas.len()
    );
}

#[test]
fn duas_rodadas_restauram_o_original() {
    let original = "GCAUGCAU";
    let comp = complemento(original);
    let m = rodar(bancada_copia(original), 4000);
    // A cópia mais longa e correta da primeira rodada vira o molde da segunda.
    let copia = fitas_novas(&m, original)
        .into_iter()
        .filter(|s| comp.contains(s.as_str()))
        .max_by_key(|s| s.len())
        .expect("ao menos uma cópia correta");
    assert!(copia.len() >= 4, "cópia curta demais: {copia}");
    let m2 = rodar(bancada_copia(&copia), 4000);
    let novas = fitas_novas(&m2, &copia);
    let certos = novas
        .iter()
        .filter(|s| original.contains(s.as_str()))
        .count();
    println!(
        "molde {copia}: fitas {} trechos do original {certos}",
        novas.len()
    );
    assert!(
        certos >= 3 && certos * 2 >= novas.len(),
        "{certos}/{}",
        novas.len()
    );
}

#[test]
fn calor_separa_duplas() {
    let molde = "GCGCGCGC";
    let frio = rodar(bancada(290.0, molde, 30, 150), 2500);
    let quente = rodar(bancada(370.0, molde, 30, 150), 2500);
    let pareadas = |m: &Mundo| {
        m.quimica
            .as_ref()
            .unwrap()
            .par
            .iter()
            .filter(|&&v| v != NENHUMA)
            .count()
    };
    let (f, q) = (pareadas(&frio), pareadas(&quente));
    println!("pareadas: frio {f}, quente {q}");
    assert!(f > 3 * q.max(1), "frio {f} quente {q}");
}

#[test]
#[ignore]
fn diagnostico_pares() {
    let m = rodar(bancada(298.0, "GCAUGCAU", 30, 150), 1500);
    let q = m.quimica.as_ref().unwrap();
    let cfg = q.config();
    let mut cont = std::collections::BTreeMap::new();
    for i in 0..m.p.len() {
        let j = q.par[i];
        if j != NENHUMA && (j as usize) > i {
            let a = &cfg.especies[m.p.tipo[i] as usize].nome;
            let b = &cfg.especies[m.p.tipo[j as usize] as usize].nome;
            let mut k = [a.clone(), b.clone()];
            k.sort();
            *cont.entry(k.join("-")).or_insert(0) += 1;
        }
    }
    println!("{cont:?}");
}
