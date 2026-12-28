// Signs a release, so that copies of the app out there install it (src/update.rs). In app/:
//   bun sign.ts <update.exe from the draft>              writes update.txt beside it: add it to the draft
//   bun sign.ts new-key                                  once: makes the key
// The key is only in this repo's .env (gitignored), as UPDATE_SIGNING_KEY. It must never be on GitHub: it's
// what stops someone who gets in there from sending their own program to everybody. Without it,
// nobody's app can be updated any more, so keep a copy somewhere safe.
import { createHash, createPrivateKey, createPublicKey, generateKeyPairSync, sign } from 'node:crypto'
import { appendFile } from 'node:fs/promises'
import { dirname, join, resolve } from 'node:path'

const ENV = join(import.meta.dir, '../.env')
const NAME = 'UPDATE_SIGNING_KEY'
const [what] = process.argv.slice(2)
const text = async (path: string) => ((await Bun.file(path).exists()) ? await Bun.file(path).text() : '')
const key = new RegExp(`^${NAME}=["']?([\\w+/=]+)`, 'm').exec(await text(ENV))?.[1]

if (what === 'new-key') {
  if (key) throw new Error(`${NAME} is already in .env: a new one would leave every app out there without updates`)
  const pair = generateKeyPairSync('ed25519')
  const line = `${NAME}=${pair.privateKey.export({ type: 'pkcs8', format: 'der' }).toString('base64')}`
  const before = await text(ENV)
  await appendFile(ENV, `${before && !before.endsWith('\n') ? '\n' : ''}# Signs the app's updates (app/sign.ts). Keep a copy: it can't be replaced.\n${line}\n`)
  console.log(`Made ${NAME} in .env. KEY in src/update.rs has to be:\n${publicKey(pair.privateKey)}`)
} else if (what) {
  if (!(await Bun.file(what).exists())) {
    console.error(`There's no file ${resolve(what)}: download update.exe from the release's draft first`)
    process.exit(1)
  }
  // Everyone who got it would be stuck on it.
  const inApp = /const KEY: &str = "(.+)";/.exec(await text(join(import.meta.dir, 'src/update.rs')))![1]!
  if (!Buffer.from(await Bun.file(what).bytes()).includes(inApp)) {
    console.error(`${resolve(what)} can't update itself: it's from an older build, or it's the installer`)
    process.exit(1)
  }
  if (!key) throw new Error(`No ${NAME} in .env`)
  const secret = createPrivateKey({ key: Buffer.from(key, 'base64'), type: 'pkcs8', format: 'der' })
  if (!(await text(join(import.meta.dir, 'src/update.rs'))).includes(`"${publicKey(secret)}"`))
    throw new Error("This isn't the key the app checks with (KEY in src/update.rs)")
  // An app that got another version than it was promised would go back to the old one.
  const asked = Bun.spawnSync(['powershell', '-NoProfile', '-Command', '(Get-Item -LiteralPath $env:EXE).VersionInfo.FileVersion'], {
    env: { ...process.env, EXE: what },
  })
  const version = /^\d+\.\d+\.\d+/.exec(asked.stdout.toString().trim())?.[0]
  if (!version) throw new Error(`${what} doesn't say its version`)
  const wanted = /^version = "(.*)"$/m.exec(await text(join(import.meta.dir, 'Cargo.toml')))?.[1]
  if (version !== wanted) throw new Error(`${what} is version ${version}, but app/Cargo.toml says ${wanted}`)
  const hash = createHash('sha256').update(await Bun.file(what).bytes()).digest('hex')
  const message = `deadlock-tooltips ${version} ${hash}`
  const out = resolve(dirname(what), 'update.txt')
  await Bun.write(out, `${sign(null, Buffer.from(message), secret).toString('base64')}\n${message}\n`)
  console.log(`Signed version ${version}: add ${out} to the release`)
} else {
  throw new Error('bun sign.ts <exe> | new-key')
}

/** The 32 bytes themselves: they're the end of the longer form. */
function publicKey(secret: ReturnType<typeof createPrivateKey>): string {
  return createPublicKey(secret).export({ type: 'spki', format: 'der' }).subarray(-32).toString('base64')
}
