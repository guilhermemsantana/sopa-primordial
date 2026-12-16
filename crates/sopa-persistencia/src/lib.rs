//! # sopa-persistencia
//!
//! Tudo que um universo grava em disco fica numa pasta própria:
//!
//! ```text
//! worlds/<nome>/
//!   mundo.toml            nome, versão do formato, ramo ativo, política de snapshots
//!   cadeia.sqlite         blocos (cadeia encadeada por hash) e índice de snapshots
//!   snapshots/<ramo>/<tick>-<hash8>.sopa.zst
//!   .trava                lock: impede dois servidores no mesmo mundo
//! ```
//!
//! - [`cadeia`]: event sourcing com blocos encadeados por BLAKE3.
//! - [`snapshot`]: estado completo comprimido com zstd, em formato versionado.
//! - [`universo`]: a pasta do mundo, criação, abertura e retomada.

pub mod cadeia;
pub mod snapshot;
pub mod universo;

/// Versão do formato em disco (pasta, banco e snapshots).
pub const VERSAO_FORMATO: u16 = 5;

#[derive(Debug, thiserror::Error)]
pub enum Erro {
    #[error("E/S: {0}")]
    Io(#[from] std::io::Error),
    #[error("SQLite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("mundo.toml inválido: {0}")]
    Toml(String),
    #[error("snapshot inválido: {0}")]
    Snapshot(String),
    #[error("o mundo já está aberto por outro processo ({0})")]
    Travado(String),
    #[error("{0}")]
    Outro(String),
}

pub type Resultado<T> = Result<T, Erro>;

/// Grava um arquivo de forma atômica: escreve em `*.tmp`, faz fsync e renomeia.
pub fn escrever_atomico(caminho: &std::path::Path, dados: &[u8]) -> Resultado<()> {
    use std::io::Write;
    let tmp = caminho.with_extension(format!(
        "{}.tmp",
        caminho.extension().and_then(|e| e.to_str()).unwrap_or("")
    ));
    {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(dados)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, caminho)?;
    if let Some(pai) = caminho.parent() {
        // fsync do diretório garante que o rename sobreviva a uma queda.
        if let Ok(d) = std::fs::File::open(pai) {
            let _ = d.sync_all();
        }
    }
    Ok(())
}
