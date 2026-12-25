import type { Page } from '@playwright/test'
import { expect, own, test } from './test.ts'

// Visitors are nobody's users, and most of them read on a phone
test.use({ account: null, viewport: { width: 390, height: 640 } })

const PAGES = [
	'subscribe_form',
	'unsubscribe',
	'unsubscribe_new',
	'unsubscribe_success',
	'subscribe_confirm',
]
PAGES.push('subscribe_success', 'already_subscribed', 'invalid')

const expectToFit = async (page: Page) =>
	expect(
		await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)
	).toBeLessThanOrEqual(0)

const LANGUAGES = {
	'en-US': 'en',
	'de-DE': 'de',
	'tr-TR': 'tr',
	'pt-BR': 'pt-BR',
	'vi-VN': 'vi',
	'zh-CN': 'zh-CN',
	'ja-JP': 'ja',
}

// Without a translation: English
for (const [locale, language] of Object.entries({ ...LANGUAGES, 'fr-FR': 'en' })) {
	test.describe(locale, () => {
		test.use({ locale })
		test(`the public pages for somebody with ${locale}`, async ({ page, expected }) => {
			// Without the link from a mail
			expected.push(/unsubscribe\/user_group/)
			const titles = new Set<string>()
			for (const name of PAGES) {
				await page.goto(`/${name}.html`)
				await expect(page.locator('html')).toHaveAttribute('lang', language)
				titles.add(await page.locator('h1:visible').first().innerText())
				await expectToFit(page)
			}
			expect(titles.size, 'every page has a title of its own').toBeGreaterThan(5)
			await page.goto('/subscription/form')
			await expect(page.locator('html')).toHaveAttribute('lang', language)
			await expectToFit(page)
		})
	})
}

test('somebody subscribes with the form of a group', async ({ page, api }) => {
	const { list } = await api('contact/group/all')
	const { id } = list.find((group: any) => group.name === 'Customers')
	const { token } = await api(`contact/group/info?group_id=${id}`)
	const reader = `${own('guest').replace(' ', '-')}@readers.test`
	await page.goto(`/subscribe_form.html?token=${token}`)
	await page.locator('#email').fill(reader)
	await page.locator('#name').fill('Guest')
	await page.locator('button[type=submit]').click()
	await expect(page).toHaveURL(/subscribe_success/)
	const found = await api(`contact/list?page=1&page_size=10&group_id=${id}&keyword=${reader}`)
	expect(found.list.map((contact: any) => contact.email)).toEqual([reader])
})
