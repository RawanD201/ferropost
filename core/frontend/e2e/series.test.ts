import { choose, expect, field, mailsTo, own, test } from './test.ts'

test('a series is made, started, and greets who is in the group', async ({ page, api }) => {
	const name = own('Course')
	const reader = `pupil-${name.replace(' ', '-').toLowerCase()}@readers.test`
	await api('contact/group/create', {
		create_type: 2,
		name,
		file_data: `email\n${reader}`,
		file_type: 'csv',
	})

	await page.goto('/series')
	await page.getByRole('button', { name: 'Add series' }).click()
	const sheet = page.locator('.sheet')
	const save = page.getByRole('button', { name: 'Save' })
	await save.click()
	await expect(page.locator('.step-problem').first()).toBeVisible()

	await field(sheet, 'Name').locator('input').fill(name)
	await choose(field(sheet, 'Contact group'), name)
	const steps = page.locator('li.step')
	const fill = async (at: number, subject: string) => {
		await field(steps.nth(at), 'Subject').locator('input').fill(subject)
		await choose(field(steps.nth(at), 'Template'), 'Welcome')
	}
	await fill(0, `Welcome to ${name}`)
	await steps.nth(0).locator('.n-input-number input').fill('0')
	await steps.nth(0).getByRole('button', { name: 'Preview' }).click()
	await expect(
		page
			.locator('.n-modal, .n-dialog')
			.frameLocator('iframe')
			.getByRole('heading', { name: 'Welcome' })
	).toBeVisible()
	await page.keyboard.press('Escape')
	await page.getByRole('button', { name: 'Add mail' }).click()
	await fill(1, 'Did you miss it?')
	const who = steps.nth(1).locator('.who .n-select')
	await choose(who.first(), 'did not open')
	await choose(who.nth(1))
	await save.click()

	await expect(page).toHaveURL(/\/series\/\d+$/)
	await page.getByRole('button', { name: 'Start' }).click()
	const question = page.locator('.n-modal')
	await question.locator('.n-checkbox').click()
	await question.getByRole('button', { name: 'Start' }).click()
	await expect(page.getByRole('button', { name: 'Pause' })).toBeVisible()
	await expect.poll(() => mailsTo(reader), { timeout: 40_000 }).toHaveLength(1)
	expect((await mailsTo(reader))[0]).toContain(`Subject: Welcome to ${name}`)
	await page.reload()
	await expect(page.getByText(reader)).toBeVisible()
})
