//! Arquivo de snapshot (`.sopa.zst`), formato versão 1.
//!
//! ```text
//! zstd(
//!   cabeçalho: magia "SOPASNAP", versão do formato u16, dimensão u8, reservado u8,
//!              versão do motor (u16 + bytes), tick u64, hash do estado [32],
//!              número de seções u16
//!   seções:    tipo u16, tamanho u64, bytes
//!     1 = config do mundo (JSON)
//!     2 = regras (JSON)
//!     3 = contadores: próximo id u32, época do layout u32
//!     4 = partículas: n u32, depois colunas little-endian
//!         id u32[n], tipo u8[n], x, y, vx, vy, massa, energia f32[n], idade u32[n]
//!     5 = estado da química (JSON: configuração, balanço de massa, contagens)  [v2]
//!     6 = campo de energia da química: n u32, f32[n]                          [v2]
//!     7 = ligações covalentes: n u32, [u32; 2][n] (u32::MAX = vaga livre)     [v3]
//!     8 = profundidade (mundos 3D): n u32, z f32[n], vz f32[n]                [v4]
//!     9 = pares de bases: n u32, u32[n] (u32::MAX = sem par)                  [v5]
//!    10 = linhagens: n u32, [u32; 2][n] (registro da fita, do molde)        [v6]
//! )
//! ```
//!
//! Versão 2: acrescenta as seções 5 e 6 (mundos químicos). Um snapshot v1 é
//! lido como antes (modo livre), então não há migração a fazer.
//! Versão 3: acrescenta a seção 7 (ligações). Sem ela, não há ligações.
//! Versão 4: acrescenta a seção 8 (z e vz) e a dimensão 3 no cabeçalho. Sem a
//! seção, o mundo é 2D e z = 0.
//! Versão 5: acrescenta a seção 9 (pares de bases) e as vagas fixas (5', 3')
//! nas cadeias de RNA. Snapshots anteriores são lidos sem pares, e as cadeias
//! de RNA ganham sentido pela ordem das vagas (depois de conferir o hash).
//! Versão 6: acrescenta a seção 10 (linhagem de cada partícula); os registros
//! de linhagem vão no JSON da seção 5. Sem a seção, ninguém tem linhagem.
//!
//! Seções desconhecidas são ignoradas na leitura, então versões futuras podem
//! acrescentar seções sem quebrar leitores antigos. Migrações entre versões do
//! formato serão funções `v1 -> v2` aplicadas na leitura.

use sopa_motor::quimica::{EstadoQuimica, Quimica};
use sopa_motor::{ConfigMundo, Mundo, Particulas, Regras};

use crate::{Erro, Resultado, VERSAO_FORMATO};

pub const MAGIA: &[u8; 8] = b"SOPASNAP";
const SECAO_CONFIG: u16 = 1;
const SECAO_REGRAS: u16 = 2;
const SECAO_CONTADORES: u16 = 3;
const SECAO_PARTICULAS: u16 = 4;
const SECAO_QUIMICA: u16 = 5;
const SECAO_ENERGIA: u16 = 6;
const SECAO_LIGACOES: u16 = 7;
const SECAO_PROFUNDIDADE: u16 = 8;
const SECAO_PARES: u16 = 9;
const SECAO_ORIGEM: u16 = 10;
/// Nível de compressão zstd (rápido; snapshots acontecem com a simulação rodando).
const NIVEL_ZSTD: i32 = 3;

/// Metadados lidos do cabeçalho.
#[derive(Clone, Debug, PartialEq)]
pub struct Cabecalho {
    pub versao_formato: u16,
    pub dimensao: u8,
    pub versao_motor: String,
    pub tick: u64,
    pub hash_estado: [u8; 32],
}

fn secao(out: &mut Vec<u8>, tipo: u16, dados: &[u8]) {
    out.extend_from_slice(&tipo.to_le_bytes());
    out.extend_from_slice(&(dados.len() as u64).to_le_bytes());
    out.extend_from_slice(dados);
}

/// Serializa e comprime o estado completo. Devolve (bytes, hash do estado).
pub fn codificar(m: &Mundo) -> Resultado<(Vec<u8>, [u8; 32])> {
    let hash = m.hash();
    let mut bruto = Vec::with_capacity(64 + m.p.len() * 37);
    bruto.extend_from_slice(MAGIA);
    bruto.extend_from_slice(&VERSAO_FORMATO.to_le_bytes());
    let tres_d = m.config.profundidade > 0.0;
    bruto.push(sopa_motor::dimensao(m.config.profundidade));
    bruto.push(0);
    let vm = sopa_motor::VERSAO_MOTOR.as_bytes();
    bruto.extend_from_slice(&(vm.len() as u16).to_le_bytes());
    bruto.extend_from_slice(vm);
    bruto.extend_from_slice(&m.tick.to_le_bytes());
    bruto.extend_from_slice(&hash);
    let tem_pares = m
        .quimica
        .as_ref()
        .is_some_and(|q| q.par.iter().any(|&v| v != u32::MAX));
    let tem_origem = m.quimica.as_ref().is_some_and(|q| {
        q.origem
            .iter()
            .any(|&o| o != sopa_motor::quimica::linhagens::SEM_ORIGEM)
    });
    let secoes: u16 = if m.quimica.is_some() { 7 } else { 4 }
        + u16::from(tres_d)
        + u16::from(tem_pares)
        + u16::from(tem_origem);
    bruto.extend_from_slice(&secoes.to_le_bytes());

    secao(&mut bruto, SECAO_CONFIG, &serde_json::to_vec(&m.config)?);
    secao(&mut bruto, SECAO_REGRAS, &serde_json::to_vec(&m.regras)?);
    let mut cont = Vec::new();
    cont.extend_from_slice(&m.proximo_id.to_le_bytes());
    cont.extend_from_slice(&m.epoca_layout.to_le_bytes());
    secao(&mut bruto, SECAO_CONTADORES, &cont);

    let p = &m.p;
    let mut part = Vec::with_capacity(4 + p.len() * 37);
    part.extend_from_slice(&(p.len() as u32).to_le_bytes());
    p.id.iter()
        .for_each(|v| part.extend_from_slice(&v.to_le_bytes()));
    part.extend_from_slice(&p.tipo);
    for col in [&p.x, &p.y, &p.vx, &p.vy, &p.massa, &p.energia] {
        col.iter()
            .for_each(|v| part.extend_from_slice(&v.to_le_bytes()));
    }
    p.idade
        .iter()
        .for_each(|v| part.extend_from_slice(&v.to_le_bytes()));
    secao(&mut bruto, SECAO_PARTICULAS, &part);
    if tres_d {
        let mut prof = Vec::with_capacity(4 + p.len() * 8);
        prof.extend_from_slice(&(p.len() as u32).to_le_bytes());
        for col in [&p.z, &p.vz] {
            col.iter()
                .for_each(|v| prof.extend_from_slice(&v.to_le_bytes()));
        }
        secao(&mut bruto, SECAO_PROFUNDIDADE, &prof);
    }

    if let Some(q) = &m.quimica {
        secao(&mut bruto, SECAO_QUIMICA, &serde_json::to_vec(&q.estado)?);
        let mut e = Vec::with_capacity(4 + q.energia.len() * 4);
        e.extend_from_slice(&(q.energia.len() as u32).to_le_bytes());
        q.energia
            .iter()
            .for_each(|v| e.extend_from_slice(&v.to_le_bytes()));
        secao(&mut bruto, SECAO_ENERGIA, &e);
        let mut l = Vec::with_capacity(4 + q.lig.len() * 8);
        l.extend_from_slice(&(q.lig.len() as u32).to_le_bytes());
        for v in &q.lig {
            l.extend_from_slice(&v[0].to_le_bytes());
            l.extend_from_slice(&v[1].to_le_bytes());
        }
        secao(&mut bruto, SECAO_LIGACOES, &l);
        if tem_pares {
            let mut pr = Vec::with_capacity(4 + q.par.len() * 4);
            pr.extend_from_slice(&(q.par.len() as u32).to_le_bytes());
            q.par
                .iter()
                .for_each(|v| pr.extend_from_slice(&v.to_le_bytes()));
            secao(&mut bruto, SECAO_PARES, &pr);
        }
        if tem_origem {
            let mut o = Vec::with_capacity(4 + q.origem.len() * 8);
            o.extend_from_slice(&(q.origem.len() as u32).to_le_bytes());
            for v in &q.origem {
                o.extend_from_slice(&v[0].to_le_bytes());
                o.extend_from_slice(&v[1].to_le_bytes());
            }
            secao(&mut bruto, SECAO_ORIGEM, &o);
        }
    }

    let comprimido = zstd::encode_all(&bruto[..], NIVEL_ZSTD)?;
    Ok((comprimido, hash))
}

/// Leitor simples sobre bytes, com erros descritivos.
struct Leitor<'a> {
    b: &'a [u8],
    o: usize,
}

impl<'a> Leitor<'a> {
    fn bytes(&mut self, n: usize) -> Resultado<&'a [u8]> {
        if self.o + n > self.b.len() {
            return Err(Erro::Snapshot("arquivo truncado".into()));
        }
        let s = &self.b[self.o..self.o + n];
        self.o += n;
        Ok(s)
    }
    fn u8(&mut self) -> Resultado<u8> {
        Ok(self.bytes(1)?[0])
    }
    fn u16(&mut self) -> Resultado<u16> {
        Ok(u16::from_le_bytes(self.bytes(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Resultado<u32> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Resultado<u64> {
        Ok(u64::from_le_bytes(self.bytes(8)?.try_into().unwrap()))
    }
    fn vec_u32(&mut self, n: usize) -> Resultado<Vec<u32>> {
        Ok(self
            .bytes(4 * n)?
            .chunks_exact(4)
            .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
            .collect())
    }
    fn vec_f32(&mut self, n: usize) -> Resultado<Vec<f32>> {
        Ok(self
            .bytes(4 * n)?
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
            .collect())
    }
}

fn ler_cabecalho(l: &mut Leitor) -> Resultado<Cabecalho> {
    if l.bytes(8)? != MAGIA {
        return Err(Erro::Snapshot(
            "não é um snapshot da Sopa Primordial".into(),
        ));
    }
    let versao_formato = l.u16()?;
    if versao_formato > VERSAO_FORMATO {
        return Err(Erro::Snapshot(format!(
            "formato {versao_formato} é mais novo que o suportado ({VERSAO_FORMATO})"
        )));
    }
    let dimensao = l.u8()?;
    let _reservado = l.u8()?;
    let n = l.u16()? as usize;
    let versao_motor = String::from_utf8_lossy(l.bytes(n)?).into_owned();
    let tick = l.u64()?;
    let hash_estado: [u8; 32] = l.bytes(32)?.try_into().unwrap();
    Ok(Cabecalho {
        versao_formato,
        dimensao,
        versao_motor,
        tick,
        hash_estado,
    })
}

/// Descomprime e reconstrói o mundo. Confere o hash do estado.
pub fn decodificar(comprimido: &[u8]) -> Resultado<(Cabecalho, Mundo)> {
    let bruto = zstd::decode_all(comprimido)?;
    let mut l = Leitor { b: &bruto, o: 0 };
    let cab = ler_cabecalho(&mut l)?;
    if !(cab.dimensao == 2 || cab.dimensao == 3) {
        return Err(Erro::Snapshot(format!(
            "snapshot de dimensão {} não suportada",
            cab.dimensao
        )));
    }
    let num_secoes = l.u16()?;
    let (mut config, mut regras, mut contadores, mut particulas) = (None, None, None, None);
    let (mut quimica, mut energia, mut ligacoes) = (None, None, None);
    let mut pares: Option<Vec<u32>> = None;
    let mut origens: Option<Vec<[u32; 2]>> = None;
    let mut profundidade: Option<(Vec<f32>, Vec<f32>)> = None;
    for _ in 0..num_secoes {
        let tipo = l.u16()?;
        let tam = l.u64()? as usize;
        let dados = l.bytes(tam)?;
        match tipo {
            SECAO_CONFIG => config = Some(serde_json::from_slice::<ConfigMundo>(dados)?),
            SECAO_REGRAS => regras = Some(serde_json::from_slice::<Regras>(dados)?),
            SECAO_CONTADORES => {
                let mut s = Leitor { b: dados, o: 0 };
                contadores = Some((s.u32()?, s.u32()?));
            }
            SECAO_PARTICULAS => {
                let mut s = Leitor { b: dados, o: 0 };
                let n = s.u32()? as usize;
                let id = s.vec_u32(n)?;
                let tipo = s.bytes(n)?.to_vec();
                let x = s.vec_f32(n)?;
                let y = s.vec_f32(n)?;
                let vx = s.vec_f32(n)?;
                let vy = s.vec_f32(n)?;
                let massa = s.vec_f32(n)?;
                let energia = s.vec_f32(n)?;
                let idade = s.vec_u32(n)?;
                particulas = Some(Particulas {
                    id,
                    tipo,
                    x,
                    y,
                    z: vec![0.0; n],
                    vx,
                    vy,
                    vz: vec![0.0; n],
                    massa,
                    energia,
                    idade,
                });
            }
            SECAO_QUIMICA => quimica = Some(serde_json::from_slice::<EstadoQuimica>(dados)?),
            SECAO_ENERGIA => {
                let mut s = Leitor { b: dados, o: 0 };
                let n = s.u32()? as usize;
                energia = Some(s.vec_f32(n)?);
            }
            SECAO_LIGACOES => {
                let mut s = Leitor { b: dados, o: 0 };
                let n = s.u32()? as usize;
                let v = s.vec_u32(2 * n)?;
                ligacoes = Some(v.chunks_exact(2).map(|c| [c[0], c[1]]).collect::<Vec<_>>());
            }
            SECAO_PROFUNDIDADE => {
                let mut s = Leitor { b: dados, o: 0 };
                let n = s.u32()? as usize;
                profundidade = Some((s.vec_f32(n)?, s.vec_f32(n)?));
            }
            SECAO_PARES => {
                let mut s = Leitor { b: dados, o: 0 };
                let n = s.u32()? as usize;
                pares = Some(s.vec_u32(n)?);
            }
            SECAO_ORIGEM => {
                let mut s = Leitor { b: dados, o: 0 };
                let n = s.u32()? as usize;
                let v = s.vec_u32(2 * n)?;
                origens = Some(v.chunks_exact(2).map(|c| [c[0], c[1]]).collect());
            }
            _ => {} // seção de versão futura: ignorada
        }
    }
    let falta = |s: &str| Erro::Snapshot(format!("seção ausente: {s}"));
    let mut p = particulas.ok_or_else(|| falta("partículas"))?;
    if let Some((z, vz)) = profundidade {
        p.z = z;
        p.vz = vz;
    }
    if !p.consistente() {
        return Err(Erro::Snapshot(
            "colunas de partículas inconsistentes".into(),
        ));
    }
    let (proximo_id, epoca) = contadores.ok_or_else(|| falta("contadores"))?;
    let mut m = Mundo::de_partes(
        config.ok_or_else(|| falta("config"))?,
        regras.ok_or_else(|| falta("regras"))?,
        cab.tick,
        proximo_id,
        epoca,
        p,
    );
    if let Some(estado) = quimica {
        estado
            .config
            .validar()
            .map_err(|e| Erro::Snapshot(e.to_string()))?;
        let lig = ligacoes.unwrap_or_default();
        if !lig.is_empty() && lig.len() != m.p.len() {
            return Err(Erro::Snapshot(
                "ligações e partículas com tamanhos diferentes".into(),
            ));
        }
        let mut q = Quimica::nova(estado, energia.unwrap_or_default(), lig);
        if let Some(par) = pares {
            if par.len() != m.p.len() {
                return Err(Erro::Snapshot(
                    "pares e partículas com tamanhos diferentes".into(),
                ));
            }
            q.par = par;
        }
        if let Some(origem) = origens {
            if origem.len() != m.p.len() {
                return Err(Erro::Snapshot(
                    "linhagens e partículas com tamanhos diferentes".into(),
                ));
            }
            q.origem = origem;
        }
        m.quimica = Some(Box::new(q));
    }
    if m.hash() != cab.hash_estado {
        return Err(Erro::Snapshot(
            "hash do estado não confere (arquivo corrompido?)".into(),
        ));
    }
    // Cadeias de RNA de formatos anteriores ganham as vagas fixas (5', 3').
    if let Some(q) = m.quimica.as_deref_mut() {
        q.normalizar_direcao_com(&m.p.tipo);
    }
    Ok((cab, m))
}

#[cfg(test)]
mod testes {
    use super::*;
    use sopa_motor::Borda;

    fn mundo() -> Mundo {
        mundo_com(0.0)
    }

    fn mundo_com(profundidade: f32) -> Mundo {
        let config = ConfigMundo {
            largura: 500.0,
            altura: 400.0,
            profundidade,
            borda: Borda::Toroidal,
            semente: 11,
        };
        let mut m = Mundo::novo(config, Regras::aleatorias(11, 4, 30.0), 1_000).unwrap();
        for _ in 0..50 {
            m.passo();
        }
        m
    }

    #[test]
    fn salvar_restaurar_continuar_igual_a_rodar_direto() {
        let mut direto = mundo();
        let (bytes, hash) = codificar(&direto).unwrap();
        let (cab, mut restaurado) = decodificar(&bytes).unwrap();
        assert_eq!(cab.tick, 50);
        assert_eq!(hash, restaurado.hash());
        for _ in 0..100 {
            direto.passo();
            restaurado.passo();
        }
        assert_eq!(direto.hash(), restaurado.hash());
    }

    #[test]
    fn mundo_quimico_salva_e_continua_igual() {
        let cfg = sopa_motor::ConfigQuimica::de_toml(include_str!(
            "../../../config/terra-primitiva-2d.toml"
        ))
        .unwrap();
        let mut direto = Mundo::quimico(cfg).unwrap();
        for _ in 0..300 {
            direto.passo();
        }
        let (bytes, _) = codificar(&direto).unwrap();
        let (_, mut restaurado) = decodificar(&bytes).unwrap();
        // Os ácidos graxos das fontes já trazem ligações: a seção 7 é exercitada.
        let lig = &restaurado.quimica.as_ref().unwrap().lig;
        assert!(
            lig.iter()
                .any(|l| l[0] != sopa_motor::quimica::ligacoes::NENHUMA)
        );
        assert_eq!(lig, &direto.quimica.as_ref().unwrap().lig);
        for _ in 0..300 {
            direto.passo();
            restaurado.passo();
        }
        assert_eq!(direto.hash(), restaurado.hash());
    }

    /// Mundo uniforme e frio com fitas de RNA e nucleotídeos: forma pares.
    fn mundo_rna() -> Mundo {
        use sopa_motor::quimica::config::{Composto, Inicial, ModoAmbiente, Zona};
        let mut c = sopa_motor::ConfigQuimica::de_toml(include_str!(
            "../../../config/terra-primitiva-2d.toml"
        ))
        .unwrap();
        c.mundo.largura = 250.0;
        c.mundo.altura = 250.0;
        c.ambiente.modo = ModoAmbiente::Uniforme;
        c.ambiente.zonas.insert(
            "uniforme".into(),
            Zona {
                agua: 1.0,
                temperatura: 290.0,
                uv: 0.0,
                adsorcao: Default::default(),
            },
        );
        c.energia.fixa = Some(100.0);
        c.injecoes.clear();
        c.escapes.clear();
        c.sumidouros.clear();
        c.compostos.push(Composto {
            nome: "fita".into(),
            rotulo: "fita".into(),
            contas: ["GMP", "CMP", "AMP", "UMP", "GMP", "CMP"]
                .map(String::from)
                .to_vec(),
            justificativa: "teste".into(),
        });
        c.inicial = ["fita", "AMP", "GMP", "CMP", "UMP"]
            .iter()
            .map(|e| Inicial {
                especie: (*e).into(),
                quantidade: if *e == "fita" { 20 } else { 100 },
                zona: "tudo".into(),
            })
            .collect();
        Mundo::quimico(c).unwrap()
    }

    #[test]
    fn pares_de_bases_e_linhagens_salvam_e_continuam_iguais() {
        let mut direto = mundo_rna();
        for _ in 0..200 {
            direto.passo();
        }
        let q = direto.quimica.as_ref().unwrap();
        assert!(
            q.par
                .iter()
                .any(|&v| v != sopa_motor::quimica::ligacoes::NENHUMA)
        );
        let (bytes, _) = codificar(&direto).unwrap();
        let (_, mut restaurado) = decodificar(&bytes).unwrap();
        assert_eq!(restaurado.quimica.as_ref().unwrap().par, q.par);
        // Linhagens: as fitas que serviram de molde ganharam registro.
        assert!(!q.estado.linhagens.registros.is_empty());
        assert_eq!(restaurado.quimica.as_ref().unwrap().origem, q.origem);
        for _ in 0..200 {
            direto.passo();
            restaurado.passo();
        }
        assert_eq!(direto.hash(), restaurado.hash());
    }

    #[test]
    fn snapshot_v4_abre_na_v5() {
        // Um snapshot v4 é um v5 sem a seção de pares (mundo sem pares).
        let cfg = sopa_motor::ConfigQuimica::de_toml(include_str!(
            "../../../config/terra-primitiva-2d.toml"
        ))
        .unwrap();
        let mut direto = Mundo::quimico(cfg).unwrap();
        for _ in 0..50 {
            direto.passo();
        }
        let (bytes, _) = codificar(&direto).unwrap();
        let mut bruto = zstd::decode_all(&bytes[..]).unwrap();
        bruto[8..10].copy_from_slice(&4u16.to_le_bytes());
        let v4 = zstd::encode_all(&bruto[..], 3).unwrap();
        let (cab, mut restaurado) = decodificar(&v4).unwrap();
        assert_eq!(cab.versao_formato, 4);
        for _ in 0..100 {
            direto.passo();
            restaurado.passo();
        }
        assert_eq!(direto.hash(), restaurado.hash());
    }

    #[test]
    fn mundo_3d_salva_e_continua_igual() {
        let mut direto = mundo_com(300.0);
        let (bytes, _) = codificar(&direto).unwrap();
        let (cab, mut restaurado) = decodificar(&bytes).unwrap();
        assert_eq!(cab.dimensao, 3);
        assert_eq!(restaurado.p.z, direto.p.z);
        for _ in 0..100 {
            direto.passo();
            restaurado.passo();
        }
        assert_eq!(direto.hash(), restaurado.hash());
    }

    #[test]
    fn corrupcao_e_detectada() {
        let m = mundo();
        let (bytes, _) = codificar(&m).unwrap();
        let mut bruto = zstd::decode_all(&bytes[..]).unwrap();
        let n = bruto.len();
        bruto[n - 10] ^= 0x01; // muda um bit numa idade
        let recomprimido = zstd::encode_all(&bruto[..], 3).unwrap();
        assert!(decodificar(&recomprimido).is_err());
    }
}
