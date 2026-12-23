import { StrictMode } from 'react'
import { renderToString } from 'react-dom/server'
import App from './App'
import { REPO } from './downloads'
import { LANGS, STORAGE_KEY, type Lang } from './i18n'

/** Endereço público. Canonical, hreflang, sitemap e prévias de link exigem URL completa. */
export const SITE = 'https://ce4555678.github.io/enxamecast/'

const langs = Object.keys(LANGS) as Lang[]
export const pages = langs.map((lang) => ({ lang, path: LANGS[lang].path, url: SITE + LANGS[lang].path }))

const escape = (s: string) => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;')

/**
 * Só na página em inglês, que é a raiz: leva quem prefere outro idioma para a página dele.
 * A ordem é `?lang=` (endereços antigos), escolha salva, idiomas do navegador.
 */
const redirect = () => {
  const paths = Object.fromEntries(langs.map((l) => [l.split('-')[0], LANGS[l].path]))
  return `<script>(function(){var p=${JSON.stringify(paths)},s=null;try{s=localStorage.getItem('${STORAGE_KEY}')}catch(e){}
var l=[new URLSearchParams(location.search).get('lang'),s].concat(navigator.languages||[]);
for(var i=0;i<l.length;i++){var k=(l[i]||'').toLowerCase().split('-')[0];if(k in p){if(p[k])location.replace(p[k]+location.hash);return}}})()</script>`
}

function head(lang: Lang) {
  const t = LANGS[lang].dict
  const url = SITE + LANGS[lang].path
  const image = `${SITE}og/${lang}.png`
  const app = {
    '@context': 'https://schema.org',
    '@type': 'SoftwareApplication',
    name: 'Enxamecast',
    description: t.metaDescription,
    url,
    image: `${SITE}icon.png`,
    screenshot: [`${SITE}telas/home-${lang}.webp`, `${SITE}telas/library-${lang}.webp`],
    applicationCategory: 'MultimediaApplication',
    operatingSystem: 'Windows 10, Windows 11, Linux',
    downloadUrl: `${url}#download`,
    license: `${REPO}/blob/main/LICENSE`,
    sameAs: REPO,
    inLanguage: langs,
    isAccessibleForFree: true,
    offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' },
  }
  const meta = (attr: string, name: string, content: string) => `<meta ${attr}="${name}" content="${escape(content)}" />`
  return [
    lang === 'en' ? redirect() : '',
    `<title>${escape(t.metaTitle)}</title>`,
    meta('name', 'description', t.metaDescription),
    meta('name', 'robots', 'max-image-preview:large'),
    `<link rel="canonical" href="${url}" />`,
    ...pages.map((p) => `<link rel="alternate" hreflang="${p.lang}" href="${p.url}" />`),
    `<link rel="alternate" hreflang="x-default" href="${SITE}" />`,
    meta('property', 'og:type', 'website'),
    meta('property', 'og:site_name', 'Enxamecast'),
    meta('property', 'og:title', t.metaTitle),
    meta('property', 'og:description', t.metaDescription),
    meta('property', 'og:url', url),
    meta('property', 'og:locale', LANGS[lang].locale),
    ...langs.filter((l) => l !== lang).map((l) => meta('property', 'og:locale:alternate', LANGS[l].locale)),
    meta('property', 'og:image', image),
    meta('property', 'og:image:width', '1200'),
    meta('property', 'og:image:height', '630'),
    meta('property', 'og:image:alt', `Enxamecast. ${t.heroTitle}`),
    meta('name', 'twitter:card', 'summary_large_image'),
    `<script type="application/ld+json">${JSON.stringify(app).replace(/</g, '\\u003c')}</script>`,
  ].filter(Boolean).join('\n    ')
}

export const render = (lang: Lang) => ({
  head: head(lang),
  html: renderToString(
    <StrictMode>
      <App lang={lang} />
    </StrictMode>,
  ),
})
