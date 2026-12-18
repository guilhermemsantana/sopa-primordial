/** Interface sobre o canvas: barra de controles, informações e legenda. */

import { useEffect } from 'preact/hooks';
import type { Conexao } from '../rede/conexao';
import type { Velocidade } from '../tipos/Velocidade';
import { PALETA } from '../render/paleta';
import type { Selecao } from '../render/renderizador';
import { aviso, conectado, fpsTela, infoMundo, regras, selecao, status } from '../estado/estado';
import { PainelQuimica } from './Quimica';

const NOME_BORDA = { toroidal: 'toroidais', paredes: 'paredes', toro_x: 'laterais dão a volta' } as const;

interface Props {
  conexao: Conexao;
  enquadrar: () => void;
  /** Vai até a molécula selecionada e passa a segui-la. */
  focar: () => void;
  /** Desfaz a seleção. */
  soltar: () => void;
}

const VELOCIDADES: [Velocidade, string, string][] = [
  ['x1', '1x', 'Taxa nominal: 30 ticks por segundo'],
  ['x10', '10x', 'Dez vezes a taxa nominal (300 ticks/s, se a máquina aguentar)'],
  ['maximo', 'Máx', 'O mais rápido que a máquina conseguir'],
];

const numero = new Intl.NumberFormat('pt-BR');
const abreviar = (s: string) => (s.length > 10 ? `${s.slice(0, 4)}…${s.slice(-4)}` : s);
const decimal = new Intl.NumberFormat('pt-BR', { maximumFractionDigits: 1 });

export function App({ conexao, enquadrar, focar, soltar }: Props) {
  const s = status.value;
  const info = infoMundo.value;
  const pausado = s?.pausado ?? false;

  const alternar = () => conexao.enviar({ tipo: pausado ? 'continuar' : 'pausar' });
  const passo = () => conexao.enviar({ tipo: 'passo', ticks: 1 });

  // Atalhos: espaço = play/pausa, "." = passo, "f" = enquadrar, "p" = snapshot,
  // "c" = ir até a molécula selecionada. WASD/QE (voo) ficam em main.tsx.
  useEffect(() => {
    const tecla = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.metaKey || e.ctrlKey) return;
      if (e.key === ' ') {
        e.preventDefault();
        alternar();
      } else if (e.key === '.') passo();
      else if (e.key === 'f') enquadrar();
      else if (e.key === 'c') focar();
      else if (e.key === 'p') conexao.enviar({ tipo: 'salvar_snapshot', rotulo: null });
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
          <button onClick={() => conexao.enviar({ tipo: 'salvar_snapshot', rotulo: null })} title="Salvar snapshot agora (tecla p)">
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
          <dt>Mundo</dt>
          <dd>
            {info
              ? info.config.profundidade
                ? `3D, ${info.config.largura}×${info.config.altura}×${info.config.profundidade}`
                : `2D, ${info.config.largura}×${info.config.altura}`
              : '–'}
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

      {selecao.value && <CartaoMolecula focar={focar} soltar={soltar} />}

      {!conectado.value && <div class="faixa">Sem conexão com o servidor. Tentando de novo…</div>}
      {aviso.value && <div class={aviso.value.erro ? 'aviso erro' : 'aviso'}>{aviso.value.texto}</div>}

      <footer class="dica">
        Arraste para girar · botão direito ou Shift arrasta · roda ou pinça aproxima · WASD voa, Q/E desce e sobe
        (Shift acelera) · clique seleciona, duplo clique segue · F enquadra · espaço pausa
      </footer>
    </div>
  );
}

/**
 * Sequência de uma fita de RNA (5'→3') e, embaixo, a fita pareada com ela
 * (lida de 3' para 5', alinhada letra a letra). A conta selecionada fica destacada.
 */
function SequenciaRna({ s, letra }: { s: Selecao; letra: (tipo: number) => string | undefined }) {
  if (s.fita.length < 2 || !s.fita.every((c) => letra(c.tipo))) return null;
  const pareadas = s.fita.filter((c) => c.par >= 0).length;
  const linha = (f: (c: Selecao['fita'][number]) => string) =>
    s.fita.map((c, k) => (
      <span key={k} class={k === s.posicao ? 'atual' : undefined}>
        {f(c)}
      </span>
    ));
  return (
    <div class="sequencia">
      <div class="fraco">Fita de RNA com {s.fita.length} letras{pareadas ? `, ${pareadas} pareadas` : ''}</div>
      <div class="mono">
        5′-{linha((c) => letra(c.tipo)!)}-3′
      </div>
      {pareadas > 0 && (
        <div class="mono">
          3′-{linha((c) => (c.par >= 0 ? (letra(c.par) ?? '?') : '·'))}-5′
        </div>
      )}
    </div>
  );
}

/** Cartão da molécula selecionada: espécie, onde está e o tamanho da cadeia. */
function CartaoMolecula({ focar, soltar }: { focar: () => void; soltar: () => void }) {
  const s = selecao.value!;
  const q = infoMundo.value?.quimica;
  const esp = q?.especies[s.tipo];
  let zona = '';
  if (q) {
    const z = q.zonas;
    const cfg = infoMundo.value!.config;
    const cx = Math.min(Math.floor((s.x / cfg.largura) * z.colunas), z.colunas - 1);
    const cy = Math.min(Math.floor((s.y / cfg.altura) * z.linhas), z.linhas - 1);
    const prof = cfg.profundidade ?? 0;
    const cz = prof > 0 ? Math.min(Math.floor((s.z / prof) * z.camadas), z.camadas - 1) : 0;
    zona = z.nomes[z.zona[(cz * z.linhas + cy) * z.colunas + cx]] ?? '';
  }
  const NOME_ZONA: Record<string, string> = {
    atmosfera: 'atmosfera', poca: 'poça', argila: 'argila', oceano: 'oceano', fonte: 'fonte hidrotermal', uniforme: 'meio uniforme',
  };
  return (
    <div class="cartao-molecula">
      <div class="titulo">
        <i style={{ background: esp ? `rgb(${esp.cor.join(',')})` : PALETA[s.tipo % PALETA.length] }} />
        <strong>{esp ? esp.rotulo : `Tipo ${s.tipo}`}</strong>
        <button class="fechar" onClick={soltar} title="Desfazer a seleção (Esc)">
          ×
        </button>
      </div>
      {esp && <div class="fraco">{q!.grupos[esp.grupo]} · {decimal.format(esp.massa)} Da</div>}
      {zona && <div>Na {NOME_ZONA[zona] ?? zona}</div>}
      {s.tamanho > 1 && <div>Parte de uma molécula de {s.tamanho} contas ligadas</div>}
      {q && <SequenciaRna s={s} letra={(t) => q.especies[t]?.letra} />}
      <div class="fraco mono">
        ({decimal.format(s.x)}, {decimal.format(s.y)}, {decimal.format(s.z)})
      </div>
      {esp?.justificativa && <p class="fraco">{esp.justificativa}</p>}
      <button onClick={focar} title="Aproxima e segue a molécula (tecla c ou duplo clique)">
        Ir até ela e seguir
      </button>
    </div>
  );
}
