import { CLOUDFLARE_TOKEN } from './server/addresses.ts'
import { expect, test } from './test.ts'

test("a domain's records are set at Cloudflare", async ({ page, expected }) => {
	await page.goto('/settings/common?section=network')
	const setting = page.locator('.setting-row').filter({ hasText: 'Cloudflare' })
	const token = setting.getByLabel('API token')
	const connect = setting.getByRole('button', { name: 'Connect' })
	expected.push(/Invalid access token/)
	await token.fill('another-token-that-is-not-the-right-one-0')
	await connect.click()
	await expect(page.getByText(/Invalid access token/).first()).toBeVisible()
	await token.fill(CLOUDFLARE_TOKEN)
	await connect.click()
	await expect(setting.getByText('fieldnotes.test')).toBeVisible()

	await page.goto('/domain')
	await page
		.locator('tr')
		.filter({ hasText: 'fieldnotes.test' })
		.getByText(/missing/)
		.click()
	const cloudflare = page.locator('.cloudflare')
	await cloudflare.getByRole('button', { name: 'Set at Cloudflare' }).click()
	const step = (record: string) => cloudflare.locator('.step').filter({ hasText: record })
	// Its mail goes elsewhere today: nobody but the owner may change that
	await expect(step('MX fieldnotes.test')).toContainText('Not changed')
	await expect(step('A mail.fieldnotes.test')).toContainText('Now: 192.0.2.9')
	await cloudflare.getByRole('button', { name: /^Save \d at Cloudflare/ }).click()
	await expect(step('A mail.fieldnotes.test')).toContainText('Saved')
	await expect(step('_dmarc.fieldnotes.test')).toContainText('Record quota exceeded.')

	await page.goto('/settings/common?section=network')
	await setting.getByRole('button', { name: 'Disconnect' }).click()
	await page.locator('.n-dialog').getByRole('button', { name: 'Disconnect' }).click()
	await expect(token).toBeVisible()
})
