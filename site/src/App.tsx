import { useEffect, useState } from 'react'
import { Comb } from './components/Comb'
import { Downloads } from './components/Downloads'
import { ADVICE, FALLBACK, REPO, detectSystem, fetchLatest } from './downloads'
import { LANGS, LangContext, initialLang, saveLang, type Lang } from './i18n'

function Logo() {
  return (
    <svg className="logo" viewBox="0 0 64 64" aria-hidden="true">
      <rect x="2" y="2" width="60" height="60" rx="14" />
      <polygon points="25,20 25,44 45,32" />
    </svg>
  )
}

const shot = (name: string, lang: Lang) => `${import.meta.env.BASE_URL}telas/${name}-${lang}.webp`

export default function App() {
  const [lang, setLang] = useState<Lang>(initialLang)
  const [release, setRelease] = useState(FALLBACK)
  const [detected] = useState(() => detectSystem())
  const t = LANGS[lang].dict

  useEffect(() => {
    document.documentElement.lang = lang
    document.title = t.metaTitle
    document.querySelector('meta[name="description"]')?.setAttribute('content', t.metaDescription)
  }, [lang, t])

  useEffect(() => {
    const ctrl = new AbortController()
    // Se o GitHub não responder, os links da versão embutida continuam valendo.
    fetchLatest(ctrl.signal).then(setRelease, () => {})
    return () => ctrl.abort()
  }, [])

  function changeLang(next: Lang) {
    setLang(next)
    saveLang(next)
  }

  return (
    <LangContext value={lang}>
      <a className="skip" href="#content">{t.skip}</a>
      <header className="masthead">
        <div className="top wrap">
          <a className="brand" href="./">
            <Logo />
            Enxamecast
          </a>
          <nav>
            <a href="#how">{t.navHow}</a>
            <a href="#libraries">{t.navLibraries}</a>
            <a href="#download">{t.navDownload}</a>
            <a className="wide" href={REPO}>{t.source}</a>
          </nav>
          <select aria-label={t.language} value={lang} onChange={(e) => changeLang(e.target.value as Lang)}>
            {(Object.keys(LANGS) as Lang[]).map((l) => (
              <option key={l} value={l} lang={l}>{LANGS[l].name}</option>
            ))}
          </select>
        </div>
      </header>

      <main id="content" tabIndex={-1}>
        <div className="hero">
          <div className="pitch wrap">
            <h1>{t.heroTitle}</h1>
            <div className="pitch-side">
              <p>{t.heroLead}</p>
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
          <img src={shot('home', lang)} alt={t.homeAlt} width={2200} height={1440} loading="lazy" />
        </section>

        <section className="libraries wrap" id="libraries" aria-labelledby="lib-title">
          <div className="lib-text">
            <h2 id="lib-title">{t.libTitle}</h2>
            <div>
              <p>{t.libText}</p>
              <p className="muted">{t.libNote}</p>
            </div>
          </div>
          <img src={shot('library', lang)} alt={t.libAlt} width={2200} height={1440} loading="lazy" />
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
