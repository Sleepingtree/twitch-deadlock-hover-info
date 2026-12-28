// A release of the version in Cargo.toml, from its tag to everybody's app. In app/, on the PC with the signing key:
//   bun release.ts              everything up to publishing, then asks
//   bun release.ts --publish    without asking
// Every step that's done already is skipped, so after a problem just run it again. Needs GitHub's `gh`, logged in.
import { $ } from 'bun'
import { createHash, createPublicKey, verify } from 'node:crypto'
import { mkdir } from 'node:fs/promises'
import { join } from 'node:path'

const PAGE = 'https://github.com/Sleepingtree/twitch-deadlock-hover-info/releases'

/** What update.txt promises, if it's signed with the key that the apps out there check with. */
export async function promised(text: string): Promise<{ version: string; hash: string } | undefined> {
  const [signature = '', message = ''] = text.split(/\r?\n/)
  const inApp = /const KEY: &str = "(.+)";/.exec(await Bun.file(join(import.meta.dir, 'src/update.rs')).text())![1]!
  const der = Buffer.concat([Buffer.from('302a300506032b6570032100', 'hex'), Buffer.from(inApp, 'base64')])
  const key = createPublicKey({ key: der, type: 'spki', format: 'der' })
  if (!verify(null, Buffer.from(message), key, Buffer.from(signature, 'base64'))) return undefined
  const [, version, hash] = /^deadlock-tooltips (\S+) ([0-9a-f]{64})$/.exec(message) ?? []
  return version && hash ? { version, hash } : undefined
}

type Release = { isDraft: boolean; assets: { name: string; digest: string }[] }
const sha256 = (bytes: Uint8Array) => createHash('sha256').update(bytes).digest('hex')

async function release() {
  $.cwd(import.meta.dir)
  if (!Bun.which('gh')) stop('GitHub\'s `gh` is missing: winget install --id GitHub.cli, then gh auth login')
  const version = /^version = "(.*)"$/m.exec(await Bun.file(join(import.meta.dir, 'Cargo.toml')).text())![1]!
  const tag = `v${version}`

  if (!(await $`git ls-remote origin refs/tags/${tag}`.text()).trim()) {
    await $`git fetch -q origin main`
    if ((await $`git status --porcelain`.text()).trim()) stop('There are uncommitted changes')
    const [here, there] = (await $`git rev-parse HEAD origin/main`.text()).trim().split(/\s+/)
    if (here !== there) stop("This isn't what's on GitHub's main: push or pull first")
    // One left from an earlier try could be another commit.
    const old = (await $`git rev-parse -q --verify refs/tags/${tag}`.nothrow().text()).trim()
    if (old && old !== here) stop(`There's a ${tag} here for another commit`)
    if (!old) await $`git tag ${tag}`
    await $`git push -q origin refs/tags/${tag}`
    console.log(`Pushed ${tag}`)
  }

  const view = async (): Promise<Release | undefined> => {
    const answer = await $`gh release view ${tag} --json isDraft,assets`.nothrow().quiet()
    return answer.exitCode === 0 ? answer.json() : undefined
  }
  let found = await view()
  if (!found) {
    console.log('Waiting for the build')
    let run: number | undefined
    for (let i = 0; i < 12 && !run; i++) {
      if (i) await Bun.sleep(5000)
      run = (await $`gh run list --workflow build.yml --branch ${tag} --limit 1 --json databaseId`.json())[0]?.databaseId
    }
    if (!run) stop('GitHub started no build')
    if ((await $`gh run watch ${run} --exit-status --interval 15`.nothrow().quiet()).exitCode) stop(`The build failed: gh run view ${run} --log-failed`)
    found = (await view()) ?? stop('The build made no draft')
  }

  if (found.isDraft) {
    const folder = join(import.meta.dir, 'target/signed', tag)
    await mkdir(folder, { recursive: true })
    await $`gh release download ${tag} --pattern update.exe --dir ${folder} --clobber`
    if ((await $`bun sign.ts ${join(folder, 'update.exe')}`.nothrow()).exitCode) stop('Not signed')
    await $`gh release upload ${tag} ${join(folder, 'update.txt')} --clobber`.quiet()
    // As GitHub has them now.
    const digest = new Map((await view())!.assets.map((a) => [a.name, a.digest]))
    const text = await Bun.file(join(folder, 'update.txt')).text()
    const promise = await promised(text)
    if (promise?.version !== version || digest.get('update.exe') !== `sha256:${promise.hash}` || digest.get('update.txt') !== `sha256:${sha256(Buffer.from(text))}`)
      stop("The draft's update.exe and update.txt don't fit together")
    if (!digest.has('Deadlock-Tooltips-Setup.exe')) stop('The draft has no installer')
    console.log(`The draft of ${version} is complete and signed: ${PAGE}`)
    if (!process.argv.includes('--publish') && !confirm(`Publish it? Every app out there will update to ${version}.`)) {
      console.log('Not published')
      return
    }
    await $`gh release edit ${tag} --draft=false --latest`.quiet()
  }

  // Now without a login, from where the apps look.
  for (let i = 0; ; i++) {
    const promise = await promised(await (await fetch(`${PAGE}/latest/download/update.txt`)).text())
    if (promise?.version === version) {
      const exe = await (await fetch(`${PAGE}/download/${tag}/update.exe`)).bytes()
      if (sha256(exe) !== promise.hash) stop("The public update.exe isn't the signed one: apps won't install it")
      break
    }
    if (i === 6) stop(`The newest public update.txt isn't ${version}`)
    await Bun.sleep(5000)
  }
  console.log(`${version} is out, and apps will accept it`)
}

function stop(why: string): never {
  console.error(why)
  process.exit(1)
}

if (import.meta.main) await release()
