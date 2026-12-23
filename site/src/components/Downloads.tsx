import { useState, type ReactNode } from 'react'
import { ADVICE, KINDS, REPO, SYSTEMS, formatSize, type Release, type SystemId } from '../downloads'
import { useLang, useT } from '../i18n'

function Command({ children }: { children: string }) {
  const t = useT()
  const [copied, setCopied] = useState(false)
  async function copy() {
    try {
      await navigator.clipboard.writeText(children)
      setCopied(true)
      setTimeout(() => setCopied(false), 2000)
    } catch {
      // Sem permissão para a área de transferência: o texto continua selecionável.
    }
  }
  return (
    <div className="command">
      <code tabIndex={0}>{children}</code>
      <button type="button" onClick={copy} aria-live="polite">
        {copied ? t.copied : t.copy}
      </button>
    </div>
  )
}

function Guide({ system, release }: { system: SystemId; release: Release }) {
  const g = useT().guide
  const steps: Record<SystemId, ReactNode[]> = {
    windows: [g.smartscreen, g.menuWindows],
    debian: [<>{g.aptInstall}<Command>{`sudo apt install ./${release.files.deb.name}`}</Command></>, g.menu],
    fedora: [
      <>{g.rpmInstall}<Command>{`sudo dnf install ./${release.files.rpm.name}`}</Command></>,
      <>{g.ffmpegCheck}<Command>ffmpeg -version</Command></>,
      g.menu,
    ],
    linux: [
      <>{g.appimageRun}<Command>{`chmod +x ${release.files.appimage.name} && ./${release.files.appimage.name}`}</Command></>,
    ],
  }
  return (
    <ol className="guide">
      {steps[system].map((step, i) => (
        <li key={`${system}-${i}`}>{step}</li>
      ))}
    </ol>
  )
}

export function Downloads({ release, detected }: { release: Release; detected: SystemId | null | undefined }) {
  const t = useT()
  const lang = useLang()
  const [chosen, setChosen] = useState<SystemId | null>(null)
  const system = chosen ?? detected ?? 'windows'
  const { best, alt } = ADVICE[system]
  const file = release.files[best]

  return (
    <section className="downloads" id="download" aria-labelledby="dl-title">
      <div className="wrap">
        <h2 id="dl-title">{t.dlTitle}</h2>
        <p className="lead">
          {t.dlVersion(release.version)}. {detected ? t.dlDetected : detected === null && t.dlUnsupported}
        </p>

        <fieldset className="systems">
          <legend>{t.dlChoose}</legend>
          {SYSTEMS.map((id) => (
            <label key={id}>
              <input type="radio" name="system" checked={system === id} onChange={() => setChosen(id)} />
              <span>
                <strong>{t.systems[id].name}</strong>
                {t.systems[id].detail}
              </span>
            </label>
          ))}
        </fieldset>

        <div className="advice">
          <div className="best">
            <p className="tag">{t.recommendedFor(t.systems[system].name)}</p>
            <h3>{t.files[best].name}</h3>
            <p>{t.files[best].why}</p>
            <a className="btn dark" href={file.url}>
              {t.download} <span className="size">{formatSize(file.size, lang)}</span>
            </a>
          </div>
          <div className="after">
            <h3>{t.thenDo}</h3>
            <Guide system={system} release={release} />
            {system === 'windows' && (
              <p className="note">
                {t.guide.windowsUntested} <a href={`${REPO}/issues/new`}>{t.reportIssue}</a>
              </p>
            )}
            {alt && (
              <p className="note">
                <strong>{t.altTitle}:</strong> <a href={release.files[alt].url}>{t.files[alt].name}</a>,{' '}
                {formatSize(release.files[alt].size, lang)}. {t.files[alt].why}
              </p>
            )}
          </div>
        </div>

        <details className="all">
          <summary>{t.allFiles}</summary>
          <ul>
            {KINDS.map((kind) => (
              <li key={kind}>
                <a href={release.files[kind].url}>{release.files[kind].name}</a>
                <span>{formatSize(release.files[kind].size, lang)}</span>
              </li>
            ))}
          </ul>
          <a href={release.url}>{t.releaseNotes}</a>
        </details>
      </div>
    </section>
  )
}
