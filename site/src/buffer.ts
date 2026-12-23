/**
 * Simulação do buffer do app (crates/enxame-core/src/engine/memory.rs), em células de 16 MB:
 * 32 MB à frente da leitura, descarte das menos usadas ao passar do limite, e buffer novo
 * quando a leitura volta a um trecho que já saiu.
 */
export const CELLS = 96
export const CELL_MB = 16
const AHEAD = 2

export interface BufferState {
  pos: number
  limitMb: number
  /** Células na memória, da usada há mais tempo para a mais recente. */
  mem: number[]
  /** Tudo que já foi baixado alguma vez. */
  seen: ReadonlySet<number>
  /** A última mudança precisou baixar de novo um trecho descartado. */
  refetched: boolean
}

export type BufferAction = { type: 'tick' } | { type: 'seek'; pos: number } | { type: 'limit'; mb: number }

function read(state: BufferState, pos: number, jump: boolean): BufferState {
  const lost = state.seen.has(pos) && !state.mem.includes(pos)
  const wanted: number[] = []
  for (let i = Math.min(pos + AHEAD, CELLS - 1); i >= pos; i--) wanted.push(i)
  const kept = lost ? [] : state.mem.filter((c) => !wanted.includes(c))
  const mem = [...kept, ...wanted].slice(-(state.limitMb / CELL_MB))
  return {
    ...state,
    pos,
    mem,
    seen: new Set([...state.seen, ...wanted]),
    refetched: jump ? lost : state.refetched && lost,
  }
}

export function reducer(state: BufferState, action: BufferAction): BufferState {
  switch (action.type) {
    case 'tick':
      return state.pos >= CELLS - 1 ? state : read(state, state.pos + 1, false)
    case 'seek':
      return action.pos === state.pos ? state : read(state, action.pos, true)
    case 'limit':
      return read({ ...state, limitMb: action.mb }, state.pos, false)
  }
}

/** Começa com o filme já andando, para o favo mostrar os três estados. */
export function initialBuffer(): BufferState {
  let s: BufferState = { pos: 0, limitMb: 256, mem: [], seen: new Set(), refetched: false }
  for (let i = 0; i <= 33; i++) s = read(s, i, false)
  return s
}
