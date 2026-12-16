/**
 * Ponto de entrada da interface.
 *
 * Duas metades independentes: o renderizador WebGL2 (só conhece buffers de
 * partículas) e a interface Preact (painéis e controles). As duas conversam
 * pelo estado central em `estado/`.
 */

import { render } from 'preact';
import './estilo.css';
import { App } from './ui/App';
import { Conexao } from './rede/conexao';
import { Renderizador } from './render/renderizador';
import { conectado, fpsTela, infoMundo, intervencao, mostrarAviso, registrarMetricas, regras, selecao, status } from './estado/estado';

const canvas = document.getElementById('tela') as HTMLCanvasElement;

let renderizador: Renderizador | null = null;
try {
  renderizador = new Renderizador(canvas);
} catch (e) {
  mostrarAviso(String(e), true);
}

let infoAnterior = '';
let ultimoRaio = -1;

const conexao = new Conexao({
  aoConectar: () => (conectado.value = true),
  aoDesconectar: () => (conectado.value = false),
  aoMensagem: (m) => {
    switch (m.tipo) {
      case 'estado':
        infoMundo.value = m.mundo;
        regras.value = m.regras;
        renderizador?.definirMundo(m.mundo.config.largura, m.mundo.config.altura, m.mundo.config.profundidade ?? 0);
        if (infoAnterior !== JSON.stringify(m.mundo.quimica)) {
          infoAnterior = JSON.stringify(m.mundo.quimica);
          renderizador?.definirQuimica(m.mundo.quimica);
        }
        break;
      case 'status': {
        const r = m.status.ultimo_raio;
        if (r && r.tick !== ultimoRaio) {
          if (ultimoRaio !== -1) renderizador?.raio(r.x, r.y, r.z);
          ultimoRaio = r.tick;
        }
        status.value = m.status;
        break;
      }
      case 'metricas':
        registrarMetricas(m.metricas);
        break;
      case 'resposta':
        if (!m.ok) mostrarAviso(m.mensagem, true);
        else if (m.comando === 'salvar_snapshot' || m.comando === 'evento') mostrarAviso(m.mensagem);
        break;
    }
  },
  aoFrame: (f) => renderizador?.receberFrame(f),
});
conexao.iniciar();

// Teclas de voo pressionadas (WASD/setas, Q/E para descer/subir, Shift acelera).
const teclas = new Set<string>();
const VOO: Record<string, [number, number, number]> = {
  w: [0, 0, 1], arrowup: [0, 0, 1], s: [0, 0, -1], arrowdown: [0, 0, -1],
  a: [-1, 0, 0], arrowleft: [-1, 0, 0], d: [1, 0, 0], arrowright: [1, 0, 0],
  e: [0, 1, 0], q: [0, -1, 0],
};
const digitando = (e: Event) => e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement;
addEventListener('keydown', (e) => {
  if (digitando(e) || e.metaKey || e.ctrlKey) return;
  const k = e.key.toLowerCase();
  if (k in VOO) {
    teclas.add(k);
    if (k.startsWith('arrow')) e.preventDefault();
  }
  if (k === 'shift') teclas.add(k);
  if (k === 'escape') renderizador?.selecionar(-1);
});
addEventListener('keyup', (e) => teclas.delete(e.key.toLowerCase()));
addEventListener('blur', () => teclas.clear());

// Laço de desenho, independente da taxa de ticks da simulação.
let quadros = 0;
let inicioJanela = performance.now();
let ultimo = performance.now();
function quadro() {
  const agora = performance.now();
  const dt = Math.min((agora - ultimo) / 1000, 0.1);
  ultimo = agora;
  if (renderizador && teclas.size) {
    let [lado, cima, frente] = [0, 0, 0];
    for (const k of teclas) {
      const v = VOO[k];
      if (v) [lado, cima, frente] = [lado + v[0], cima + v[1], frente + v[2]];
    }
    const rapido = teclas.has('shift') ? 3 : 1;
    renderizador.camera.voar(lado * rapido, cima * rapido, frente * rapido, dt);
  }
  renderizador?.desenhar(dt);
  quadros++;
  if (agora - inicioJanela >= 1000) {
    fpsTela.value = Math.round((quadros * 1000) / (agora - inicioJanela));
    quadros = 0;
    inicioJanela = agora;
  }
  requestAnimationFrame(quadro);
}
requestAnimationFrame(quadro);

// Entrada com o mouse/toque:
//   arrastar (botão esquerdo, um dedo) = girar em volta do ponto central
//   botão direito, Shift + arrastar ou dois dedos = deslizar
//   roda ou pinça = aproximar/afastar (em direção ao cursor)
//   clique = selecionar molécula (ou injetar, se há intervenção pendente)
//   duplo clique = ir até a molécula e segui-la (no vazio: enquadrar)
const ponteiros = new Map<number, { x: number; y: number }>();
let inicioToque: { x: number; y: number } | null = null;
let moveu = false;
let modoDeslizar = false;
let pinca: { dist: number; cx: number; cy: number } | null = null;

const medirPinca = () => {
  const [a, b] = [...ponteiros.values()];
  return { dist: Math.hypot(a.x - b.x, a.y - b.y), cx: (a.x + b.x) / 2, cy: (a.y + b.y) / 2 };
};

canvas.addEventListener('contextmenu', (e) => e.preventDefault());
canvas.addEventListener('pointerdown', (e) => {
  ponteiros.set(e.pointerId, { x: e.clientX, y: e.clientY });
  canvas.setPointerCapture(e.pointerId);
  canvas.classList.add('arrastando');
  if (ponteiros.size === 1) {
    inicioToque = { x: e.clientX, y: e.clientY };
    moveu = false;
    modoDeslizar = e.button === 2 || e.button === 1 || e.shiftKey;
  } else if (ponteiros.size === 2) {
    pinca = medirPinca();
    moveu = true;
  }
});
canvas.addEventListener('pointermove', (e) => {
  const ant = ponteiros.get(e.pointerId);
  if (!ant || !renderizador) return;
  ponteiros.set(e.pointerId, { x: e.clientX, y: e.clientY });
  const cam = renderizador.camera;
  if (ponteiros.size === 2 && pinca) {
    const p = medirPinca();
    if (pinca.dist > 0 && p.dist > 0) cam.zoom(p.dist / pinca.dist, null);
    cam.deslizar(p.cx - pinca.cx, p.cy - pinca.cy, innerHeight);
    pinca = p;
    return;
  }
  const dx = e.clientX - ant.x;
  const dy = e.clientY - ant.y;
  if (inicioToque && Math.hypot(e.clientX - inicioToque.x, e.clientY - inicioToque.y) > 4) moveu = true;
  if (!moveu) return;
  if (modoDeslizar) cam.deslizar(dx, dy, innerHeight);
  else cam.orbitar(dx, dy);
});
const soltar = (e: PointerEvent) => {
  ponteiros.delete(e.pointerId);
  if (ponteiros.size < 2) pinca = null;
  if (ponteiros.size === 0) canvas.classList.remove('arrastando');
};
let ultimaSelecao = -Infinity;
canvas.addEventListener('pointerup', (e) => {
  const clique = ponteiros.size === 1 && !moveu && e.button === 0;
  soltar(e);
  if (!clique || !renderizador) return;
  const iv = intervencao.value;
  if (iv && infoMundo.value) {
    const [x, y, z] = renderizador.pontoNoMundo(e.clientX, e.clientY);
    conexao.enviar({ tipo: 'evento', evento: { tipo: 'injetar', especie: iv.especie, quantidade: iv.quantidade, x, y, z, raio: 10 } });
    intervencao.value = null;
    return;
  }
  const i = renderizador.escolher(e.clientX, e.clientY);
  // Segundo clique de um duplo clique que errou a molécula (ela andou):
  // mantém a seleção para o duplo clique seguir.
  if (i < 0 && performance.now() - ultimaSelecao < 400) return;
  if (i >= 0) ultimaSelecao = performance.now();
  renderizador.selecionar(i);
});
canvas.addEventListener('pointercancel', soltar);
canvas.addEventListener(
  'wheel',
  (e) => {
    e.preventDefault();
    if (!renderizador) return;
    // Pinça no trackpad chega como wheel com ctrlKey (Chrome e Safari).
    const sensibilidade = e.ctrlKey ? 0.01 : 0.0015;
    const fator = Math.exp(-e.deltaY * sensibilidade);
    renderizador.camera.zoom(fator, renderizador.camera.raio(e.clientX, e.clientY, innerWidth, innerHeight));
  },
  { passive: false },
);
canvas.addEventListener('dblclick', (e) => {
  if (!renderizador) return;
  const i = renderizador.escolher(e.clientX, e.clientY);
  if (i >= 0) renderizador.selecionar(i);
  // O primeiro clique do duplo já selecionou; se a molécula andou entre os
  // dois cliques, segue a que ficou selecionada em vez de perder o foco.
  if (renderizador.temSelecao()) renderizador.focarSelecao();
  else renderizador.enquadrar();
});
addEventListener('resize', () => renderizador?.redimensionar());
if (renderizador) renderizador.aoSelecionar = (s) => (selecao.value = s);

render(
  <App
    conexao={conexao}
    enquadrar={() => renderizador?.enquadrar()}
    focar={() => renderizador?.focarSelecao()}
    soltar={() => renderizador?.selecionar(-1)}
  />,
  document.getElementById('app')!,
);
