//! Hash do estado: BLAKE3 sobre uma codificação canônica.
//!
//! O mesmo valor é usado nos checkpoints da cadeia, nos snapshots e nos testes
//! de determinismo. Qualquer bit diferente em qualquer partícula muda o hash.

use crate::mundo::Mundo;

/// Prefixo de domínio, versionado: mudar a codificação exige mudar a versão.
const DOMINIO: &[u8] = b"SOPA-ESTADO-v1";

pub fn hash_estado(m: &Mundo) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(DOMINIO);
    h.update(&[2]); // dimensão gravada desde a v1; 3D é marcado abaixo
    let config = serde_json::to_vec(&m.config).expect("config serializável");
    h.update(&(config.len() as u64).to_le_bytes());
    h.update(&config);
    let regras = serde_json::to_vec(&m.regras).expect("regras serializáveis");
    h.update(&(regras.len() as u64).to_le_bytes());
    h.update(&regras);
    h.update(&m.tick.to_le_bytes());
    h.update(&m.proximo_id.to_le_bytes());
    h.update(&m.epoca_layout.to_le_bytes());
    let p = &m.p;
    h.update(&(p.len() as u64).to_le_bytes());
    for v in &p.id {
        h.update(&v.to_le_bytes());
    }
    h.update(&p.tipo);
    for col in [&p.x, &p.y, &p.vx, &p.vy, &p.massa, &p.energia] {
        for v in col.iter() {
            h.update(&v.to_bits().to_le_bytes());
        }
    }
    for v in &p.idade {
        h.update(&v.to_le_bytes());
    }
    // Profundidade só entra em mundos 3D, para não mudar o hash dos 2D.
    if m.config.profundidade > 0.0 {
        h.update(b"3D");
        for col in [&p.z, &p.vz] {
            for v in col.iter() {
                h.update(&v.to_bits().to_le_bytes());
            }
        }
    }
    if let Some(q) = &m.quimica {
        h.update(b"QUIMICA");
        let estado = serde_json::to_vec(&q.estado).expect("estado serializável");
        h.update(&(estado.len() as u64).to_le_bytes());
        h.update(&estado);
        for v in &q.energia {
            h.update(&v.to_bits().to_le_bytes());
        }
        // Ligações só entram se existirem, para não mudar o hash de mundos sem elas.
        if q.lig
            .iter()
            .any(|l| l[0] != crate::quimica::ligacoes::NENHUMA)
        {
            h.update(b"LIGACOES");
            h.update(&(q.lig.len() as u64).to_le_bytes());
            for l in &q.lig {
                h.update(&l[0].to_le_bytes());
                h.update(&l[1].to_le_bytes());
            }
        }
        // Linhagens das partículas, só se existirem.
        if q.origem
            .iter()
            .any(|&o| o != crate::quimica::linhagens::SEM_ORIGEM)
        {
            h.update(b"ORIGEM");
            h.update(&(q.origem.len() as u64).to_le_bytes());
            for o in &q.origem {
                h.update(&o[0].to_le_bytes());
                h.update(&o[1].to_le_bytes());
            }
        }
        // Pares de bases, também só se existirem.
        if q.par
            .iter()
            .any(|&v| v != crate::quimica::ligacoes::NENHUMA)
        {
            h.update(b"PARES");
            h.update(&(q.par.len() as u64).to_le_bytes());
            for v in &q.par {
                h.update(&v.to_le_bytes());
            }
        }
    }
    *h.finalize().as_bytes()
}

/// Representação hexadecimal de um hash.
pub fn hex(hash: &[u8; 32]) -> String {
    blake3::Hash::from_bytes(*hash).to_hex().to_string()
}
