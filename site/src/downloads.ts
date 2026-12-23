export const REPO = 'https://github.com/ce4555678/enxamecast'
const API = 'https://api.github.com/repos/ce4555678/enxamecast/releases/latest'

export type FileKind = 'exe' | 'msi' | 'deb' | 'rpm' | 'appimage'
export type SystemId = 'windows' | 'debian' | 'fedora' | 'linux'

export interface Asset {
  name: string
  url: string
  size: number
}
export interface Release {
  version: string
  url: string
  files: Record<FileKind, Asset>
}

export const KINDS: FileKind[] = ['exe', 'msi', 'deb', 'rpm', 'appimage']
export const SYSTEMS: SystemId[] = ['windows', 'debian', 'fedora', 'linux']

/** Para cada sistema: o arquivo recomendado e a alternativa. */
export const ADVICE: Record<SystemId, { best: FileKind; alt?: FileKind }> = {
  windows: { best: 'exe', alt: 'msi' },
  debian: { best: 'deb', alt: 'appimage' },
  fedora: { best: 'rpm', alt: 'appimage' },
  linux: { best: 'appimage' },
}

const asset = (name: string, size: number): Asset => ({ name, size, url: `${REPO}/releases/download/v0.1.3/${name}` })

/** Usada até o GitHub responder, ou se ele não responder. */
export const FALLBACK: Release = {
  version: '0.1.3',
  url: `${REPO}/releases/tag/v0.1.3`,
  files: {
    exe: asset('Enxamecast_0.1.3_x64-setup.exe', 65186141),
    msi: asset('Enxamecast_0.1.3_x64_en-US.msi', 89505792),
    deb: asset('Enxamecast_0.1.3_amd64.deb', 10196968),
    rpm: asset('Enxamecast-0.1.3-1.x86_64.rpm', 10201486),
    appimage: asset('Enxamecast_0.1.3_amd64.AppImage', 215554552),
  },
}

interface ApiRelease {
  tag_name: string
  html_url: string
  assets: { name: string; size: number; browser_download_url: string }[]
}

/** Última versão publicada. Rejeita se faltar algum instalador, para nunca misturar versões. */
export async function fetchLatest(signal: AbortSignal): Promise<Release> {
  const res = await fetch(API, { signal, headers: { Accept: 'application/vnd.github+json' } })
  if (!res.ok) throw new Error(`GitHub respondeu ${res.status}`)
  const data = (await res.json()) as ApiRelease
  const files = {} as Record<FileKind, Asset>
  for (const kind of KINDS) {
    const found = data.assets.find((a) => a.name.toLowerCase().endsWith(`.${kind}`))
    if (!found) throw new Error(`A versão ${data.tag_name} não tem .${kind}`)
    files[kind] = { name: found.name, size: found.size, url: found.browser_download_url }
  }
  return { version: data.tag_name.replace(/^v/, ''), url: data.html_url, files }
}

/** `null` = aparelho sem versão (macOS, celular) ou desconhecido. */
export function detectSystem(ua = navigator.userAgent): SystemId | null {
  if (/Android|iPhone|iPad|iPod|Macintosh|CrOS/i.test(ua)) return null
  if (/Windows NT/i.test(ua)) return 'windows'
  if (/Fedora|SUSE|Red Hat|CentOS/i.test(ua)) return 'fedora'
  // O navegador quase nunca diz a distribuição; a família Debian é a mais comum.
  if (/Linux|X11/i.test(ua)) return 'debian'
  return null
}

export function formatSize(bytes: number, lang: string) {
  return `${new Intl.NumberFormat(lang, { maximumFractionDigits: 0 }).format(bytes / 1e6)} MB`
}
