import { createI18n } from 'vue-i18n'
import en from './lang/en.json'

type Messages = typeof en

/** The other languages are only downloaded once someone chooses them */
const loaders: Record<string, () => Promise<{ default: Messages }>> = {
	de: () => import('./lang/de.json'),
	ja: () => import('./lang/ja.json'),
	pt: () => import('./lang/pt.json'),
	tr: () => import('./lang/tr.json'),
	vi: () => import('./lang/vi.json'),
	zh: () => import('./lang/zh.json'),
}

const i18n = createI18n({
	legacy: false,
	globalInjection: true,
	locale: 'en',
	fallbackLocale: 'en',
	messages: { en } as Record<string, Messages>,
})

/**
 * @description Whether the console is translated into a language
 */
export const hasLanguage = (locale: string) => locale === 'en' || Object.hasOwn(loaders, locale)

/**
 * @description Switch the console to a language; it stays as it is when the texts cannot be loaded
 */
export const setLanguage = async (locale: string) => {
	if (!i18n.global.availableLocales.includes(locale)) {
		if (!hasLanguage(locale)) return
		try {
			i18n.global.setLocaleMessage(locale, (await loaders[locale]()).default)
		} catch (error) {
			console.error(`Language ${locale} could not be loaded`, error)
			return
		}
	}
	i18n.global.locale.value = locale
	document.documentElement.lang = locale === 'pt' ? 'pt-BR' : locale
}

export default i18n

export { i18n }
