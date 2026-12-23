import { useEffect, useReducer, useState, useSyncExternalStore, type PointerEvent } from 'react'
import { CELLS, CELL_MB, initialBuffer, reducer } from '../buffer'
import { useLang, useT } from '../i18n'

const LIMITS = [64, 256, 512]
const R = 20
const H = Math.sqrt(3) * R

function useMedia(query: string) {
  return useSyncExternalStore(
    (cb) => {
      const m = matchMedia(query)
      m.addEventListener('change', cb)
      return () => m.removeEventListener('change', cb)
    },
    () => matchMedia(query).matches,
    () => false,
  )
}

/** Hexágono deitado, um pouco menor que a malha para deixar a parede de cera entre as células. */
const hexagon = (r: number) =>
  Array.from({ length: 6 }, (_, i) => {
    const a = (Math.PI / 3) * i
    return `${(r * Math.cos(a)).toFixed(2)},${(r * Math.sin(a)).toFixed(2)}`
  }).join(' ')
const POINTS = hexagon(R - 1.6)

/** O favo é a linha do tempo do filme: as células correm em colunas, da esquerda para a direita. */
export function Comb() {
  const t = useT()
  const lang = useLang()
  const [state, dispatch] = useReducer(reducer, undefined, initialBuffer)
  // Até a pessoa escolher, anda sozinho, a não ser que ela prefira menos movimento.
  const [choice, setChoice] = useState<boolean | null>(null)
  const reduced = useMedia('(prefers-reduced-motion: reduce)')
  const playing = choice ?? !reduced
  const rows = useMedia('(max-width: 720px)') ? 8 : 4
  const cols = CELLS / rows
  const ended = state.pos >= CELLS - 1

  useEffect(() => {
    if (!playing || ended) return
    const id = setInterval(() => dispatch({ type: 'tick' }), 900)
    return () => clearInterval(id)
  }, [playing, ended])

  const width = R * (1.5 * cols + 0.5)
  const height = H * (rows + 0.5)

  function seekFromPointer(e: PointerEvent<SVGSVGElement>) {
    const box = e.currentTarget.getBoundingClientRect()
    const x = ((e.clientX - box.left) / box.width) * width
    const y = ((e.clientY - box.top) / box.height) * height
    const col = Math.max(0, Math.min(cols - 1, Math.round((x - R) / (1.5 * R))))
    const row = Math.max(0, Math.min(rows - 1, Math.round((y - H / 2 - (col % 2) * (H / 2)) / H)))
    dispatch({ type: 'seek', pos: col * rows + row })
  }

  const n = new Intl.NumberFormat(lang)
  const inMemory = new Set(state.mem)

  function togglePlay() {
    if (ended) dispatch({ type: 'seek', pos: 0 })
    setChoice(ended || !playing)
  }

  return (
    <section className="comb" aria-labelledby="comb-title">
      <div className="comb-head">
        <h2 id="comb-title">{t.combTitle}</h2>
        <p>{t.combHint}</p>
      </div>

      <svg
        className="comb-cells"
        viewBox={`0 0 ${width} ${height}`}
        aria-hidden="true"
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId)
          seekFromPointer(e)
        }}
        onPointerMove={(e) => e.buttons === 1 && seekFromPointer(e)}
      >
        {Array.from({ length: CELLS }, (_, i) => {
          const col = Math.floor(i / rows)
          const x = R + col * 1.5 * R
          const y = H / 2 + (i % rows) * H + (col % 2) * (H / 2)
          const kind = i === state.pos ? 'now' : inMemory.has(i) ? 'mem' : state.seen.has(i) ? 'gone' : 'ahead'
          return (
            <g key={i} transform={`translate(${x.toFixed(2)} ${y.toFixed(2)})`} className={`cell ${kind}`}>
              <polygon points={POINTS} />
              {kind === 'now' && <path d="M-4.5 -7.5 L8 0 L-4.5 7.5 Z" />}
            </g>
          )
        })}
      </svg>

      <div className="comb-bar">
        <button type="button" className="round" onClick={togglePlay} aria-label={playing && !ended ? t.pause : t.play}>
          <svg viewBox="0 0 24 24" aria-hidden="true">
            {playing && !ended ? <path d="M7 5h4v14H7zM13 5h4v14h-4z" /> : <path d="M8 4.5 19.5 12 8 19.5z" />}
          </svg>
        </button>
        <input
          type="range"
          min={0}
          max={CELLS - 1}
          value={state.pos}
          onChange={(e) => dispatch({ type: 'seek', pos: Number(e.target.value) })}
          aria-label={t.position}
          aria-valuetext={t.minuteOf(state.pos + 1, CELLS)}
        />
        <output className="minute">{t.minute(state.pos + 1)}</output>
      </div>

      <div className="comb-foot">
        <ul className="legend">
          <li className="mem">{t.legendMemory}</li>
          <li className="gone">{t.legendGone}</li>
          <li className="ahead">{t.legendAhead}</li>
        </ul>
        <fieldset className="limits">
          <legend>{t.buffer}</legend>
          {LIMITS.map((mb) => (
            <label key={mb}>
              <input
                type="radio"
                name="buffer"
                checked={state.limitMb === mb}
                onChange={() => dispatch({ type: 'limit', mb })}
              />
              <span>{mb} MB</span>
            </label>
          ))}
        </fieldset>
        <dl className="readout">
          <div>
            <dt>{t.inMemory}</dt>
            <dd>{n.format(state.mem.length * CELL_MB)} MB</dd>
          </div>
          <div>
            <dt>{t.onDisk}</dt>
            <dd>0 MB</dd>
          </div>
        </dl>
      </div>
      <p className="refetch" role="status">
        {state.refetched && t.refetch}
      </p>
    </section>
  )
}
