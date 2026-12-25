import { describe, it, expect } from 'vitest'
import { readFileSync, readdirSync } from 'node:fs'
import en from './lang/en.json'

type Tree = { [key: string]: string | Tree }

// From the disk: files loaded through Vite count as covered by the tests
const sources = readdirSync('src', { recursive: true, encoding: 'utf8' })
	.filter(file => /\.(vue|tsx?)$/.test(file) && !file.includes('.test.'))
	.map(file => ({ file, source: readFileSync(`src/${file}`, 'utf8') }))

const find = (key: string) =>
	key
		.split('.')
		.reduce<string | Tree | undefined>(
			(tree, part) => (typeof tree === 'object' ? tree[part] : undefined),
			en
		)

/** The texts a source asks for by their full key; keys built from parts are not found */
const usedKeys = (source: string) => {
	const asked = [...source.matchAll(/\bt\(\s*(['"`])([\w.]+\.[\w.]+)\1/g)].map(m => m[2])
	// Keys chosen by a condition or kept in a list, not host names like smtp.example.com
	const named = [...source.matchAll(/(['"`])(\w+\.\w+\.[\w.]+)\1/g)]
		.map(m => m[2])
		.filter(key => typeof find(key.split('.').slice(0, 2).join('.')) === 'object')
		// A comment may name a group of texts
		.filter(key => typeof find(key) !== 'object')
	return [...asked, ...named]
}

describe('texts the console asks for', () => {
	it('all exist', () => {
		const keys = sources.flatMap(({ file, source }) => usedKeys(source).map(key => ({ file, key })))
		expect(keys.length).toBeGreaterThan(1000)
		expect(keys.filter(({ key }) => typeof find(key) !== 'string')).toEqual([])
	})

	it('notices a missing one', () => {
		const keys =
			usedKeys(`$t(isEdit ? 'market.template.nothing.title' : 'market.template.add.title')
			t('nowhere.at.all') host('smtp.example.com')`)
		expect(keys.filter(key => typeof find(key) !== 'string')).toEqual([
			'nowhere.at.all',
			'market.template.nothing.title',
		])
	})
})
