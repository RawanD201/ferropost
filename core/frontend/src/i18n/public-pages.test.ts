/// <reference types="node" />
import { readFileSync, readdirSync } from 'node:fs'
import { runInNewContext } from 'node:vm'
import { describe, expect, it } from 'vitest'

// The pages subscribers see are plain files outside the console: they carry
// the English texts, and page-texts.js puts the others in their place.
const script = readFileSync('../public/html/page-texts.js', 'utf8')
const languages = ['en', 'de', 'tr', 'pt', 'vi', 'zh', 'ja']

/** Runs the script for a reader; returns the language and the texts it chose */
const read = (browser: string[], search = '') => {
	const window = { location: { search } } as {
		location: { search: string }
		pageLanguage: string
		pageText: (key: string) => string
	}
	const document = { documentElement: { lang: '' }, querySelectorAll: () => [] }
	runInNewContext(script, { window, document, navigator: { languages: browser }, URLSearchParams })
	return { ...window, html: document.documentElement.lang }
}

const pages = [
	...readdirSync('../public/html')
		.filter(name => name.endsWith('.html'))
		.map(name => `../public/html/${name}`),
	'../template/subscription_form.html',
	'../template/subscription_success.html',
]

describe('public pages', () => {
	it('follow the browser, and English for other languages', () => {
		expect(read(['fr-FR', 'pt-PT']).html).toBe('pt-BR')
		expect(read(['zh-TW']).pageLanguage).toBe('zh')
		expect(read(['fr']).pageLanguage).toBe('en')
		expect(read(['de'], '?lang=ja').pageLanguage).toBe('ja')
		expect(read(['constructor']).pageLanguage).toBe('en')
	})

	it.each(pages)('%s has every text in every language', path => {
		const page = readFileSync(path, 'utf8')
		expect(page).toContain('<script src="/page-texts.js"></script>')
		const english = read(['en'])
		const marked = [...page.matchAll(/data-t="(\w+)">(.*?)<\/(?:title|h1|h2|p|a|span|button)>/g)]
		expect(marked.length).toBe(page.match(/data-t=/g)?.length)
		for (const [, key, text] of marked) {
			expect(text.replace(/<strong>.*<\/strong>/, '{}')).toBe(english.pageText(key))
		}
		const used = [...marked.map(m => m[1]), ...[...page.matchAll(/pageText\('(\w+)'\)/g)].map(m => m[1])]
		for (const language of languages.slice(1)) {
			const texts = read([language])
			for (const key of used) {
				expect(texts.pageText(key), `${language} ${key}`).toBeTruthy()
				if (key !== 'name') expect(texts.pageText(key)).not.toBe(english.pageText(key))
			}
		}
	})
})
