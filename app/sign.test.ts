import { expect, test } from 'bun:test'

test("signing says so when the file isn't there", () => {
  const run = Bun.spawnSync(['bun', `${import.meta.dir}/sign.ts`, 'not-downloaded/update.exe'])
  expect(run.exitCode).toBe(1)
  expect(run.stderr.toString()).toStartWith("There's no file ")
})

test("doesn't sign an app that couldn't update itself", () => {
  const run = Bun.spawnSync(['bun', `${import.meta.dir}/sign.ts`, `${import.meta.dir}/icon.ico`])
  expect(run.exitCode).toBe(1)
  expect(run.stderr.toString()).toContain("can't update itself")
})
