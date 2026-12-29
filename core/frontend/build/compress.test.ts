import { mkdtemp, mkdir, readdir, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { brotliDecompressSync } from 'node:zlib'
import { afterEach, beforeEach, expect, it } from 'vitest'
import { compressFolder } from './compress'

let folder = ''

beforeEach(async () => {
	folder = await mkdtemp(join(tmpdir(), 'compress-'))
	await mkdir(join(folder, 'static/js'), { recursive: true })
})

afterEach(() => rm(folder, { recursive: true }))

it('keeps every file and adds a compressed copy where it saves something', async () => {
	const script = 'const answer = 42\n'.repeat(500)
	await writeFile(join(folder, 'static/js/app.js'), script)
	await writeFile(join(folder, 'static/js/small.js'), 'run()')
	await writeFile(join(folder, 'font.woff2'), Buffer.alloc(5000))

	await compressFolder(folder)

	expect((await readdir(folder)).sort()).toEqual(['font.woff2', 'static'])
	const scripts = await readdir(join(folder, 'static/js'))
	expect(scripts.sort()).toEqual(['app.js', 'app.js.br', 'small.js'])
	const packed = await readFile(join(folder, 'static/js/app.js.br'))
	expect(packed.length).toBeLessThan(script.length / 10)
	expect(brotliDecompressSync(packed).toString()).toBe(script)
})
