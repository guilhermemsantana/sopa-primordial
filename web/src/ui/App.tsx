/** Interface sobre o canvas: barra de controles, informações e legenda. */

import { useEffect } from 'preact/hooks';
import type { Conexao } from '../rede/conexao';
import type { Velocidade } from '../tipos/Velocidade';
import { PALETA } from '../render/paleta';
import { aviso, conectado, fpsTela, infoMundo, regras, status } from '../estado/estado';
import { PainelQuimica } from './Quimica';

const NOME_BORDA = { toroidal: 'toroidais', paredes: 'paredes', toro_x: 'laterais dão a volta' } as const;

interface Props {
  conexao: Conexao;
  enquadrar: () => void;
}

const VELOCIDADES: [Velocidade, string, string][] = [
  ['x1', '1x', 'Taxa nominal: 30 ticks por segundo'],
  ['x10', '10x', 'Dez vezes a taxa nominal (300 ticks/s, se a máquina aguentar)'],
  ['maximo', 'Máx', 'O mais rápido que a máquina conseguir'],
];

const numero = new Intl.NumberFormat('pt-BR');
const abreviar = (s: string) => (s.length > 10 ? `${s.slice(0, 4)}…${s.slice(-4)}` : s);
const decimal = new Intl.NumberFormat('pt-BR', { maximumFractionDigits: 1 });

export function App({ conexao, enquadrar }: Props) {
  const s = status.value;
  const info = infoMundo.value;
  const pausado = s?.pausado ?? false;

  const alternar = () => conexao.enviar({ tipo: pausado ? 'continuar' : 'pausar' });
  const passo = () => conexao.enviar({ tipo: 'passo', ticks: 1 });

  // Atalhos: espaço = play/pausa, "." = passo, "f" = enquadrar, "s" = snapshot.
  useEffect(() => {
    const tecla = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement) return;
      if (e.key === ' ') {
        e.preventDefault();
        alternar();
      } else if (e.key === '.') passo();
      else if (e.key === 'f') enquadrar();
      else if (e.key === 's') conexao.enviar({ tipo: 'salvar_snapshot', rotulo: null });
    };
    addEventListener('keydown', tecla);
    return () => removeEventListener('keydown', tecla);
  });

  return (
    <div class="interface">
      <header class="barra">
        <div class="marca">
          <span class={conectado.value ? 'luz ligada' : 'luz'} title={conectado.value ? 'Conectado' : 'Reconectando…'} />
          <strong>Sopa Primordial</strong>
          {info && <span class="fraco">{info.nome}</span>}
        </div>

        <div class="grupo">
          <button class="principal" onClick={alternar} title="Play/pausa (espaço)">
            {pausado ? '▶ Rodar' : '❚❚ Pausar'}
          </button>
          <button onClick={passo} title="Avança um tick e pausa (tecla .)">
            Passo
          </button>
        </div>

        <div class="grupo segmentado" role="group" aria-label="Velocidade">
          {VELOCIDADES.map(([v, rotulo, dica]) => (
            <button
              key={v}
              class={s?.velocidade === v ? 'ativo' : ''}
              title={dica}
              onClick={() => conexao.enviar({ tipo: 'velocidade', velocidade: v })}
            >
              {rotulo}
            </button>
          ))}
        </div>

        <div class="grupo">
          <button onClick={() => conexao.enviar({ tipo: 'salvar_snapshot', rotulo: null })} title="Salvar snapshot agora (tecla s)">
            Salvar snapshot
          </button>
          <button onClick={enquadrar} title="Enquadrar o mundo inteiro (tecla f ou duplo clique)">
            Enquadrar
          </button>
        </div>
      </header>

      <aside class="painel">
        <dl>
          <dt>Tick</dt>
          <dd>{s ? numero.format(s.tick) : '–'}</dd>
          <dt>Ticks/s</dt>
          <dd>{s ? decimal.format(s.ticks_por_segundo) : '–'}</dd>
          <dt>{info?.quimica ? 'Moléculas' : 'Partículas'}</dt>
          <dd>{s ? numero.format(s.num_particulas) : '–'}</dd>
          <dt>Energia cinética</dt>
          <dd>{s ? numero.format(Math.round(s.energia_cinetica)) : '–'}</dd>
          <dt>Quadros/s (tela)</dt>
          <dd>{fpsTela.value}</dd>
          <dt>Semente</dt>
          <dd>
            {info ? (
              <button
                class="semente"
                title={`${info.config.semente} (clique para copiar)`}
                onClick={() => navigator.clipboard?.writeText(String(info.config.semente))}
              >
                {abreviar(String(info.config.semente))}
              </button>
            ) : (
              '–'
            )}
          </dd>
          <dt>Bordas</dt>
          <dd>{info ? NOME_BORDA[info.config.borda] : '–'}</dd>
          <dt>Último snapshot</dt>
          <dd>{s?.ultimo_snapshot != null ? `tick ${numero.format(s.ultimo_snapshot)}` : 'ao abrir'}</dd>
        </dl>
        {regras.value && !info?.quimica && (
          <div class="legenda">
            {Array.from({ length: regras.value.num_tipos }, (_, i) => (
              <span key={i} class="tipo" title={`Tipo ${i}`}>
                <i style={{ background: PALETA[i % PALETA.length] }} />
                {i}
              </span>
            ))}
          </div>
        )}
      </aside>

      {info?.quimica && <PainelQuimica q={info.quimica} />}

      {!conectado.value && <div class="faixa">Sem conexão com o servidor. Tentando de novo…</div>}
      {aviso.value && <div class={aviso.value.erro ? 'aviso erro' : 'aviso'}>{aviso.value.texto}</div>}

      <footer class="dica">Arraste para mover · roda ou pinça para zoom · espaço pausa · duplo clique enquadra</footer>
    </div>
  );
}
