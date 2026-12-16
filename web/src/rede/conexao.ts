/**
 * Conexão WebSocket com o servidor, com reconexão automática.
 *
 * Controle de fluxo: a cada frame binário recebido, responde `pronto`. O
 * servidor só manda o próximo frame (sempre o mais recente) depois disso, então
 * um navegador lento recebe menos frames sem atrasar a simulação.
 */

import type { MensagemCliente } from '../tipos/MensagemCliente';
import type { MensagemServidor } from '../tipos/MensagemServidor';
import { decodificarFrame, type Frame } from './frame';

export interface Ouvintes {
  aoConectar(): void;
  aoDesconectar(): void;
  aoMensagem(m: MensagemServidor): void;
  aoFrame(f: Frame): void;
}

export class Conexao {
  private ws: WebSocket | null = null;
  private espera = 500;

  constructor(private readonly ouvintes: Ouvintes) {}

  iniciar() {
    const proto = location.protocol === 'https:' ? 'wss' : 'ws';
    const ws = new WebSocket(`${proto}://${location.host}/ws`);
    ws.binaryType = 'arraybuffer';
    this.ws = ws;
    ws.onopen = () => {
      this.espera = 500;
      this.ouvintes.aoConectar();
    };
    ws.onmessage = (e) => {
      if (typeof e.data === 'string') {
        this.ouvintes.aoMensagem(JSON.parse(e.data) as MensagemServidor);
        return;
      }
      try {
        const f = decodificarFrame(e.data as ArrayBuffer);
        this.ouvintes.aoFrame(f);
        this.enviar({ tipo: 'pronto', seq: f.seq });
      } catch (err) {
        console.error('frame inválido', err);
      }
    };
    ws.onclose = () => {
      this.ws = null;
      this.ouvintes.aoDesconectar();
      setTimeout(() => this.iniciar(), this.espera);
      this.espera = Math.min(this.espera * 2, 5000);
    };
  }

  enviar(m: MensagemCliente) {
    if (this.ws?.readyState === WebSocket.OPEN) this.ws.send(JSON.stringify(m));
  }
}
