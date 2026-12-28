import { expect, test } from 'bun:test'
import { promised } from './release'

// The real one of 0.1.0.
const REAL = `Y79GDbD35ajSHs9W+lFB8SwS1Wb53yoREKeg9wcWELPNiZokWWY/fJFuyzzq0pS11IztKrjlyMCBvORgY3LMBg==
deadlock-tooltips 0.1.0 4b826287dad6594bedb4a4fe8a1ae24f3ad0b41b463b80119eb384dc90ea38b1
`

test('knows what our key signed', async () => {
  expect(await promised(REAL)).toEqual({ version: '0.1.0', hash: '4b826287dad6594bedb4a4fe8a1ae24f3ad0b41b463b80119eb384dc90ea38b1' })
})

test('and what it did not', async () => {
  expect(await promised(REAL.replace('0.1.0', '0.1.1'))).toBeUndefined()
  expect(await promised('Not Found')).toBeUndefined()
})
