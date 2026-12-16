//! Cadeia de eventos encadeada por hash (event sourcing).
//!
//! Cada bloco guarda o hash do anterior, como num blockchain, mas sem consenso
//! nem mineração: há um único autor. Isso permite detectar qualquer alteração
//! ou corrupção do histórico.
//!
//! São gravados: `genese`, `regra`, `snapshot`, `checkpoint` (hash do estado
//! a cada N ticks), `encerramento` e `retomada`. Ramos entram mais tarde.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::Resultado;

/// Prefixo de domínio do hash de bloco, versionado.
const DOMINIO: &[u8] = b"SOPA-BLOCO-v1";

/// Tipos de bloco.
pub mod tipo {
    pub const GENESE: &str = "genese";
    pub const REGRA: &str = "regra";
    pub const SNAPSHOT: &str = "snapshot";
    pub const ENCERRAMENTO: &str = "encerramento";
    pub const RETOMADA: &str = "retomada";
    pub const CHECKPOINT: &str = "checkpoint";
}

/// Um bloco da cadeia.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bloco {
    pub indice: u64,
    pub ramo: String,
    pub tick: u64,
    /// Milissegundos desde a época Unix (só informativo; não afeta a simulação).
    pub timestamp_ms: i64,
    pub tipo: String,
    /// Bytes JSON exatamente como gravados (o hash cobre estes bytes).
    pub payload: Vec<u8>,
    pub hash_estado: Option<[u8; 32]>,
    pub hash_anterior: [u8; 32],
    pub versao_motor: String,
    pub hash: [u8; 32],
}

impl Bloco {
    /// Hash BLAKE3 sobre a codificação canônica de todos os campos (menos o próprio hash).
    pub fn calcular_hash(&self) -> [u8; 32] {
        let mut h = blake3::Hasher::new();
        let campo = |h: &mut blake3::Hasher, b: &[u8]| {
            h.update(&(b.len() as u64).to_le_bytes());
            h.update(b);
        };
        h.update(DOMINIO);
        h.update(&self.indice.to_le_bytes());
        campo(&mut h, self.ramo.as_bytes());
        h.update(&self.tick.to_le_bytes());
        h.update(&self.timestamp_ms.to_le_bytes());
        campo(&mut h, self.tipo.as_bytes());
        campo(&mut h, &self.payload);
        match &self.hash_estado {
            Some(e) => {
                h.update(&[1]);
                h.update(e);
            }
            None => {
                h.update(&[0]);
            }
        }
        h.update(&self.hash_anterior);
        campo(&mut h, self.versao_motor.as_bytes());
        *h.finalize().as_bytes()
    }
}

/// Linha do índice de snapshots.
#[derive(Clone, Debug, PartialEq)]
pub struct RegistroSnapshot {
    pub id: i64,
    pub tick: u64,
    /// Caminho relativo à pasta do universo.
    pub arquivo: String,
    /// Snapshots com rótulo ficam protegidos da política de retenção.
    pub fixado: bool,
    /// Índice do bloco `snapshot` correspondente na cadeia.
    pub bloco: u64,
}

/// Problema encontrado pelo verificador de integridade.
#[derive(Clone, Debug, PartialEq)]
pub struct Problema {
    pub indice: u64,
    pub descricao: String,
}

/// Conexão com `cadeia.sqlite`.
pub struct Cadeia {
    con: Connection,
}

fn agora_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn para_hash(v: Option<Vec<u8>>) -> Option<[u8; 32]> {
    v.and_then(|b| b.try_into().ok())
}

impl Cadeia {
    pub fn abrir(caminho: &Path) -> Resultado<Self> {
        let con = Connection::open(caminho)?;
        con.pragma_update(None, "journal_mode", "WAL")?;
        con.pragma_update(None, "synchronous", "FULL")?;
        con.execute_batch(
            "CREATE TABLE IF NOT EXISTS meta (
                chave TEXT PRIMARY KEY,
                valor TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS blocos (
                indice INTEGER PRIMARY KEY,
                ramo TEXT NOT NULL,
                tick INTEGER NOT NULL,
                timestamp_ms INTEGER NOT NULL,
                tipo TEXT NOT NULL,
                payload BLOB NOT NULL,
                hash_estado BLOB,
                hash_anterior BLOB NOT NULL,
                versao_motor TEXT NOT NULL,
                hash BLOB NOT NULL
            );
            CREATE INDEX IF NOT EXISTS blocos_ramo_tick ON blocos (ramo, tick);
            CREATE TABLE IF NOT EXISTS snapshots (
                id INTEGER PRIMARY KEY,
                ramo TEXT NOT NULL,
                tick INTEGER NOT NULL,
                arquivo TEXT NOT NULL,
                rotulo TEXT,
                hash_estado BLOB NOT NULL,
                bloco INTEGER NOT NULL,
                bytes INTEGER NOT NULL,
                fixado INTEGER NOT NULL DEFAULT 0,
                criado_em_ms INTEGER NOT NULL
            );",
        )?;
        con.execute(
            "INSERT OR IGNORE INTO meta (chave, valor) VALUES ('versao_esquema', ?1)",
            params![crate::VERSAO_FORMATO.to_string()],
        )?;
        Ok(Self { con })
    }

    fn ler_bloco(linha: &rusqlite::Row) -> rusqlite::Result<Bloco> {
        Ok(Bloco {
            indice: linha.get::<_, i64>(0)? as u64,
            ramo: linha.get(1)?,
            tick: linha.get::<_, i64>(2)? as u64,
            timestamp_ms: linha.get(3)?,
            tipo: linha.get(4)?,
            payload: linha.get(5)?,
            hash_estado: para_hash(linha.get(6)?),
            hash_anterior: para_hash(Some(linha.get(7)?)).unwrap_or([0; 32]),
            versao_motor: linha.get(8)?,
            hash: para_hash(Some(linha.get(9)?)).unwrap_or([0; 32]),
        })
    }

    const COLUNAS: &'static str = "indice, ramo, tick, timestamp_ms, tipo, payload, hash_estado, hash_anterior, versao_motor, hash";

    /// Último bloco gravado (de qualquer ramo).
    pub fn ultimo(&self) -> Resultado<Option<Bloco>> {
        Ok(self
            .con
            .query_row(
                &format!(
                    "SELECT {} FROM blocos ORDER BY indice DESC LIMIT 1",
                    Self::COLUNAS
                ),
                [],
                Self::ler_bloco,
            )
            .optional()?)
    }

    /// Anexa um bloco numa transação. Devolve o bloco gravado.
    pub fn anexar(
        &mut self,
        ramo: &str,
        tick: u64,
        tipo: &str,
        payload: &impl Serialize,
        hash_estado: Option<[u8; 32]>,
    ) -> Resultado<Bloco> {
        let tx = self.con.transaction()?;
        let anterior: Option<(i64, Vec<u8>)> = tx
            .query_row(
                "SELECT indice, hash FROM blocos ORDER BY indice DESC LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let (indice, hash_anterior) = match anterior {
            Some((i, h)) => ((i + 1) as u64, para_hash(Some(h)).unwrap_or([0; 32])),
            None => (0, [0; 32]),
        };
        let mut bloco = Bloco {
            indice,
            ramo: ramo.to_string(),
            tick,
            timestamp_ms: agora_ms(),
            tipo: tipo.to_string(),
            payload: serde_json::to_vec(payload)?,
            hash_estado,
            hash_anterior,
            versao_motor: sopa_motor::VERSAO_MOTOR.to_string(),
            hash: [0; 32],
        };
        bloco.hash = bloco.calcular_hash();
        tx.execute(
            &format!(
                "INSERT INTO blocos ({}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                Self::COLUNAS
            ),
            params![
                bloco.indice as i64,
                bloco.ramo,
                bloco.tick as i64,
                bloco.timestamp_ms,
                bloco.tipo,
                bloco.payload,
                bloco.hash_estado.map(|h| h.to_vec()),
                bloco.hash_anterior.to_vec(),
                bloco.versao_motor,
                bloco.hash.to_vec(),
            ],
        )?;
        tx.commit()?;
        Ok(bloco)
    }

    /// Blocos de um tipo, num ramo, com índice maior que `apos`, em ordem de índice.
    pub fn blocos_apos(&self, ramo: &str, tipo: &str, apos: u64) -> Resultado<Vec<Bloco>> {
        let mut st = self.con.prepare(&format!(
            "SELECT {} FROM blocos WHERE ramo = ?1 AND tipo = ?2 AND indice > ?3 ORDER BY indice",
            Self::COLUNAS
        ))?;
        let v = st
            .query_map(params![ramo, tipo, apos as i64], Self::ler_bloco)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    /// Recalcula todos os hashes e o encadeamento. Lista vazia = cadeia íntegra.
    pub fn verificar(&self) -> Resultado<Vec<Problema>> {
        let mut st = self.con.prepare(&format!(
            "SELECT {} FROM blocos ORDER BY indice",
            Self::COLUNAS
        ))?;
        let blocos = st.query_map([], Self::ler_bloco)?;
        let mut problemas = Vec::new();
        let mut anterior: Option<Bloco> = None;
        for b in blocos {
            let b = b?;
            if b.calcular_hash() != b.hash {
                problemas.push(Problema {
                    indice: b.indice,
                    descricao: "hash do bloco não confere: conteúdo alterado".into(),
                });
            }
            let esperado = anterior.as_ref().map(|a| a.hash).unwrap_or([0; 32]);
            if b.hash_anterior != esperado {
                problemas.push(Problema {
                    indice: b.indice,
                    descricao: "hash_anterior não aponta para o bloco anterior".into(),
                });
            }
            if let Some(a) = &anterior
                && b.indice != a.indice + 1
            {
                problemas.push(Problema {
                    indice: b.indice,
                    descricao: format!("índice salta de {} para {}", a.indice, b.indice),
                });
            }
            anterior = Some(b);
        }
        Ok(problemas)
    }

    /// Registra um snapshot no índice.
    #[allow(clippy::too_many_arguments)]
    pub fn registrar_snapshot(
        &self,
        ramo: &str,
        tick: u64,
        arquivo: &str,
        rotulo: Option<&str>,
        hash_estado: &[u8; 32],
        bloco: u64,
        bytes: u64,
    ) -> Resultado<()> {
        self.con.execute(
            "INSERT INTO snapshots (ramo, tick, arquivo, rotulo, hash_estado, bloco, bytes, fixado, criado_em_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                ramo,
                tick as i64,
                arquivo,
                rotulo,
                hash_estado.to_vec(),
                bloco as i64,
                bytes as i64,
                rotulo.is_some() as i64,
                agora_ms()
            ],
        )?;
        Ok(())
    }

    /// Snapshots de um ramo, do mais recente para o mais antigo.
    pub fn snapshots(&self, ramo: &str) -> Resultado<Vec<RegistroSnapshot>> {
        let mut st = self.con.prepare(
            "SELECT id, tick, arquivo, fixado, bloco FROM snapshots WHERE ramo = ?1 ORDER BY bloco DESC",
        )?;
        let v = st
            .query_map(params![ramo], |r| {
                Ok(RegistroSnapshot {
                    id: r.get(0)?,
                    tick: r.get::<_, i64>(1)? as u64,
                    arquivo: r.get(2)?,
                    fixado: r.get::<_, i64>(3)? != 0,
                    bloco: r.get::<_, i64>(4)? as u64,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(v)
    }

    /// Algum snapshot registrado ainda aponta para este arquivo?
    pub fn arquivo_em_uso(&self, arquivo: &str) -> Resultado<bool> {
        let n: i64 = self.con.query_row(
            "SELECT COUNT(*) FROM snapshots WHERE arquivo = ?1",
            params![arquivo],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    pub fn remover_snapshot(&self, id: i64) -> Resultado<()> {
        self.con
            .execute("DELETE FROM snapshots WHERE id = ?1", params![id])?;
        Ok(())
    }

    /// Acesso direto à conexão (testes e ferramentas).
    pub fn conexao(&self) -> &Connection {
        &self.con
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn cadeia_integra_e_corrupcao_detectada() {
        let dir = tempfile::tempdir().unwrap();
        let mut c = Cadeia::abrir(&dir.path().join("cadeia.sqlite")).unwrap();
        c.anexar(
            "principal",
            0,
            tipo::GENESE,
            &serde_json::json!({"semente": 1}),
            Some([7; 32]),
        )
        .unwrap();
        c.anexar(
            "principal",
            10,
            tipo::REGRA,
            &serde_json::json!({"x": 1}),
            None,
        )
        .unwrap();
        c.anexar(
            "principal",
            20,
            tipo::ENCERRAMENTO,
            &serde_json::json!({}),
            Some([8; 32]),
        )
        .unwrap();
        assert!(c.verificar().unwrap().is_empty());

        // Adultera o payload do bloco 1.
        c.conexao()
            .execute(
                "UPDATE blocos SET payload = ?1 WHERE indice = 1",
                params![b"{\"x\":2}".to_vec()],
            )
            .unwrap();
        let p = c.verificar().unwrap();
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].indice, 1);
    }
}
