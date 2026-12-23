import { useEffect, useState, useSyncExternalStore } from 'react'
import { Comb } from './components/Comb'
import { Downloads } from './components/Downloads'
import { ADVICE, FALLBACK, REPO, detectSystem, fetchLatest } from './downloads'
import { LANGS, LangContext, rootFrom, saveLang, type Lang } from './i18n'

const subscribe = () => () => {}

export default function App({ lang }: { lang: Lang }) {
  const [release, setRelease] = useState(FALLBACK)
  // `undefined` no HTML pronto e na hidratação: o sistema só se conhece no navegador.
  const detected = useSyncExternalStore(subscribe, () => detectSystem(), () => undefined)
  const t = LANGS[lang].dict
  const root = rootFrom(lang)
  const shot = (name: string) => `${root}telas/${name}-${lang}.webp`

  useEffect(() => {
    const ctrl = new AbortController()
    // Se o GitHub não responder, os links da versão embutida continuam valendo.
    fetchLatest(ctrl.signal).then(setRelease, () => {})
    return () => ctrl.abort()
  }, [])

  return (
    <LangContext value={lang}>
      <a className="skip" href="#content">{t.skip}</a>
      <header className="masthead">
        <div className="top wrap">
          <a className="brand" href="./">
            {/* A mesma arte do ícone do app (assets/icon.svg), que também é o favicon. */}
            <img className="logo" src={`${root}favicon.svg`} width={48} height={48} alt="" />
            Enxamecast
          </a>
          <nav className="sections">
            <a href="#how">{t.navHow}</a>
            <a href="#libraries">{t.navLibraries}</a>
            <a className="wide" href={REPO}>{t.source}</a>
            <a className="get" href="#download">{t.navDownload}</a>
          </nav>
          <nav className="langs" aria-label={t.language}>
            {(Object.keys(LANGS) as Lang[]).map((l) => (
              <a
                key={l}
                href={`${root}${LANGS[l].path}`}
                hrefLang={l}
                lang={l}
                title={LANGS[l].name}
                aria-current={l === lang ? 'page' : undefined}
                onClick={() => saveLang(l)}
              >
                {LANGS[l].short}
              </a>
            ))}
          </nav>
        </div>
      </header>

      <main id="content" tabIndex={-1}>
        <div className="hero">
          <div className="pitch wrap">
            <h1>{t.heroTitle}</h1>
            <p className="lead">{t.heroLead}</p>
            <div className="act">
              <div className="cta">
                {detected ? (
                  <a
                    className="btn dark"
                    href={release.files[ADVICE[detected].best].url}
                    // O arquivo começa a baixar e a página mostra o que fazer com ele.
                    onClick={() => document.getElementById('download')?.scrollIntoView()}
                  >
                    {t.downloadFor(t.shortNames[detected])}
                  </a>
                ) : (
                  <a className="btn dark" href="#download">{t.seeDownloads}</a>
                )}
                {detected && <a href="#download">{t.otherDownloads}</a>}
              </div>
              <p className="facts">{t.heroFacts}</p>
            </div>
          </div>
          <div className="wrap">
            <Comb />
          </div>
        </div>

        <section className="how wrap" id="how" aria-labelledby="how-title">
          <div>
            <h2 id="how-title">{t.howTitle}</h2>
            <ol className="steps">
              {t.steps.map((s) => (
                <li key={s.title}>
                  <h3>{s.title}</h3>
                  <p>{s.text}</p>
                </li>
              ))}
            </ol>
          </div>
          <img src={shot('home')} alt={t.homeAlt} width={2200} height={1440} loading="lazy" />
        </section>

        <section className="libraries wrap" id="libraries" aria-labelledby="lib-title">
          <div className="lib-text">
            <h2 id="lib-title">{t.libTitle}</h2>
            <div>
              <p>{t.libText}</p>
              <p className="muted">{t.libNote}</p>
            </div>
          </div>
          <img src={shot('library')} alt={t.libAlt} width={2200} height={1440} loading="lazy" />
        </section>

        <section className="know wrap" aria-labelledby="know-title">
          <h2 id="know-title">{t.knowTitle}</h2>
          <dl>
            {t.know.map((k) => (
              <div key={k.q}>
                <dt>{k.q}</dt>
                <dd>{k.a}</dd>
              </div>
            ))}
          </dl>
        </section>

        <Downloads release={release} detected={detected} />
      </main>

      <footer className="wrap">
        <p>{t.footNeutral}</p>
        <div className="foot-links">
          <a href={`${REPO}/blob/main/${LANGS[lang].terms}`}>{t.terms}</a>
          <a href={`${REPO}/blob/main/LICENSE`}>{t.license}</a>
          <a href={REPO}>{t.source}</a>
        </div>
      </footer>
    </LangContext>
  )
}
