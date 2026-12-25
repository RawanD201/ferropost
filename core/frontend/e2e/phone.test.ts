import type { Page } from '@playwright/test'
import { PAGES } from './pages.ts'
import { expect, test } from './test.ts'

test.use({ viewport: { width: 390, height: 844 }, hasTouch: true })

/** What reaches over the edge of the screen and cannot be moved into sight with a finger */
const cutOff = (page: Page) =>
	page.evaluate(() => {
		const scrolls = (el: Element | null): boolean =>
			!!el && (/auto|scroll/.test(getComputedStyle(el).overflowX) || scrolls(el.parentElement))
		const holds = (el: Element) =>
			el.matches('input, textarea, button, img, svg, iframe, canvas, [class*="i-lucide-"]') ||
			[...el.childNodes].some(node => node.nodeType === Node.TEXT_NODE && node.nodeValue?.trim())
		const found = [...document.body.querySelectorAll<HTMLElement>('*')].filter(el => {
			const { left, right, width, height } = el.getBoundingClientRect()
			return (
				width > 1 &&
				height > 1 &&
				(right > innerWidth + 1 || left < -1) &&
				holds(el) &&
				el.checkVisibility({ opacityProperty: true, visibilityProperty: true }) &&
				!scrolls(el.parentElement)
			)
		})
		const wide = document.documentElement.scrollWidth - innerWidth
		return [
			...(wide > 0 ? [`the page is ${wide} pixels too wide`] : []),
			...found.map(
				el => `${el.tagName} ${el.className} "${(el.textContent || '').trim().slice(0, 40)}"`
			),
		]
	})

for (const [path, { address = path, shows, expected: refused }] of Object.entries(PAGES)) {
	test(`${path} fits on a phone`, async ({ page, expected }) => {
		if (refused) expected.push(refused)
		await page.goto(address)
		await expect(page.locator('.main .page').getByText(shows).first()).toBeAttached()
		await page.waitForLoadState('networkidle')
		expect(await cutOff(page), 'what is wider than the screen').toEqual([])
	})
}
