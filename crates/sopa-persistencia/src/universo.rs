//! A pasta de um universo: criação, abertura, retomada e encerramento.

use std::fs::File;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sopa_motor::{Evento, Mundo};

use crate::cadeia::{Bloco, Cadeia, tipo};
use crate::{Erro, Resultado, VERSAO_FORMATO, escrever_atomico, snapshot};

/// Ramo único do MVP (ramos alternativos entram na fase 5).
pub const RAMO_PRINCIPAL: &str = "principal";

/// Política de snapshots automáticos.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PoliticaSnapshots {
    /// Intervalo entre snapshots automáticos, em segundos reais.
    pub a_cada_segundos: u64,
    /// Quantos snapshots automáticos manter (os com rótulo nunca são apagados).
    pub manter_automaticos: usize,
    /// A cada quantos ticks gravar um checkpoint com o hash do estado.
    #[serde(default = "checkpoint_padrao")]
    pub checkpoint_a_cada_ticks: u64,
}

fn checkpoint_padrao() -> u64 {
    3_000
}

impl Default for PoliticaSnapshots {
    fn default() -> Self {
        Self {
            a_cada_segundos: 300,
            manter_automaticos: 10,
            checkpoint_a_cada_ticks: checkpoint_padrao(),
        }
    }
}

/// Conteúdo de `mundo.toml`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConfigUniverso {
    pub nome: String,
    pub versao_formato: u16,
    pub ramo_ativo: String,
    #[serde(default)]
    pub snapshots: PoliticaSnapshots,
}

/// Payload do bloco gênese: o suficiente para recriar o mundo do zero.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Genese {
    pub config: sopa_motor::ConfigMundo,
    pub regras: sopa_motor::Regras,
    pub num_particulas: u32,
    /// Configuração completa da química (mundos químicos). O mundo inicial é
    /// recriado dela, então o arquivo TOML original pode mudar sem efeito.
    #[serde(default)]
    pub quimica: Option<sopa_motor::ConfigQuimica>,
}

/// O que aconteceu ao abrir um universo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Retomada {
    /// Tick do snapshot carregado (`None` = recriado a partir da gênese).
    pub snapshot_tick: Option<u64>,
    /// Eventos reaplicados depois do snapshot.
    pub eventos_reaplicados: usize,
    /// O último encerramento foi limpo (Ctrl+C / SIGTERM)?
    pub encerramento_limpo: bool,
    pub tick: u64,
    /// Ticks de checkpoints cujo hash não bateu no replay (vazio = tudo certo).
    #[serde(default)]
    pub divergencias: Vec<u64>,
    /// Quantos checkpoints o replay conferiu.
    #[serde(default)]
    pub checkpoints_conferidos: usize,
}

/// Um universo aberto (com a trava de exclusividade).
pub struct Universo {
    pub pasta: PathBuf,
    pub config: ConfigUniverso,
    pub cadeia: Cadeia,
    _trava: File,
}

fn travar(pasta: &Path) -> Resultado<File> {
    let f = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(pasta.join(".trava"))?;
    f.try_lock()
        .map_err(|_| Erro::Travado(pasta.display().to_string()))?;
    Ok(f)
}

impl Universo {
    pub fn existe(pasta: &Path) -> bool {
        pasta.join("mundo.toml").exists()
    }

    /// Cria um universo novo a partir de um mundo recém-gerado (tick 0).
    pub fn criar(pasta: &Path, nome: &str, mundo: &Mundo) -> Resultado<Self> {
        if Self::existe(pasta) {
            return Err(Erro::Outro(format!(
                "já existe um universo em {}",
                pasta.display()
            )));
        }
        std::fs::create_dir_all(pasta)?;
        let trava = travar(pasta)?;
        let config = ConfigUniverso {
            nome: nome.to_string(),
            versao_formato: VERSAO_FORMATO,
            ramo_ativo: RAMO_PRINCIPAL.to_string(),
            snapshots: PoliticaSnapshots::default(),
        };
        let texto = toml::to_string_pretty(&config).map_err(|e| Erro::Toml(e.to_string()))?;
        escrever_atomico(&pasta.join("mundo.toml"), texto.as_bytes())?;
        let mut cadeia = Cadeia::abrir(&pasta.join("cadeia.sqlite"))?;
        let genese = Genese {
            config: mundo.config.clone(),
            regras: mundo.regras.clone(),
            num_particulas: mundo.p.len() as u32,
            quimica: mundo.quimica.as_ref().map(|q| q.estado.config.clone()),
        };
        cadeia.anexar(
            RAMO_PRINCIPAL,
            mundo.tick,
            tipo::GENESE,
            &genese,
            Some(mundo.hash()),
        )?;
        let mut u = Self {
            pasta: pasta.to_path_buf(),
            config,
            cadeia,
            _trava: trava,
        };
        u.salvar_snapshot(mundo, None)?;
        Ok(u)
    }

    /// Abre um universo e reconstrói o estado do ramo ativo:
    /// último snapshot + replay dos eventos gravados depois dele.
    pub fn abrir(pasta: &Path) -> Resultado<(Self, Mundo, Retomada)> {
        let trava = travar(pasta)?;
        let texto = std::fs::read_to_string(pasta.join("mundo.toml"))?;
        let config: ConfigUniverso =
            toml::from_str(&texto).map_err(|e| Erro::Toml(e.to_string()))?;
        if config.versao_formato > VERSAO_FORMATO {
            return Err(Erro::Outro(format!(
                "este universo usa o formato {}, mais novo que o suportado ({VERSAO_FORMATO})",
                config.versao_formato
            )));
        }
        let mut cadeia = Cadeia::abrir(&pasta.join("cadeia.sqlite"))?;
        let ramo = config.ramo_ativo.clone();
        let encerramento_limpo = cadeia
            .ultimo()?
            .map(|b| b.tipo == tipo::ENCERRAMENTO)
            .unwrap_or(false);

        // Snapshot mais recente que abre sem erro (um arquivo corrompido cai para o anterior).
        let mut base: Option<(Mundo, u64)> = None;
        for reg in cadeia.snapshots(&ramo)? {
            let caminho = pasta.join(&reg.arquivo);
            match std::fs::read(&caminho)
                .map_err(Erro::from)
                .and_then(|b| snapshot::decodificar(&b))
            {
                Ok((_, m)) => {
                    base = Some((m, reg.bloco));
                    break;
                }
                Err(e) => eprintln!("aviso: snapshot {} ignorado: {e}", caminho.display()),
            }
        }
        let snapshot_tick = base.as_ref().map(|(m, _)| m.tick);
        let (mut mundo, apos) = match base {
            Some(b) => b,
            None => {
                let payload: Vec<u8> = cadeia.conexao().query_row(
                    "SELECT payload FROM blocos WHERE tipo = 'genese' ORDER BY indice LIMIT 1",
                    [],
                    |r| r.get(0),
                )?;
                let g: Genese = serde_json::from_slice(&payload)?;
                let m = match g.quimica {
                    Some(cfg) => Mundo::quimico(cfg),
                    None => Mundo::novo(g.config, g.regras, g.num_particulas),
                }
                .map_err(|e| Erro::Outro(e.to_string()))?;
                (m, 0)
            }
        };

        // Replay: eventos gravados depois do snapshot, cada um no seu tick.
        // Checkpoints no caminho são conferidos: um hash diferente indica que
        // esta build não reproduz o histórico bit a bit (ex.: outro compilador).
        let eventos = cadeia.blocos_apos(&ramo, tipo::REGRA, apos)?;
        let mut checkpoints = cadeia.blocos_apos(&ramo, tipo::CHECKPOINT, apos)?;
        let ultimo_evento = eventos.last().map(|b| b.tick).unwrap_or(mundo.tick);
        checkpoints.retain(|c| c.tick <= ultimo_evento);
        let mut fila: Vec<&Bloco> = eventos.iter().chain(checkpoints.iter()).collect();
        fila.sort_by_key(|b| b.indice);
        let mut divergencias = Vec::new();
        let checkpoints_conferidos = checkpoints.len();
        for b in fila {
            while mundo.tick < b.tick {
                mundo.passo();
            }
            if b.tipo == tipo::CHECKPOINT {
                if Some(mundo.hash()) != b.hash_estado {
                    divergencias.push(b.tick);
                }
                continue;
            }
            let ev: Evento = serde_json::from_slice(&b.payload)?;
            mundo
                .aplicar(&ev)
                .map_err(|e| Erro::Outro(format!("replay do bloco {}: {e}", b.indice)))?;
        }

        let retomada = Retomada {
            snapshot_tick,
            eventos_reaplicados: eventos.len(),
            encerramento_limpo,
            tick: mundo.tick,
            divergencias,
            checkpoints_conferidos,
        };
        cadeia.anexar(
            &ramo,
            mundo.tick,
            tipo::RETOMADA,
            &retomada,
            Some(mundo.hash()),
        )?;
        Ok((
            Self {
                pasta: pasta.to_path_buf(),
                config,
                cadeia,
                _trava: trava,
            },
            mundo,
            retomada,
        ))
    }

    pub fn ramo(&self) -> &str {
        &self.config.ramo_ativo
    }

    /// Grava uma mudança de regra. Deve ser chamado ANTES de aplicar o evento,
    /// com o tick em que ele será aplicado.
    pub fn gravar_evento(&mut self, tick: u64, evento: &Evento) -> Resultado<Bloco> {
        let ramo = self.config.ramo_ativo.clone();
        self.cadeia.anexar(&ramo, tick, tipo::REGRA, evento, None)
    }

    /// Grava um checkpoint: o hash do estado num tick, para validar replays.
    pub fn gravar_checkpoint(&mut self, tick: u64, hash: [u8; 32]) -> Resultado<Bloco> {
        let ramo = self.config.ramo_ativo.clone();
        self.cadeia.anexar(
            &ramo,
            tick,
            tipo::CHECKPOINT,
            &serde_json::json!({}),
            Some(hash),
        )
    }

    /// Salva um snapshot (arquivo atômico + bloco + índice) e aplica a retenção.
    pub fn salvar_snapshot(&mut self, mundo: &Mundo, rotulo: Option<&str>) -> Resultado<Bloco> {
        let (bytes, hash) = snapshot::codificar(mundo)?;
        self.gravar_snapshot_codificado(mundo.tick, &bytes, hash, rotulo)
    }

    /// Variante para quando a compressão já foi feita (ex.: em outra thread).
    pub fn gravar_snapshot_codificado(
        &mut self,
        tick: u64,
        bytes: &[u8],
        hash: [u8; 32],
        rotulo: Option<&str>,
    ) -> Resultado<Bloco> {
        let ramo = self.config.ramo_ativo.clone();
        let dir = self.pasta.join("snapshots").join(&ramo);
        std::fs::create_dir_all(&dir)?;
        let hex = sopa_motor::hash::hex(&hash);
        let nome = format!("{tick:012}-{}.sopa.zst", &hex[..8]);
        escrever_atomico(&dir.join(&nome), bytes)?;
        let relativo = format!("snapshots/{ramo}/{nome}");
        let payload =
            serde_json::json!({ "arquivo": relativo, "rotulo": rotulo, "bytes": bytes.len() });
        let bloco = self
            .cadeia
            .anexar(&ramo, tick, tipo::SNAPSHOT, &payload, Some(hash))?;
        self.cadeia.registrar_snapshot(
            &ramo,
            tick,
            &relativo,
            rotulo,
            &hash,
            bloco.indice,
            bytes.len() as u64,
        )?;
        self.aplicar_retencao()?;
        Ok(bloco)
    }

    fn aplicar_retencao(&mut self) -> Resultado<()> {
        let manter = self.config.snapshots.manter_automaticos.max(1);
        let automaticos: Vec<_> = self
            .cadeia
            .snapshots(self.ramo())?
            .into_iter()
            .filter(|s| !s.fixado)
            .collect();
        for s in automaticos.into_iter().skip(manter) {
            self.cadeia.remover_snapshot(s.id)?;
            // Mesmo tick + mesmo hash = mesmo arquivo; só apaga se ninguém mais usa.
            if !self.cadeia.arquivo_em_uso(&s.arquivo)? {
                let _ = std::fs::remove_file(self.pasta.join(&s.arquivo));
            }
        }
        Ok(())
    }

    /// Encerramento seguro: snapshot final + bloco de encerramento.
    pub fn encerrar(&mut self, mundo: &Mundo) -> Resultado<()> {
        self.salvar_snapshot(mundo, None)?;
        let ramo = self.config.ramo_ativo.clone();
        self.cadeia.anexar(
            &ramo,
            mundo.tick,
            tipo::ENCERRAMENTO,
            &serde_json::json!({}),
            Some(mundo.hash()),
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use sopa_motor::{Borda, ConfigMundo, Interacao, Regras};

    fn novo_mundo() -> Mundo {
        let config = ConfigMundo {
            largura: 600.0,
            altura: 600.0,
            profundidade: 0.0,
            borda: Borda::Toroidal,
            semente: 21,
        };
        Mundo::novo(config, Regras::aleatorias(21, 4, 35.0), 1_500).unwrap()
    }

    fn evento() -> Evento {
        Evento::DefinirInteracao {
            a: 1,
            b: 2,
            interacao: Interacao {
                forca: -0.7,
                raio: 50.0,
            },
        }
    }

    /// Roda o mundo "direto", sem disco, aplicando o mesmo evento no tick 120.
    fn referencia(ticks: u64) -> [u8; 32] {
        let mut m = novo_mundo();
        while m.tick < ticks {
            if m.tick == 120 {
                m.aplicar(&evento()).unwrap();
            }
            m.passo();
        }
        m.hash()
    }

    #[test]
    fn encerrar_e_reabrir_continua_identico() {
        let dir = tempfile::tempdir().unwrap();
        let pasta = dir.path().join("teste");
        {
            let mut m = novo_mundo();
            let mut u = Universo::criar(&pasta, "teste", &m).unwrap();
            while m.tick < 200 {
                if m.tick == 120 {
                    u.gravar_evento(m.tick, &evento()).unwrap();
                    m.aplicar(&evento()).unwrap();
                }
                m.passo();
            }
            u.encerrar(&m).unwrap();
        }
        let (u, mut m, r) = Universo::abrir(&pasta).unwrap();
        assert!(r.encerramento_limpo);
        assert_eq!(r.tick, 200);
        assert_eq!(r.eventos_reaplicados, 0);
        while m.tick < 300 {
            m.passo();
        }
        assert_eq!(m.hash(), referencia(300));
        assert!(u.cadeia.verificar().unwrap().is_empty());
    }

    #[test]
    fn queda_sem_encerramento_reaplica_eventos() {
        let dir = tempfile::tempdir().unwrap();
        let pasta = dir.path().join("teste");
        {
            let mut m = novo_mundo();
            let mut u = Universo::criar(&pasta, "teste", &m).unwrap();
            for _ in 0..50 {
                m.passo();
            }
            u.salvar_snapshot(&m, None).unwrap();
            while m.tick < 180 {
                if m.tick == 120 {
                    u.gravar_evento(m.tick, &evento()).unwrap();
                    m.aplicar(&evento()).unwrap();
                }
                if m.tick == 130 {
                    // Um marco (como a transição de fase) não muda o mundo.
                    let marco = Evento::Marco {
                        nome: "teste".into(),
                        descricao: "marco".into(),
                    };
                    u.gravar_evento(m.tick, &marco).unwrap();
                }
                m.passo();
            }
            // "queda": sai sem encerrar
        }
        let (_u, mut m, r) = Universo::abrir(&pasta).unwrap();
        assert!(!r.encerramento_limpo);
        assert_eq!(r.snapshot_tick, Some(50));
        assert_eq!(r.eventos_reaplicados, 2);
        assert_eq!(m.tick, 130); // retoma do último ponto registrado
        while m.tick < 300 {
            m.passo();
        }
        assert_eq!(m.hash(), referencia(300));
    }

    #[test]
    fn checkpoints_sao_conferidos_no_replay() {
        let dir = tempfile::tempdir().unwrap();
        let pasta = dir.path().join("teste");
        {
            let mut m = novo_mundo();
            let mut u = Universo::criar(&pasta, "teste", &m).unwrap();
            for _ in 0..40 {
                m.passo();
            }
            u.gravar_checkpoint(m.tick, m.hash()).unwrap();
            for _ in 0..10 {
                m.passo();
            }
            u.gravar_checkpoint(m.tick, [9; 32]).unwrap(); // hash falso
            u.gravar_evento(m.tick, &evento()).unwrap();
        }
        let (_u, m, r) = Universo::abrir(&pasta).unwrap();
        assert_eq!(m.tick, 50);
        assert_eq!(r.divergencias, vec![50]);
    }

    #[test]
    fn segundo_processo_nao_abre_o_mesmo_mundo() {
        let dir = tempfile::tempdir().unwrap();
        let pasta = dir.path().join("teste");
        let _u = Universo::criar(&pasta, "teste", &novo_mundo()).unwrap();
        assert!(matches!(Universo::abrir(&pasta), Err(Erro::Travado(_))));
    }

    #[test]
    fn retencao_mantem_os_mais_recentes() {
        let dir = tempfile::tempdir().unwrap();
        let pasta = dir.path().join("teste");
        let mut m = novo_mundo();
        let mut u = Universo::criar(&pasta, "teste", &m).unwrap();
        u.config.snapshots.manter_automaticos = 3;
        u.salvar_snapshot(&m, Some("marco")).unwrap();
        for _ in 0..6 {
            m.passo();
            u.salvar_snapshot(&m, None).unwrap();
        }
        let s = u.cadeia.snapshots(RAMO_PRINCIPAL).unwrap();
        assert_eq!(s.iter().filter(|s| !s.fixado).count(), 3);
        assert_eq!(s.iter().filter(|s| s.fixado).count(), 1);
        assert_eq!(
            std::fs::read_dir(pasta.join("snapshots/principal"))
                .unwrap()
                .count(),
            4
        );
    }
}
