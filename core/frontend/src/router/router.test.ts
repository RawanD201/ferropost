/// <reference types="node" />
import { readFileSync, readdirSync } from 'node:fs'
import { describe, expect, it } from 'vitest'

// The bundler evaluates the pattern, so a wrong one builds a console without
// pages and no other test notices.
describe('route modules', () => {
	const source = readFileSync('src/router/router.ts', 'utf8')
	const pattern = new RegExp(source.match(/regExp: \/(.+)\/,/)![1])
	const files = readdirSync('src/router/modules')

	it('collects every module and no test', () => {
		const wanted = files.filter(name => !name.includes('.test.'))
		expect(wanted.length).toBeGreaterThan(5)
		expect(files.filter(name => pattern.test(`./${name}`))).toEqual(wanted)
	})
})
