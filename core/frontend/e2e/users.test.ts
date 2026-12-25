import { expect, field, own, row, signIn, test } from './test.ts'

const ROLES = [
	{ role: 'Marketing', sees: ['Email marketing', 'Contacts'], not: ['Domains', 'Settings'] },
	{ role: 'Mail server', sees: ['Domains', 'Mailboxes'], not: ['Email marketing', 'Contacts'] },
	{ role: 'Viewer', sees: ['Overview', 'Contacts'], not: ['Domains', 'Settings'] },
]

for (const { role, sees, not } of ROLES) {
	test(`${role}: a new user sees only their pages`, async ({ page, browser }) => {
		const account = {
			username: own(role.slice(0, 4)).replaceAll(' ', '_'),
			password: 'New-user-pass-1',
		}
		await page.goto('/settings/users')
		await page.getByRole('button', { name: 'Add user' }).click()
		const form = page.locator('.n-modal')
		await field(form, 'Username').locator('input').fill(account.username)
		await field(form, 'Password').locator('input').fill(account.password)
		await form.locator('.n-radio').filter({ hasText: role }).first().click()
		await form.getByRole('button', { name: 'Save' }).click()
		await expect(row(page, account.username)).toContainText(role)

		const theirs = await browser.newPage({ storageState: undefined })
		await signIn(theirs, account)
		await expect(theirs).not.toHaveURL(/login/)
		const menu = theirs.locator('.nav-item')
		for (const name of sees) await expect(menu.filter({ hasText: name })).toBeVisible()
		for (const name of not) await expect(menu.filter({ hasText: name })).toHaveCount(0)
		for (const item of await menu.all()) {
			await item.click()
			await theirs.waitForLoadState('networkidle')
		}
		await theirs.goto('/settings/users')
		await expect(theirs).not.toHaveURL(/settings\/users/)
		await theirs.close()
	})
}
