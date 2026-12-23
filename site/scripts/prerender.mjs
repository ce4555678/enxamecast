// Roda depois do `vite build`: grava uma página HTML pronta por idioma e o sitemap,
// para buscadores e prévias de link lerem o conteúdo sem executar JavaScript.
import { mkdir, readFile, readdir, writeFile } from 'node:fs/promises'
import { pages, render } from '../node_modules/.ssr/entry-server.js'

const dist = new URL('../dist/', import.meta.url)
const template = await readFile(new URL('index.html', dist), 'utf8')

/** Troca exatamente uma marca do modelo; falha se o index.html mudar e ela sumir. */
function put(html, mark, value) {
  if (html.split(mark).length !== 2) throw new Error(`index.html precisa ter "${mark}" uma única vez`)
  return html.replace(mark, () => value)
}

// As duas fontes da primeira tela, para o texto não trocar de letra ao carregar.
const assets = await readdir(new URL('assets/', dist))
const fonts = [/^big-shoulders-display-latin-wght-normal-.*\.woff2$/, /^barlow-latin-400-normal-.*\.woff2$/].map((re) => {
  const file = assets.find((f) => re.test(f))
  if (!file) throw new Error(`Fonte não encontrada no build: ${re}`)
  return `<link rel="preload" as="font" type="font/woff2" href="./assets/${file}" crossorigin />`
})

for (const { lang, path } of pages) {
  const { head, html } = render(lang)
  let page = put(template, '<title>Enxamecast</title>', fonts.join('\n    '))
  // As páginas dos outros idiomas ficam uma pasta abaixo dos arquivos.
  if (path) page = page.replace(/(href|src)="\.\//g, '$1="../')
  page = put(page, '<meta name="viewport"', `${head}\n    <meta name="viewport"`)
  page = put(page, '<html lang="en">', `<html lang="${lang}">`)
  page = put(page, '<div id="root"></div>', `<div id="root">${html}</div>`)
  await mkdir(new URL(path, dist), { recursive: true })
  await writeFile(new URL(`${path}index.html`, dist), page)
}

const alternates = pages.map((p) => `    <xhtml:link rel="alternate" hreflang="${p.lang}" href="${p.url}"/>`).join('\n')
await writeFile(
  new URL('sitemap.xml', dist),
  `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">
${pages.map((p) => `  <url>\n    <loc>${p.url}</loc>\n${alternates}\n  </url>`).join('\n')}
</urlset>
`,
)
console.log(`Páginas prontas: ${pages.map((p) => `/${p.path}`).join(' ')}`)
