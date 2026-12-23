import { describe, it, expect } from 'vitest'
import i18n, { hasLanguage, setLanguage } from './index'
import en from './lang/en.json'

type Tree = { [key: string]: string | Tree }

const files = import.meta.glob<Tree>('./lang/*.json', { eager: true, import: 'default' })

const flatten = (tree: Tree, path = ''): [string, string][] =>
  Object.entries(tree).flatMap(([key, value]) =>
    typeof value === 'string' ? [[path + key, value] as [string, string]] : flatten(value, `${path}${key}.`)
  )

const placeholders = (text: string) => (text.match(/\{[^{}]*\}/g) ?? []).sort()

describe('i18n', () => {
  it('starts in English and falls back to it', () => {
    expect(i18n.global.locale.value).toBe('en')
    expect(i18n.global.fallbackLocale.value).toBe('en')
    expect(i18n.global.availableLocales).toEqual(['en'])
  })

  it('knows every language file', () => {
    const languages = Object.keys(files).map(file => file.slice('./lang/'.length, -'.json'.length))
    expect(languages.length).toBeGreaterThan(1)
    expect(languages.filter(language => !hasLanguage(language))).toEqual([])
    expect(hasLanguage('xx')).toBe(false)
    expect(hasLanguage('constructor')).toBe(false)
  })

  it.each(Object.keys(files))('%s has every text with the same placeholders', file => {
    const texts = new Map(flatten(files[file]))
    const english = flatten(en)
    expect([...texts.keys()].sort()).toEqual(english.map(([key]) => key).sort())
    const wrong = english.filter(
      ([key, text]) => placeholders(text).join() !== placeholders(texts.get(key) ?? '').join()
    )
    expect(wrong).toEqual([])
  })

  describe('setLanguage', () => {
    it.each([
      ['zh', 'zh'],
      ['de', 'de'],
      ['pt', 'pt-BR'],
      ['en', 'en'],
    ])('switches to %s', async (language, html) => {
      await setLanguage(language)
      expect(i18n.global.locale.value).toBe(language)
      expect(document.documentElement.lang).toBe(html)
    })

    it('shows the texts of the language', async () => {
      await setLanguage('de')
      expect(i18n.global.t('layout.menu.overview')).toBe('Übersicht')
      await setLanguage('en')
      expect(i18n.global.t('layout.menu.overview')).toBe(en.layout.menu.overview)
    })

    it('ignores an unknown language', async () => {
      await setLanguage('xx')
      expect(i18n.global.locale.value).toBe('en')
    })
  })

  it('returns the key of an unknown text', () => {
    expect(i18n.global.t('this.key.does.not.exist')).toBe('this.key.does.not.exist')
  })
})
