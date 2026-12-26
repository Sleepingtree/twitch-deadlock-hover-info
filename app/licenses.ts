// Writes the licenses of the libraries in the exe, which ask to come along with it:
// `bun licenses.ts <file>`, in app/. The release has them beside the exe.
import { readdir } from 'node:fs/promises'
import { dirname, join } from 'node:path'

const [out] = process.argv.slice(2)
if (!out) throw new Error('bun licenses.ts <file to write>')
type Package = { id: string; name: string; version: string; license: string | null; manifest_path: string; source: string | null }
type Node = { id: string; deps: { pkg: string; dep_kinds: { kind: string | null }[] }[] }

const args = ['metadata', '--format-version', '1', '--locked', '--filter-platform', 'x86_64-pc-windows-msvc']
const cargo = Bun.spawnSync(['cargo', ...args], { cwd: import.meta.dir, stderr: 'inherit' })
if (!cargo.success) throw new Error('cargo metadata failed')
const { packages, resolve } = JSON.parse(cargo.stdout.toString()) as {
  packages: Package[]
  resolve: { root: string; nodes: Node[] }
}
// Only what's in the exe: not what builds or tests it.
const nodes = new Map(resolve.nodes.map((n) => [n.id, n]))
const inside = new Set<string>()
const visit = (id: string) => {
  if (inside.has(id)) return
  inside.add(id)
  for (const d of nodes.get(id)!.deps) if (d.dep_kinds.some((k) => k.kind === null)) visit(d.pkg)
}
visit(resolve.root)

const parts: string[] = []
for (const p of packages.filter((p) => p.source && inside.has(p.id))) {
  if (!p.license) throw new Error(`${p.name} doesn't say its license`)
  const folder = dirname(p.manifest_path)
  const files = (await readdir(folder)).filter((f) => /^(licen[sc]e|copying|notice|unlicense)/i.test(f) && !/\.(rs|toml|json)$/i.test(f))
  const texts = await Promise.all(files.map((f) => Bun.file(join(folder, f)).text().catch(() => '')))
  parts.push(`${p.name} ${p.version} (${p.license})\n\n${texts.filter(Boolean).join('\n\n') || 'No license file of its own.'}`)
}
await Bun.write(out, `Deadlock Tooltips contains these libraries.\n\n${parts.join(`\n\n${'='.repeat(80)}\n\n`)}\n`)
console.log(`${parts.length} libraries`)
