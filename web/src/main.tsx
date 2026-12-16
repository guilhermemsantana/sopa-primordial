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
import { conectado, fpsTela, infoMundo, mostrarAviso, regras, status } from './estado/estado';

const canvas = document.getElementById('tela') as HTMLCanvasElement;

let renderizador: Renderizador | null = null;
try {
  renderizador = new Renderizador(canvas);
} catch (e) {
  mostrarAviso(String(e), true);
}

const conexao = new Conexao({
  aoConectar: () => (conectado.value = true),
  aoDesconectar: () => (conectado.value = false),
  aoMensagem: (m) => {
    switch (m.tipo) {
      case 'estado':
        infoMundo.value = m.mundo;
        regras.value = m.regras;
        renderizador?.definirMundo(m.mundo.config.largura, m.mundo.config.altura, m.mundo.config.borda === 'toroidal');
        break;
      case 'status':
        status.value = m.status;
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

// Laço de desenho, independente da taxa de ticks da simulação.
let quadros = 0;
let inicioJanela = performance.now();
function quadro() {
  renderizador?.desenhar();
  quadros++;
  const agora = performance.now();
  if (agora - inicioJanela >= 1000) {
    fpsTela.value = Math.round((quadros * 1000) / (agora - inicioJanela));
    quadros = 0;
    inicioJanela = agora;
  }
  requestAnimationFrame(quadro);
}
requestAnimationFrame(quadro);

// Entrada: arrastar para mover, roda/pinça para zoom.
let arrastando: { x: number; y: number } | null = null;
canvas.addEventListener('pointerdown', (e) => {
  arrastando = { x: e.clientX, y: e.clientY };
  canvas.setPointerCapture(e.pointerId);
  canvas.classList.add('arrastando');
});
canvas.addEventListener('pointermove', (e) => {
  if (!arrastando || !renderizador) return;
  renderizador.camera.arrastar(e.clientX - arrastando.x, e.clientY - arrastando.y);
  arrastando = { x: e.clientX, y: e.clientY };
});
const soltar = () => {
  arrastando = null;
  canvas.classList.remove('arrastando');
};
canvas.addEventListener('pointerup', soltar);
canvas.addEventListener('pointercancel', soltar);
canvas.addEventListener(
  'wheel',
  (e) => {
    e.preventDefault();
    // Pinça no trackpad chega como wheel com ctrlKey (Chrome e Safari).
    const sensibilidade = e.ctrlKey ? 0.01 : 0.0015;
    const fator = Math.exp(-e.deltaY * sensibilidade);
    renderizador?.camera.zoom(fator, e.clientX, e.clientY, innerWidth, innerHeight);
  },
  { passive: false },
);
canvas.addEventListener('dblclick', () => renderizador?.enquadrar());
addEventListener('resize', () => renderizador?.redimensionar());

render(<App conexao={conexao} enquadrar={() => renderizador?.enquadrar()} />, document.getElementById('app')!);
