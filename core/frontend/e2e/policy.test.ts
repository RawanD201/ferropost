import { OUTSIDE } from './server/addresses.ts'
import { expect, test } from './test.ts'

test('a script that got into the console does not run', async ({ page, expected }) => {
	expected.push(/Content Security Policy/, /\/api\/nothing/, /evil\.js$/)
	await page.goto('/overview')
	const ran = await page.evaluate(async outside => {
		const add = (html: string) => {
			const part = document.createElement('div')
			part.innerHTML = html
			document.body.append(part)
			return part
		}
		const script = (fill: Partial<HTMLScriptElement>) =>
			document.body.append(Object.assign(document.createElement('script'), fill))
		script({ textContent: "document.title += ' inline'" })
		script({ src: `${outside}/evil.js` })
		add(`<img src="/api/nothing" onerror="document.title += ' handler'">`)
		add(`<a href="javascript:document.title += ' link'">x</a>`).querySelector('a')!.click()
		// Not at once: what Playwright runs itself may use eval
		setTimeout(() => (0, eval)("document.title += ' eval'"), 10)
		await new Promise(done => setTimeout(done, 1000))
		return document.title
	}, OUTSIDE)
	expect(ran).not.toMatch(/inline|handler|link|eval/)
})

test('the API guide opens once it is turned on', async ({ page, api }) => {
	await api('settings/set_api_doc_swagger', { api_doc_enabled: true })
	await page.goto('/swagger')
	await expect(page.locator('main section').first()).toBeVisible()
	expect(await page.locator('main section').count()).toBeGreaterThan(20)
})
