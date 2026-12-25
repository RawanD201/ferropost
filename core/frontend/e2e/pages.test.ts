import type { Page } from '@playwright/test'
import { PAGES } from './pages.ts'
import { expect, test } from './test.ts'

/** Icons are drawn by the style sheet; one that is missing there leaves a gap */
const emptyIcons = (page: Page) =>
	page
		.locator('[class*="i-lucide-"]')
		.evaluateAll(icons =>
			icons.filter(icon => getComputedStyle(icon).maskImage === 'none').map(icon => icon.className)
		)

test('no page is missing in pages.ts', async ({ page }) => {
	await page.goto('/overview')
	await page.locator('.nav-item').first().waitFor()
	const paths = await page.evaluate(() => {
		const { __vue_app__: app } = document.querySelector('#root') as any
		const routes: { path: string; redirect?: string }[] =
			app.config.globalProperties.$router.getRoutes()
		return routes.filter(route => !route.redirect).map(route => route.path)
	})
	const pages = [...new Set(paths)].filter(path => path !== '/login')
	expect(pages.sort()).toEqual(Object.keys(PAGES).sort())
})

for (const [path, { address = path, shows, expected: refused }] of Object.entries(PAGES)) {
	test(`${path} opens`, async ({ page, expected }) => {
		if (refused) expected.push(refused)
		await page.goto(address)
		await expect(page.locator('.main .page').getByText(shows).first()).toBeVisible()
		await page.waitForLoadState('networkidle')
		expect(await emptyIcons(page), 'icons the build does not have').toEqual([])
		expect(new URL(page.url()).pathname).toBe(address)
	})
}

test("Rspamd's own page is shown inside the console", async ({ page }) => {
	await page.goto('/settings/rspamd')
	await expect(page.frameLocator('iframe').getByText('Rspamd of the browser tests')).toBeVisible()
})
