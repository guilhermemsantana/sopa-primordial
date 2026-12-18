/** Painel da química: séries por grupo, onde as moléculas estão, legenda e intervenções. */

import { useState } from 'preact/hooks';
import type { InfoQuimica } from '../tipos/InfoQuimica';
import type { MetricaPareamento } from '../tipos/MetricaPareamento';
import { intervencao, metricas, serie, type Ponto } from '../estado/estado';
import { Replicadores } from './Replicadores';

const NOME_GRUPO: Record<string, string> = {
  precursor: 'Precursores',
  ion: 'Íons',
  intermediario: 'Intermediários',
  aminoacido: 'Aminoácidos',
  acucar: 'Açúcares',
  base: 'Bases',
  nucleosideo: 'Nucleosídeos',
  nucleotideo: 'Nucleotídeos',
  lipidio: 'Lipídios',
};
/** Nome de cada tipo de ligação que forma polímero. */
const NOME_POLIMERO: Record<string, string> = {
  fosfodiester: 'RNA',
  peptidica: 'Peptídeos',
};
const COR_POLIMERO: Record<string, string> = {
  fosfodiester: 'rgb(255, 89, 140)',
  peptidica: 'rgb(255, 153, 51)',
};
const NOME_ZONA: Record<string, string> = {
  atmosfera: 'Atmosfera',
  poca: 'Poças',
  argila: 'Argila',
  oceano: 'Oceano',
  fonte: 'Fontes',
  uniforme: 'Bancada',
};
const ABREV_ZONA: Record<string, string> = { poca: 'poça', argila: 'argila', oceano: 'mar', uniforme: 'bancada' };
/** Grupos que contam a história da fase 1 (gráficos e tabela de zonas). */
const GRUPOS_CHAVE = ['aminoacido', 'acucar', 'base', 'nucleotideo', 'intermediario'];

const numero = new Intl.NumberFormat('pt-BR');
const rgb = (c: number[]) => `rgb(${c[0]}, ${c[1]}, ${c[2]})`;

/** Cor de um grupo = cor da primeira espécie dele. */
function corGrupo(q: InfoQuimica, g: number) {
  const e = q.especies.find((e) => e.grupo === g);
  return e ? rgb(e.cor) : '#888';
}

function Serie({ rotulo, cor, valor }: { rotulo: string; cor: string; valor: (p: Ponto) => number }) {
  const pontos = serie.value;
  const [foco, setFoco] = useState<number | null>(null);
  const L = 220;
  const A = 34;
  const valores = pontos.map(valor);
  const max = Math.max(1, ...valores);
  const x = (i: number) => (pontos.length <= 1 ? L : (i / (pontos.length - 1)) * L);
  const y = (v: number) => A - 2 - (v / max) * (A - 4);
  const linha = valores.map((v, i) => `${x(i).toFixed(1)},${y(v).toFixed(1)}`).join(' ');
  const i = foco ?? valores.length - 1;
  const atual = valores[i] ?? 0;
  const tick = pontos[i]?.tick;
  return (
    <div class="serie">
      <div class="serie-rotulo">
        <span>
          <i style={{ background: cor }} />
          {rotulo}
        </span>
        <span class="valor">
          {numero.format(atual)}
          {foco != null && tick != null && <span class="fraco"> · tick {numero.format(tick)}</span>}
        </span>
      </div>
      <svg
        width={L}
        height={A}
        viewBox={`0 0 ${L} ${A}`}
        onMouseMove={(e) => {
          const r = (e.currentTarget as SVGElement).getBoundingClientRect();
          const k = Math.round(((e.clientX - r.left) / r.width) * (valores.length - 1));
          setFoco(Math.min(Math.max(k, 0), valores.length - 1));
        }}
        onMouseLeave={() => setFoco(null)}
      >
        <line x1={0} y1={A - 1} x2={L} y2={A - 1} class="eixo" />
        {valores.length > 1 && <polyline points={linha} fill="none" stroke={cor} stroke-width={2} stroke-linejoin="round" />}
        {foco != null && <line x1={x(i)} y1={0} x2={x(i)} y2={A} class="cursor" />}
      </svg>
    </div>
  );
}

export function PainelQuimica({ q }: { q: InfoQuimica }) {
  const m = metricas.value;
  const chave = GRUPOS_CHAVE.map((n) => q.grupos.indexOf(n)).filter((g) => g >= 0);
  const zonas = q.zonas.nomes
    .map((nome, z) => ({ nome, z }))
    .filter(({ z }) => q.zonas.zona.includes(z));
  const zonasCadeia = zonas.filter(({ nome }) => ['poca', 'argila', 'oceano', 'uniforme'].includes(nome));
  const [especie, setEspecie] = useState(q.especies.find((e) => e.nome === 'glicolaldeido')?.nome ?? q.especies[0].nome);
  const [quantidade, setQuantidade] = useState(100);
  const pendente = intervencao.value;
  const ativas = m
    ? q.reacoes
        .map((nome, i) => ({ nome, n: m.reacoes[i] }))
        .filter((r) => r.n > 0)
        .sort((a, b) => b.n - a.n)
    : [];

  return (
    <aside class="painel quimica">
      <h2>{q.nome}</h2>
      <dl>
        <dt>Moléculas</dt>
        <dd>{m ? numero.format(m.vivas) : '–'}</dd>
        <dt>Maior molécula</dt>
        <dd>{m ? `${numero.format(Math.round(m.maior_massa))} Da` : '–'}</dd>
        <dt title="Massa das partículas + subprodutos − (inicial + injetada − escapada)">Erro de massa</dt>
        <dd>{m ? `${m.erro_massa.toFixed(3)} Da` : '–'}</dd>
      </dl>

      <h3>Ao longo do tempo</h3>
      {chave.map((g) => (
        <Serie key={g} rotulo={NOME_GRUPO[q.grupos[g]] ?? q.grupos[g]} cor={corGrupo(q, g)} valor={(p) => p.grupos[g] ?? 0} />
      ))}

      {m && (m.polimeros.length > 0 || m.lipidios.lipidios > 0) && (
        <>
          <h3>Polímeros e lipídios</h3>
          {m.polimeros.map((pol, k) => (
            <Serie
              key={pol.nome}
              rotulo={`${NOME_POLIMERO[pol.nome] ?? pol.nome}: maior cadeia`}
              cor={COR_POLIMERO[pol.nome] ?? '#ccc'}
              valor={(p) => p.maiorCadeia[k] ?? 0}
            />
          ))}
          {m.lipidios.lipidios > 0 && (
            <Serie rotulo="Lipídios em agregados" cor={corGrupo(q, q.grupos.indexOf('lipidio'))} valor={(p) => p.lipidiosAgregados} />
          )}
          <table class="zonas cadeias">
            <thead>
              <tr>
                <th />
                <th title="Cadeias com 2 ou mais elos">cadeias</th>
                <th title="Maior cadeia">maior</th>
                {zonasCadeia.map(({ nome }) => (
                  <th key={nome} title={`Cadeias com 8 ou mais elos em ${NOME_ZONA[nome] ?? nome}`}>
                    {ABREV_ZONA[nome] ?? nome}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {m.polimeros.map((pol) => (
                <tr key={pol.nome}>
                  <td>{NOME_POLIMERO[pol.nome] ?? pol.nome}</td>
                  <td>{numero.format(pol.cadeias)}</td>
                  <td>{numero.format(pol.maior)}</td>
                  {zonasCadeia.map(({ z }) => (
                    <td key={z}>{numero.format(pol.longas_por_zona[z] ?? 0)}</td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
          <p class="nota">As colunas de zona contam cadeias com 8 ou mais elos.</p>
          {m.lipidios.lipidios > 0 && (
            <p class="nota">
              {numero.format(m.lipidios.lipidios)} ácidos graxos, {numero.format(m.lipidios.agregados)} agregados (o maior
              com {numero.format(m.lipidios.maior)}).
              {m.lipidios.razao_cabeca_cauda > 1 && ' Caudas para dentro, cabeças para fora.'}
            </p>
          )}
        </>
      )}

      {m?.pareamento && <PainelRna p={m.pareamento} contagem={m.contagem} q={q} />}
      {m?.replicadores && <Replicadores r={m.replicadores} q={q} />}

      <h3>Onde estão</h3>
      <table class="zonas">
        <thead>
          <tr>
            <th />
            {chave.slice(0, 4).map((g) => (
              <th key={g} title={NOME_GRUPO[q.grupos[g]]}>
                <i style={{ background: corGrupo(q, g) }} />
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {zonas.map(({ nome, z }) => (
            <tr key={z}>
              <td>{NOME_ZONA[nome] ?? nome}</td>
              {chave.slice(0, 4).map((g) => (
                <td key={g}>{m ? numero.format(m.por_zona[z]?.[g] ?? 0) : '–'}</td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>

      <h3>Intervenção</h3>
      <p class="nota">Fica registrada na cadeia como intervenção, nunca como algo que surgiu sozinho.</p>
      <div class="intervencao">
        <select value={especie} onChange={(e) => setEspecie((e.target as HTMLSelectElement).value)}>
          <optgroup label="Espécies">
            {q.especies.map((e) => (
              <option key={e.nome} value={e.nome}>
                {e.rotulo}
              </option>
            ))}
          </optgroup>
          {q.compostos.length > 0 && (
            <optgroup label="Moléculas de várias partículas">
              {q.compostos.map((c) => (
                <option key={c.nome} value={c.nome}>
                  {c.rotulo}
                </option>
              ))}
            </optgroup>
          )}
        </select>
        <input
          type="number"
          min={1}
          max={5000}
          value={quantidade}
          onInput={(e) => setQuantidade(Number((e.target as HTMLInputElement).value) || 1)}
        />
        <button
          class={pendente ? 'ativo' : ''}
          onClick={() => (intervencao.value = pendente ? null : { especie, quantidade })}
          title="Depois, clique no mundo onde quer colocar as moléculas"
        >
          {pendente ? 'Clique no mundo…' : 'Injetar'}
        </button>
      </div>

      <details>
        <summary>Espécies ({q.especies.length})</summary>
        <div class="especies">
          {q.especies.map((e, i) => (
            <span key={e.nome} class="tipo" title={`${e.justificativa} (${e.massa.toFixed(1)} Da, carga ${e.carga})`}>
              <i style={{ background: rgb(e.cor) }} />
              {e.rotulo}
              <span class="fraco">{m ? numero.format(m.contagem[i]) : ''}</span>
            </span>
          ))}
        </div>
      </details>
      <details>
        <summary>Reações que já aconteceram ({ativas.length})</summary>
        <ol class="reacoes">
          {ativas.map((r) => (
            <li key={r.nome}>
              <span>{r.nome.replaceAll('_', ' ')}</span>
              <span class="valor">{numero.format(r.n)}</span>
            </li>
          ))}
        </ol>
      </details>
    </aside>
  );
}

/** Mundo de RNA: as quatro letras, pares de bases e cópias por molde. */
function PainelRna({ p, contagem, q }: { p: MetricaPareamento; contagem: number[]; q: InfoQuimica }) {
  const letras = q.especies
    .map((e, i) => ({ e, n: contagem[i] ?? 0 }))
    .filter(({ e }) => e.letra)
    .sort((a, b) => 'AGCU'.indexOf(a.e.letra!) - 'AGCU'.indexOf(b.e.letra!));
  const fiel = p.ligacoes_molde > 0 ? p.ligacoes_molde_corretas / p.ligacoes_molde : null;
  return (
    <>
      <h3>Mundo de RNA</h3>
      <p class="nota">
        Nucleotídeos livres:{' '}
        {letras.map(({ e, n }, k) => (
          <span key={e.nome} title={e.rotulo}>
            {k > 0 && ' · '}
            <b>{e.letra}</b> {numero.format(n)}
          </span>
        ))}
      </p>
      <p class="nota">
        {numero.format(p.pares)} pares de bases agora ({numero.format(p.formados)} formados desde o início).{' '}
        {p.ligacoes_molde > 0
          ? `${numero.format(p.ligacoes_molde)} ligações copiadas de um molde, ${Math.round(fiel! * 100)}% com as duas letras certas.`
          : 'Nenhuma cópia por molde ainda.'}
      </p>
    </>
  );
}
