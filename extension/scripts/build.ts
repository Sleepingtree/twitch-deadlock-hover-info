// Builds dist/ and extension.zip, the file to upload to Twitch. With --demo: dist-demo/ and
// extension-demo.zip, which show a made-up build, to try the overlay on Twitch without the
// detector. Not minified: Twitch's review wants readable JavaScript.
import { cp, readdir, rm } from 'node:fs/promises'

const ROOT = `${import.meta.dir}/..`
const demo = process.argv.includes('--demo')
const DIST = `${ROOT}/${demo ? 'dist-demo' : 'dist'}`
const ZIP = demo ? 'extension-demo.zip' : 'extension.zip'
// Twitch's default names, set under Asset Hosting in its console.
const PAGES = ['video_overlay.html', 'panel.html', 'config.html']

await rm(DIST, { recursive: true, force: true })
const result = await Bun.build({
  entrypoints: PAGES.map((page) => `${ROOT}/src/${page}`),
  outdir: DIST,
  publicPath: './',
  define: { 'process.env.NODE_ENV': '"production"', 'process.env.DEMO': demo ? '"1"' : '"0"' },
})
if (!result.success) throw new AggregateError(result.logs, 'Build failed')
await cp(`${ROOT}/../data/icons`, `${DIST}/icons`, { recursive: true })

for (const page of PAGES) {
  const first = /<script[^>]*>/.exec(await Bun.file(`${DIST}/${page}`).text())?.[0] ?? ''
  if (!first.includes('extension-files.twitch.tv')) throw new Error(`${page}: first script is ${first}`)
}

// Windows' own tar writes zips; Git Bash's doesn't.
const tar = process.platform === 'win32' ? 'C:/Windows/System32/tar.exe' : 'bsdtar'
await rm(`${ROOT}/${ZIP}`, { force: true })
const zip = Bun.spawnSync([tar, '-a', '-cf', `../${ZIP}`, ...(await readdir(DIST))], { cwd: DIST })
if (!zip.success) throw new Error(zip.stderr.toString())
console.log(`${ZIP}: ${(Bun.file(`${ROOT}/${ZIP}`).size / 1e6).toFixed(1)} MB`)
