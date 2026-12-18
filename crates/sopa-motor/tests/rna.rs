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
    // As taxas da configuração já separam bem a ligação livre (lenta) da
    // ligação por molde (rápida).
    bancada(298.0, molde, 30, 150)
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
    // Certa: trecho do complemento com no máximo uma letra trocada.
    let certos = novas.iter().filter(|s| quase_trecho(s, &comp)).count();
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

// ---------------------------------------------------------------------------
// Etapa 3b: ribozimas e linhagens
// ---------------------------------------------------------------------------

use sopa_motor::quimica::dobramento;

/// Grampo com haste G–C de 4 pares e laço GAAA: ligase.
const LIGASE: &str = "GGGCGAAAGCCC";
/// Mesmas letras, laço sem GAAA: inativa.
const INATIVA: &str = "GGGCAGAAGCCC";

fn com_fitas(mut cfg: ConfigQuimica, nome: &str, seq: &str, copias: u32) -> ConfigQuimica {
    let nomes = |l: char| match l {
        'A' => "AMP",
        'G' => "GMP",
        'C' => "CMP",
        _ => "UMP",
    };
    cfg.compostos.push(Composto {
        nome: nome.into(),
        rotulo: nome.into(),
        contas: seq.chars().map(|l| nomes(l).to_string()).collect(),
        justificativa: "teste".into(),
    });
    cfg.inicial.push(Inicial {
        especie: nome.into(),
        quantidade: copias,
        zona: "tudo".into(),
    });
    cfg
}

#[test]
fn motivo_da_ligase_so_na_fita_ativa() {
    let cfg = ConfigQuimica::de_toml(TERRA).unwrap();
    let motivos: Vec<dobramento::Motivo> = cfg
        .ribozimas
        .iter()
        .map(|r| dobramento::Motivo {
            motivo: dobramento::letras(&r.motivo).unwrap(),
            haste_min: r.haste_min as usize,
        })
        .collect();
    let ativa = dobramento::letras(LIGASE).unwrap();
    let inativa = dobramento::letras(INATIVA).unwrap();
    assert_eq!(dobramento::atividade(&ativa, &motivos), Some(0));
    assert_eq!(dobramento::atividade(&inativa, &motivos), None);
}

/// Bancada pequena (36 células) com moldes e muitas fitas `rib`: a ligase age
/// na própria célula, então precisa estar perto dos moldes.
fn bancada_ligase(rib: &str) -> ConfigQuimica {
    // Taxas do mundo padrão: a cópia é lenta e a ligase faz diferença.
    let mut cfg = com_fitas(bancada(298.0, "GCAUGCAUGC", 15, 150), "rib", rib, 80);
    cfg.mundo.largura = 150.0;
    cfg.mundo.altura = 150.0;
    cfg
}

#[test]
fn ligase_acelera_a_copia() {
    // Mesmas fitas nos dois mundos; só muda se a ligase age (fator 10 ou 1).
    let com = rodar(bancada_ligase(LIGASE), 3000);
    let mut cfg = bancada_ligase(LIGASE);
    cfg.ribozimas[0].fator = 1.0;
    let sem = rodar(cfg, 3000);
    let n = |m: &Mundo| m.quimica.as_ref().unwrap().estado.pareamento.ligacoes_molde;
    println!("cópias com ligase {} sem {}", n(&com), n(&sem));
    assert!(
        n(&com) as f64 > 1.3 * n(&sem) as f64,
        "com {} sem {}",
        n(&com),
        n(&sem)
    );
    // Fita sem o motivo: nenhuma célula com ligase.
    let m = rodar(bancada_ligase(INATIVA), 10);
    assert!(
        m.quimica
            .as_ref()
            .unwrap()
            .tab
            .contagem_ribo
            .iter()
            .all(|&v| v == 0)
    );
}

/// Roda com ciclos térmicos (como uma PCR): `frio` ticks a 298 K e `quente`
/// ticks a `t_quente`. O calor separa a cópia do molde.
fn rodar_ciclos(cfg: ConfigQuimica, ticks: u64, frio: u64, quente: u64, t_quente: f32) -> Mundo {
    let mut m = Mundo::quimico(cfg).expect("mundo");
    for t in 0..ticks {
        let temp = if t % (frio + quente) < frio {
            298.0
        } else {
            t_quente
        };
        m.quimica.as_mut().unwrap().amb.temperatura.fill(temp);
        m.passo();
    }
    m
}

#[test]
fn linhagens_registram_quem_copiou_quem() {
    // Sem grampos e diferente do próprio complemento.
    let molde = "GAAGACAGUC";
    // Fitas duram muito (hidrólise lenta): sem reciclagem, a bancada precisa
    // de mais nucleotídeos soltos para as cópias.
    let cfg = bancada(298.0, molde, 30, 600);
    let m = rodar_ciclos(cfg, 12000, 1500, 100, 345.0);
    let lin = &m.quimica.as_ref().unwrap().estado.linhagens;
    let raizes: Vec<_> = lin.registros.iter().filter(|r| r.pai.is_none()).collect();
    let filhos: Vec<_> = lin.registros.iter().filter(|r| r.pai.is_some()).collect();
    let gmax = lin
        .familias
        .iter()
        .map(|f| f.geracao_max)
        .max()
        .unwrap_or(0);
    println!(
        "registros {} raízes {} filhos {} geração máx {gmax}",
        lin.registros.len(),
        raizes.len(),
        filhos.len(),
    );
    for f in filhos.iter().take(8) {
        let pai = lin.registro(f.pai.unwrap()).unwrap();
        println!(
            "  {} (g{}) <- {} (g{})",
            f.sequencia, f.geracao, pai.sequencia, pai.geracao
        );
    }
    assert!(raizes.iter().any(|r| r.sequencia == molde));
    let copias = filhos.iter().filter(|f| !f.variante).count();
    assert!(copias >= 3, "poucas cópias registradas: {copias}");
    for f in &filhos {
        let pai = lin.registro(f.pai.unwrap()).unwrap();
        // Variante: a cópia que mudou depois de pronta fica na geração do pai.
        assert_eq!(f.geracao, pai.geracao + u32::from(!f.variante));
        assert_eq!(f.familia, pai.familia);
    }
    // A maioria das cópias de primeira geração da raiz é um trecho do
    // complemento dela, com no máximo um erro de cópia.
    let raiz = raizes.iter().find(|r| r.sequencia == molde).unwrap();
    let g1: Vec<_> = filhos
        .iter()
        .filter(|f| f.pai == Some(raiz.id) && !f.variante)
        .collect();
    let comp = complemento(molde);
    let certas = g1
        .iter()
        .filter(|f| quase_trecho(&f.sequencia, &comp))
        .count();
    assert!(certas * 2 >= g1.len(), "{certas}/{}", g1.len());
}

/// `s` é um trecho de `alvo` com no máximo uma letra trocada.
fn quase_trecho(s: &str, alvo: &str) -> bool {
    let (s, alvo) = (s.as_bytes(), alvo.as_bytes());
    s.len() <= alvo.len()
        && alvo
            .windows(s.len())
            .any(|w| w.iter().zip(s).filter(|(a, b)| a != b).count() <= 1)
}

/// Diagnóstico de calibração: bancada que imita uma poça (ciclos de calor)
/// semeada com ligases. `CICLO=ticks,frio,quente,t_quente` e `T_FRIO`.
#[test]
#[ignore]
fn diagnostico_replicadores() {
    let v = |k: &str, d: f32| {
        std::env::var(k)
            .ok()
            .and_then(|x| x.parse().ok())
            .unwrap_or(d)
    };
    let ticks = v("TICKS", 20000.0) as u64;
    let (frio, quente, tq, tf) = (
        v("FRIO", 1200.0) as u64,
        v("QUENTE", 600.0) as u64,
        v("TQ", 345.0),
        v("TF", 315.0),
    );
    let semente = std::env::var("SEED").unwrap_or(LIGASE.into());
    let mut cfg = com_fitas(
        bancada(tf, "GCAUGCAUGC", 0, v("MONO", 200.0) as u32),
        "rib",
        &semente,
        v("RIB", 60.0) as u32,
    );
    cfg.inicial.retain(|i| i.especie != "molde");
    let k = cfg.ligacoes.iter().position(|l| l.dirigida).unwrap();
    cfg.ligacoes[k].formacao.as_mut().unwrap().probabilidade *= v("FORM", 1.0);
    cfg.ligacoes[k].quebra.probabilidade *= v("HIDR", 1.0);
    cfg.pareamento.as_mut().unwrap().fator_molde *= v("FMOLDE", 1.0);
    cfg.pareamento.as_mut().unwrap().extensao_molde = v("EXT", 0.0) as u32;
    if let Some(g) = cfg.pareamento.as_mut().unwrap().grampo.as_mut() {
        g.fusao = v("FUSAO", g.fusao);
    }
    if let Some(l) = cfg.linhagens.as_mut() {
        l.fracao_minima = v("FRAC", l.fracao_minima);
        l.comprimento_minimo = v("CMIN", l.comprimento_minimo as f32) as u32;
    }
    let inj = v("INJ", 0.0);
    if inj > 0.0 {
        for e in ["AMP", "GMP", "CMP", "UMP"] {
            cfg.injecoes.push(sopa_motor::quimica::config::Injecao {
                especie: e.into(),
                zona: "uniforme".into(),
                taxa: inj,
                justificativa: "bancada".into(),
            });
        }
    }
    let mut m = Mundo::quimico(cfg).unwrap();
    for t in 0..ticks {
        let temp = if t % (frio + quente) < frio { tf } else { tq };
        m.quimica.as_mut().unwrap().amb.temperatura.fill(temp);
        m.passo();
        if (t + 1) % 2000 == 0 {
            let q = m.quimica.as_ref().unwrap();
            let lin = &q.estado.linhagens;
            let mut seqs = std::collections::BTreeMap::new();
            for i in 0..m.p.len() {
                if m.p.tipo[i] != u8::MAX
                    && q.lig[i][ligacoes::ANTERIOR] == NENHUMA
                    && q.lig[i][ligacoes::SEGUINTE] != NENHUMA
                {
                    let s = q.sequencia(&m.p, i);
                    if s.len() >= 6 {
                        *seqs.entry(s).or_insert(0) += 1;
                    }
                }
            }
            let mut top: Vec<_> = seqs.into_iter().collect();
            top.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
            top.truncate(6);
            let ativas = q
                .tab
                .contagem_ribo
                .iter()
                .take(q.tab.num_celulas)
                .filter(|&&x| x > 0)
                .count();
            let gmax = lin.familias.iter().map(|f| (f.geracao_max, f.vivas)).max();
            let mut por_ger = [(0u32, 0u32); 5];
            for r in &lin.registros {
                let g = (r.geracao as usize).min(4);
                por_ger[g].0 += 1;
                por_ger[g].1 += r.vivas;
            }
            println!("   (registros, vivas) por geração: {por_ger:?}");
            if std::env::var("G").is_ok() {
                for r in lin.registros.iter().filter(|r| r.geracao >= 1).take(40) {
                    println!(
                        "     g{} {} var={} vivas {} pai {:?}",
                        r.geracao,
                        r.sequencia,
                        r.variante,
                        r.vivas,
                        r.pai
                            .and_then(|p| lin.registro(p))
                            .map(|x| x.sequencia.clone())
                    );
                }
            }
            println!(
                "t {} | molde {} | ligases ativas {ativas} | registros {} famílias {} | (gmax,vivas) {gmax:?} | transição {:?}\n   {top:?}",
                t + 1,
                q.estado.pareamento.ligacoes_molde,
                lin.registros.len(),
                lin.familias.len(),
                lin.transicao
            );
        }
    }
}
