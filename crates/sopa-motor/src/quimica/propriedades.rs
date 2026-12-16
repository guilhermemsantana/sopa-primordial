//! Forças não covalentes derivadas das propriedades das espécies.
//!
//! O laço de forças do Particle Life continua o mesmo; muda só de onde vêm os
//! números da matriz:
//!
//! - **Exclusão:** o núcleo repulsivo fica na soma dos raios (fração 1/alcance).
//! - **Eletrostática blindada:** cargas opostas se atraem, iguais se repelem,
//!   com alcance curto (a água salgada blinda as cargas).
//! - **Efeito hidrofóbico:** hidrofóbicas se atraem e são levemente repelidas
//!   pelas polares. Moléculas polares neutras só se excluem (solução ideal).

use super::config::ConfigQuimica;
use crate::regras::{Fisica, Interacao, Regras};

pub fn regras(cfg: &ConfigQuimica) -> Regras {
    let f = &cfg.forcas;
    let es = &cfg.especies;
    let matriz = es
        .iter()
        .map(|a| {
            es.iter()
                .map(|b| {
                    let eletro = -f.eletrostatica * a.carga * b.carga;
                    let (ha, hb) = (a.hidrofobicidade, b.hidrofobicidade);
                    let hidro = f.hidrofobica * ha.max(0.0) * hb.max(0.0)
                        - f.repulsao_hidrofobica_polar
                            * (ha.max(0.0) * (-hb).max(0.0) + hb.max(0.0) * (-ha).max(0.0));
                    Interacao {
                        forca: (eletro + hidro).clamp(-1.0, 1.0),
                        raio: (a.raio + b.raio) * f.alcance,
                    }
                })
                .collect()
        })
        .collect();
    Regras {
        num_tipos: es.len() as u8,
        matriz,
        fisica: Fisica {
            dt: cfg.fisica.dt,
            meia_vida_atrito: cfg.fisica.meia_vida_atrito,
            fator_forca: cfg.fisica.fator_forca,
            raio_nucleo: 1.0 / f.alcance,
            temperatura: cfg.fisica.ruido,
        },
    }
}

/// Inércia de cada espécie: sqrt(massa / referência). Com o ruído dividido pela
/// inércia, a velocidade térmica fica proporcional a 1/sqrt(massa), como na
/// equipartição: moléculas pesadas são mais lentas, na proporção certa.
pub fn inercia(cfg: &ConfigQuimica) -> Vec<f32> {
    cfg.especies
        .iter()
        .map(|e| (e.massa / cfg.fisica.massa_referencia).sqrt())
        .collect()
}
