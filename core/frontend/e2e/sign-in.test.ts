import { createHmac } from 'node:crypto'
import type { Page } from '@playwright/test'
import { ADMIN } from './server/addresses.ts'
import { expect, own, signIn, test, visitor, type Account } from './test.ts'

test.use({ account: null })

const isIn = (page: Page) => expect(page).toHaveURL(/\/overview$/)

test('signing in and out', async ({ page }) => {
	await page.goto('/settings/users')
	await expect(page, 'a page needs somebody signed in').toHaveURL(/\/login$/)
	await signIn(page, ADMIN)
	await isIn(page)
	await page.goto('/login')
	await isIn(page)
	await page.goto('/nothing/here')
	await isIn(page)

	await page.getByRole('button', { name: 'Sign out' }).click()
	await page.locator('.n-dialog').getByRole('button', { name: 'Confirm' }).click()
	await expect(page).toHaveURL(/\/login$/)
	await page.goto('/nothing/here')
	await expect(page).toHaveURL(/\/login$/)
})

test('tabs share a sign-in that renews itself', async ({ context, page }) => {
	await page.goto('/login')
	const second = await context.newPage()
	await second.goto('/login')
	await signIn(page, ADMIN)
	await isIn(page)
	await isIn(second)

	// The console opens again two hours later
	const token = () => second.evaluate(() => JSON.parse(localStorage.UserStore).login.token)
	const first = await token()
	await page.evaluate(() => {
		const { login } = JSON.parse(localStorage.UserStore)
		login.expire -= 2 * 3_600_000
		localStorage.UserStore = JSON.stringify({ login })
	})
	const renewed = page.waitForResponse(/\/api\/session\/renew$/)
	await page.reload()
	await renewed
	await expect.poll(token).not.toBe(first)
	await second.getByRole('link', { name: 'Contacts' }).first().click()
	await expect(second).toHaveURL(/\/contacts/)

	await page.getByRole('button', { name: 'Sign out' }).click()
	await page.locator('.n-dialog').getByRole('button', { name: 'Confirm' }).click()
	await expect(page).toHaveURL(/\/login$/)
	await expect(second, 'signed out as well').toHaveURL(/\/login$/)
})

test.describe('from another address', () => {
	test.use({ extraHTTPHeaders: visitor('203.0.113.20') })

	test('a wrong password is refused', async ({ page, expected }) => {
		expected.push(/^POST \/api\/login/)
		await signIn(page, { username: own('nobody').replace(' ', '_'), password: 'Wrong-pass-1' })
		await expect(page.getByText('Invalid username or password').first()).toBeVisible()
		await expect(page.getByAltText('Verification code'), 'before the next try').toBeVisible()
	})
})

/** The code an authenticator app shows for a key; the next one with `later` */
const codeOf = (key: string, later = 0) => {
	const bits = [...key]
		.map(letter => 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'.indexOf(letter).toString(2).padStart(5, '0'))
		.join('')
	const secret = Buffer.from(bits.match(/.{8}/g)!.map(byte => parseInt(byte, 2)))
	const time = Buffer.alloc(8)
	time.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30_000) + later))
	const hash = createHmac('sha1', secret).update(time).digest()
	return `${(hash.readUInt32BE(hash[19] & 15) & 0x7fffffff) % 1_000_000}`.padStart(6, '0')
}

test('two-step sign-in', async ({ page, api, browser }) => {
	const account: Account = { username: own('second').replace(' ', '_'), password: 'Two-steps-1' }
	await api('account/create', { ...account, role: 'admin' })
	const secondStep = async (code: string, from: string) => {
		const other = await browser.newPage({
			storageState: undefined,
			extraHTTPHeaders: visitor(from),
		})
		await signIn(other, account)
		await other.getByLabel('Code').fill(code)
		await other.keyboard.press('Enter')
		return other
	}

	await signIn(page, account)
	await isIn(page)
	await page.goto('/settings/common')
	const setting = page.locator('.setting-row').filter({ hasText: 'Two-step sign-in' })
	await setting.getByRole('button', { name: 'Set up' }).click()
	await setting.getByLabel('Your present password').fill(account.password)
	await setting.getByRole('button', { name: 'Next' }).click()
	await expect(setting.getByAltText('QR code for the authenticator app')).toBeVisible()
	const key = await setting.locator('code').innerText()
	await setting.getByLabel('Code from the app').fill(codeOf(key))
	await setting.getByRole('button', { name: 'Turn on' }).click()
	const recovery = await setting.locator('.codes li').allInnerTexts()
	expect(recovery).toHaveLength(10)
	await setting.getByRole('button', { name: 'I have saved them' }).click()

	const refused = await secondStep('000000', '203.0.113.21')
	await expect(refused.getByLabel('Code')).toBeVisible()
	await expect(refused.getByText(/wrong|invalid|not right/i).first()).toBeVisible()
	await isIn(await secondStep(codeOf(key, 1), '203.0.113.22'))
	await isIn(await secondStep(recovery[0], '203.0.113.22'))

	await page.reload()
	await expect(setting.getByText('Recovery codes left: 9')).toBeVisible()
	await setting.getByRole('button', { name: 'Turn off' }).click()
	await setting.getByLabel('Your present password').fill(account.password)
	await setting.getByLabel('Code from the app, or a recovery code').fill(recovery[1])
	await setting.getByRole('button', { name: 'Turn off' }).click()
	await expect(setting.getByRole('button', { name: 'Set up' })).toBeVisible()
})
