/** Estado central da interface (sinais do Preact). */

import { signal } from '@preact/signals';
import type { InfoMundo } from '../tipos/InfoMundo';
import type { Regras } from '../tipos/Regras';
import type { Status } from '../tipos/Status';

export const conectado = signal(false);
export const infoMundo = signal<InfoMundo | null>(null);
export const regras = signal<Regras | null>(null);
export const status = signal<Status | null>(null);
/** Frames desenhados por segundo no navegador. */
export const fpsTela = signal(0);
/** Mensagens curtas para o usuário (respostas de comandos). */
export const aviso = signal<{ texto: string; erro: boolean } | null>(null);

let timerAviso: ReturnType<typeof setTimeout> | undefined;
export function mostrarAviso(texto: string, erro = false) {
  aviso.value = { texto, erro };
  clearTimeout(timerAviso);
  timerAviso = setTimeout(() => (aviso.value = null), erro ? 6000 : 2500);
}
