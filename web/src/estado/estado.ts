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

import type { Metricas } from '../tipos/Metricas';

/** Métricas mais recentes da química. */
export const metricas = signal<Metricas | null>(null);

/** Série temporal por grupo (um ponto por segundo, últimos 10 minutos). */
export interface Ponto {
  tick: number;
  grupos: number[];
  /** Maior cadeia de cada polímero (na ordem de `Metricas.polimeros`). */
  maiorCadeia: number[];
  /** Lipídios dentro de agregados. */
  lipidiosAgregados: number;
}
export const MAX_PONTOS = 600;
export const serie = signal<Ponto[]>([]);

export function registrarMetricas(m: Metricas) {
  const grupos: number[] = [];
  for (const linha of m.por_zona) linha.forEach((v, g) => (grupos[g] = (grupos[g] ?? 0) + v));
  const anterior = serie.value;
  // Tick voltou (outro mundo ou replay): recomeça a série.
  const base = anterior.length && anterior[anterior.length - 1].tick > m.tick ? [] : anterior;
  serie.value = [
    ...base.slice(-(MAX_PONTOS - 1)),
    {
      tick: m.tick,
      grupos,
      maiorCadeia: m.polimeros.map((p) => p.maior),
      lipidiosAgregados: Math.round(m.lipidios.lipidios * m.lipidios.fracao_agregada),
    },
  ];
  metricas.value = m;
}

/** Intervenção pendente: o próximo clique no mundo injeta esta espécie. */
export const intervencao = signal<{ especie: string; quantidade: number } | null>(null);

import type { Selecao } from '../render/renderizador';

/** Molécula selecionada no 3D (clique), para o cartão de detalhes. */
export const selecao = signal<Selecao | null>(null);
