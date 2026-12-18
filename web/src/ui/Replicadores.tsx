/**
 * Painel dos replicadores (etapa 3b): ribozimas ativas, famílias de fitas que
 * se copiam e a árvore de linhagens (quem copiou quem).
 */

import { useState } from 'preact/hooks';
import type { InfoQuimica } from '../tipos/InfoQuimica';
import type { MetricaReplicadores } from '../tipos/MetricaReplicadores';
import type { NoLinhagem } from '../tipos/NoLinhagem';

const numero = new Intl.NumberFormat('pt-BR');

export function Replicadores({ r, q }: { r: MetricaReplicadores; q: InfoQuimica }) {
  const [escolhida, setEscolhida] = useState<number | null>(null);
  const familia = r.familias.find((f) => f.raiz === escolhida) ?? r.familias[0];
  const ribozimas = q.ribozimas ?? [];
  return (
    <>
      <h3>Replicadores</h3>
      {r.transicao && (
        <p class="marco">
          Fase 2 desde o tick {numero.format(r.transicao.tick)}: a família #{r.transicao.familia} chegou à geração{' '}
          {r.transicao.geracao} de cópias e persistiu. Há um snapshot gravado nesse ponto.
        </p>
      )}
      {ribozimas.length > 0 && (
        <p class="nota">
          {ribozimas.map((z, k) => (
            <span key={z.nome} title={`${z.justificativa} Motivo no laço: ${z.motivo}.`}>
              {k > 0 && ' · '}
              {z.rotulo}: {numero.format(r.ribozimas_ativas[k] ?? 0)} células
            </span>
          ))}
        </p>
      )}
      {r.familias.length === 0 ? (
        <p class="nota">Nenhuma fita serviu de molde ainda. Famílias aparecem quando uma fita de 6+ letras é copiada.</p>
      ) : (
        <>
          <table class="zonas cadeias familias">
            <thead>
              <tr>
                <th title="Sequência da fita que deu origem à família (5'→3')">família</th>
                <th title="Cópias livres vivas agora">vivas</th>
                <th title="Maior geração de cópia (a raiz é 0)">ger.</th>
                <th title="Fitas registradas na família">fitas</th>
                <th title="Ticks com cópias vivas sem interrupção">tempo</th>
              </tr>
            </thead>
            <tbody>
              {r.familias.map((f) => (
                <tr
                  key={f.raiz}
                  class={f.raiz === familia?.raiz ? 'escolhida' : undefined}
                  onClick={() => setEscolhida(f.raiz)}
                  title="Clique para ver a árvore"
                >
                  <td class="mono seq">
                    {f.ribozimas > 0 && <b title={`${f.ribozimas} fitas com motivo de ribozima`}>★ </b>}
                    {f.sequencia}
                  </td>
                  <td>{numero.format(f.vivas)}</td>
                  <td>{f.geracao_max}</td>
                  <td>{numero.format(f.registros)}</td>
                  <td>{f.ticks_viva > 0 ? numero.format(f.ticks_viva) : 'extinta'}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <p class="nota">
            {numero.format(r.familias_total)} famílias, {numero.format(r.registros)} fitas registradas. ★ = tem ribozima.
          </p>
          {familia && <Arvore nos={r.arvore.filter((n) => n.familia === familia.raiz)} ribozimas={ribozimas.map((z) => z.rotulo)} />}
        </>
      )}
    </>
  );
}

/**
 * Árvore de linhagens de uma família: a raiz à esquerda, cada geração uma
 * coluna, cada fita uma linha (em ordem de busca em profundidade).
 */
function Arvore({ nos, ribozimas }: { nos: NoLinhagem[]; ribozimas: string[] }) {
  if (nos.length === 0) return null;
  const filhos = new Map<number | null, NoLinhagem[]>();
  const ids = new Set(nos.map((n) => n.id));
  for (const n of nos) {
    const pai = n.pai !== null && ids.has(n.pai) ? n.pai : null;
    (filhos.get(pai) ?? filhos.set(pai, []).get(pai)!).push(n);
  }
  const linhas: { n: NoLinhagem; y: number }[] = [];
  const pos = new Map<number, { x: number; y: number }>();
  const visitar = (n: NoLinhagem) => {
    const y = linhas.length;
    linhas.push({ n, y });
    pos.set(n.id, { x: n.geracao, y });
    for (const f of filhos.get(n.id) ?? []) visitar(f);
  };
  for (const raiz of filhos.get(null) ?? []) visitar(raiz);
  const geracoes = Math.max(...nos.map((n) => n.geracao)) + 1;
  const dx = Math.min(36, 220 / Math.max(geracoes, 1));
  const dy = 14;
  const largura = 12 + geracoes * dx + 110;
  const altura = linhas.length * dy + 8;
  return (
    <div class="arvore">
      <svg width={largura} height={altura} role="img" aria-label="Árvore de linhagens">
        {linhas.map(({ n }) => {
          const p = pos.get(n.id)!;
          const pai = n.pai !== null ? pos.get(n.pai) : undefined;
          if (!pai) return null;
          const [x1, y1, x2, y2] = [8 + pai.x * dx, 8 + pai.y * dy, 8 + p.x * dx, 8 + p.y * dy];
          return <path key={`l${n.id}`} d={`M${x1},${y1} V${y2} H${x2}`} class="ramo" />;
        })}
        {linhas.map(({ n }) => {
          const p = pos.get(n.id)!;
          const [x, y] = [8 + p.x * dx, 8 + p.y * dy];
          const viva = n.vivas > 0;
          const titulo =
            `${n.sequencia} (geração ${n.geracao}, ${n.vivas} cópias vivas, nasceu no tick ${numero.format(n.nascimento)})` +
            (n.ribozima !== null ? ` · ${ribozimas[n.ribozima] ?? 'ribozima'}` : '');
          return (
            <g key={n.id}>
              <title>{titulo}</title>
              <circle cx={x} cy={y} r={n.ribozima !== null ? 4.5 : 3.5} class={`no${viva ? ' viva' : ''}${n.ribozima !== null ? ' ribo' : ''}`} />
              <text x={x + 8} y={y + 4} class={viva ? 'viva' : undefined}>
                {n.sequencia.length > 14 ? `${n.sequencia.slice(0, 13)}…` : n.sequencia}
              </text>
            </g>
          );
        })}
      </svg>
    </div>
  );
}
