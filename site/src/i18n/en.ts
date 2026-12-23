import type { FileKind, SystemId } from '../downloads'

/** Inglês é o idioma de referência: os outros precisam ter exatamente os mesmos textos. */
export const en = {
  metaTitle: 'Enxamecast: stream torrents on Windows and Linux',
  metaDescription:
    'A free app for Windows and Linux that opens a magnet link and plays the video in its own window, keeping only a slice in memory.',
  skip: 'Skip to content',
  language: 'Language',
  navHow: 'How it works',
  navLibraries: 'Libraries',
  navDownload: 'Download',
  source: 'Source code',

  heroTitle: 'Watch while the torrent arrives',
  heroLead:
    'Enxamecast opens a magnet link, lists the videos in the torrent and plays the one you pick in its own window. Only a slice stays in memory, and the video is never written to disk.',
  downloadFor: (system: string) => `Download for ${system}`,
  seeDownloads: 'See downloads',
  otherDownloads: 'Other systems and formats',
  heroFacts: 'Free and open source, for 64-bit computers.',

  combTitle: 'What stays in memory during a film',
  combHint: 'Each cell is about 1 minute of a 1.5 GB film. Drag to skip around.',
  play: 'Play',
  pause: 'Pause',
  position: 'Position in the film',
  minute: (n: number) => `Minute ${n}`,
  minuteOf: (n: number, total: number) => `Minute ${n} of ${total}`,
  buffer: 'Buffer',
  inMemory: 'In memory',
  onDisk: 'Video on disk',
  legendMemory: 'In memory',
  legendGone: 'Already discarded',
  legendAhead: 'Not downloaded yet',
  refetch: 'That part had left memory, so the app downloads it again. A bigger buffer makes this rarer.',

  howTitle: 'From the link to the film',
  steps: [
    { title: 'Paste the magnet', text: 'The app fetches only the file list first. Next time, the same torrent opens right away.' },
    { title: 'Pick the video', text: 'In a series, the next episode starts by itself when one ends.' },
    { title: 'Watch', text: 'What you are watching downloads first. If you stop halfway, the app remembers where you were.' },
  ],
  homeAlt: 'Enxamecast home screen, with the field for the magnet link and the list of recently opened torrents',

  libTitle: 'Your shelf, in a file you can share',
  libText:
    'Group videos into libraries, with your own titles, notes and posters. Export one to an .enxamecast file and whoever receives it opens the same shelf in their app.',
  libNote: 'The app comes empty. The example shows open movies from the Blender Foundation.',
  libAlt: 'A library in Enxamecast with posters for open movies such as Sintel and Big Buck Bunny',

  knowTitle: 'Good to know first',
  know: [
    { q: 'Do I need to install anything else?', a: 'Rarely. FFmpeg, which the app uses to read the videos, is included in the Windows installers and the AppImage, and the .deb installs your distribution’s. Only with the .rpm you may need to install it separately, and the steps are below.' },
    { q: 'Which videos play?', a: 'MP4 with H.264 and AAC plays directly. FFmpeg converts the rest on the fly, up to 1080p, which uses more CPU. Text subtitles work; image-based ones (PGS and VobSub) do not appear.' },
    { q: 'Do I send data to other people?', a: 'Yes, like any torrent app: while a video plays, the parts in memory also go to others watching it. You can limit this or turn it off in Settings.' },
    { q: 'Does it come with films?', a: 'No. Enxamecast has no catalogue or search and does not recommend content. Only open what you have the right to watch.' },
  ],

  dlTitle: 'Download Enxamecast',
  dlVersion: (v: string) => `Version ${v}`,
  dlChoose: 'What do you use?',
  dlDetected: 'We picked the system you seem to be on.',
  dlUnsupported: 'There is no version for this device. Enxamecast runs on computers with Windows or Linux.',
  recommendedFor: (system: string) => `Recommended for ${system}`,
  download: 'Download',
  thenDo: 'After downloading',
  altTitle: 'Other option',
  copy: 'Copy',
  copied: 'Copied',
  allFiles: 'All files',
  releaseNotes: 'See this version on GitHub',
  systems: {
    windows: { name: 'Windows', detail: '10 or 11' },
    debian: { name: 'Ubuntu, Mint, Debian', detail: 'and Pop!_OS' },
    fedora: { name: 'Fedora, openSUSE', detail: 'and others that use .rpm' },
    linux: { name: 'Another Linux', detail: 'or without installing' },
  } satisfies Record<SystemId, { name: string; detail: string }>,
  shortNames: { windows: 'Windows', debian: 'Linux', fedora: 'Linux', linux: 'Linux' } satisfies Record<SystemId, string>,
  files: {
    exe: { name: 'Installer (.exe)', why: 'The simplest way to install on your own computer.' },
    msi: { name: 'MSI package (.msi)', why: 'For IT teams that install on several computers.' },
    deb: { name: '.deb package', why: 'Installs everything the app needs, FFmpeg included. Works on Ubuntu 22.04, Mint 21, Debian 12 or newer.' },
    rpm: { name: '.rpm package', why: 'Adds Enxamecast to your applications menu through the system’s package manager.' },
    appimage: { name: 'AppImage', why: 'Runs without installing, on any distribution with glibc 2.34 or newer. It is a larger file because it carries its libraries.' },
  } satisfies Record<FileKind, { name: string; why: string }>,
  guide: {
    smartscreen: 'Open the installer. If Windows says it protected your PC, choose “More info” and “Run anyway”: this appears because the installer is not digitally signed.',
    menuWindows: 'Open Enxamecast from the Start menu.',
    windowsUntested: 'The Windows version is new and has not been tested yet. If something fails, tell us on GitHub.',
    aptInstall: 'In the folder with the file, open a terminal and run:',
    menu: 'Open Enxamecast from the applications menu.',
    rpmInstall: 'In the folder with the file, open a terminal and run (on openSUSE, use zypper instead of dnf):',
    ffmpegCheck: 'Check that FFmpeg is installed. If the command is not found, install it from your distribution.',
    appimageRun: 'In the folder with the file, open a terminal, make it executable and open it:',
  },
  reportIssue: 'Report a problem',

  footNeutral: 'Enxamecast is a neutral tool: it does not include, host or recommend any content.',
  terms: 'Terms of use',
  license: 'MIT license',
}

export type Dict = typeof en
