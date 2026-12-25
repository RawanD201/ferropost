import { readFile } from 'node:fs/promises'
import type { Page } from '@playwright/test'
import { choose, expect, field, own, row, test } from './test.ts'

test.use({ permissions: ['clipboard-read', 'clipboard-write'] })

const copied = (page: Page) => page.evaluate(() => navigator.clipboard.readText())

test('a mailbox is added, and its owner told how to sign in', async ({ page, context }) => {
	const name = own('ida').replace(' ', '-')
	const address = `${name}@northwind.test`
	await page.goto('/mailbox')
	await page.getByRole('button', { name: 'Add mailbox' }).click()
	const form = page.locator('.n-modal')
	await field(form, 'Address').locator('input').first().fill(name)
	await choose(field(form, 'Address'), 'northwind.test')
	await form.getByRole('button', { name: 'Add mailbox' }).click()

	const created = page.locator('.n-modal').filter({ hasText: 'Login details of the new mailboxes' })
	await expect(created).toContainText(address)
	await created.getByRole('button', { name: 'Copy' }).click()
	expect(await copied(page)).toMatch(new RegExp(`^${address}\t\\S{8,}$`))
	await created.locator('.n-base-close').click()

	await page.getByPlaceholder('Search address').fill(name)
	await page.keyboard.press('Enter')
	await row(page, address).getByRole('button', { name: 'Copy login' }).click()
	const details = await copied(page)
	expect(details).toContain(address)
	// For phones and computers from Apple
	const profile = await context.request.get(/https:\S+mobileconfig\S+/.exec(details)![0])
	expect(profile.headers()['content-type']).toContain('application/x-apple-aspen-config')

	const active = row(page, address).locator('.n-switch')
	await active.click()
	await expect(active).toHaveAttribute('aria-checked', 'false')
	await page.reload()
	await expect(row(page, address).locator('.n-switch')).toHaveAttribute('aria-checked', 'false')
})

test('several mailboxes are added at once', async ({ page }) => {
	const prefix = own('team').replace(' ', '-')
	await page.goto('/mailbox')
	await page.getByRole('button', { name: 'Add several' }).click()
	const form = page.locator('.n-modal')
	await choose(form, 'harbour-coffee.test')
	await field(form, 'Name starts with').locator('input').fill(prefix)
	await field(form, 'How many').locator('input').fill('3')
	await form.getByRole('button', { name: 'Add several' }).click()
	const created = page.locator('.n-modal').filter({ hasText: 'Login details of the new mailboxes' })
	const download = page.waitForEvent('download')
	await created.getByRole('button', { name: 'Download' }).click()
	const lines = (await readFile(await (await download).path(), 'utf8')).trim().split('\n')
	expect(lines.filter(line => line.includes(prefix))).toHaveLength(3)
})
