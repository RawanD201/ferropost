import { readFile } from 'node:fs/promises'
import { choose, expect, field, mailsTo, own, row, test } from './test.ts'

/** A group of three; nobody has the third one's address */
const makeGroup = async (api: (path: string, body: unknown) => Promise<unknown>) => {
	const name = own('Sale')
	const readers = ['ann', 'ben', 'gone'].map(
		who => `${who}-${name.toLowerCase().replace(' ', '-')}@readers.test`
	)
	const file_data = ['email', ...readers].join('\n')
	await api('contact/group/create', { create_type: 2, name, file_data, file_type: 'csv' })
	return { name, readers }
}

test('a campaign, from the form to its results', async ({ page, api, context }) => {
	const { name, readers } = await makeGroup(api)
	const [ann, , gone] = readers

	await page.goto('/market/task/edit')
	const form = page.locator('.page')
	await field(form, 'Subject').locator('input').fill(name)
	await field(form, 'Sender name').locator('input').fill('Northwind')
	await field(form, 'Replies go to').locator('input').fill('sales@northwind.test')
	await choose(field(form, 'Contact group'), name)
	await expect(form.getByText('3 contacts get this mail')).toBeVisible()
	await page
		.locator('input[type=file]')
		.setInputFiles([{ name: 'prices.csv', mimeType: 'text/csv', buffer: Buffer.from('tea,3') }])
	await expect(form.getByText('prices.csv')).toBeVisible()
	await form.getByRole('button', { name: 'Send campaign' }).click()
	await expect(page).toHaveURL(/\/market\/task$/)

	await expect.poll(() => mailsTo(ann)).toHaveLength(1)
	const [mail] = await mailsTo(ann)
	expect(mail).toContain(`Subject: ${name}`)
	expect(mail).toContain('Reply-To: sales@northwind.test')
	expect(mail).toContain('filename="prices.csv"')

	// Ann opens it, and has had enough
	const mailbox = await context.newPage()
	await mailbox.goto(/<img src="([^"]+)"/.exec(mail)![1])
	await mailbox.goto(/<a href="([^"]+unsubscribe[^"]+)"/.exec(mail)![1])
	await mailbox.getByRole('button', { name: 'Unsubscribe' }).click()
	await expect(mailbox).toHaveURL(/unsubscribe_success/)
	await page.goto('/contacts/subscribers')
	await page.getByPlaceholder('Search by email').fill(ann)
	await page.keyboard.press('Enter')
	await expect(row(page, ann)).toContainText('Unsubscribed')

	await page.goto('/market/task')
	const campaign = row(page, name)
	await expect(campaign).toContainText('Finished')
	await campaign.getByRole('button', { name: 'Analytics' }).click()
	await expect(page).toHaveURL(/\/market\/task\/analytics\/\d+$/)
	const recipients = page.locator('.n-card').filter({ hasText: 'Recipients' }).last()
	await expect(async () => {
		await page.reload()
		await expect(row(page, gone)).toContainText('Bounced', { timeout: 3000 })
		await expect(row(page, ann)).toContainText('Delivered', { timeout: 3000 })
	}, 'the mail log is read every few seconds').toPass()
	await choose(recipients, 'Not opened')
	await expect(row(page, ann)).toBeHidden()
	await choose(recipients, 'Bounced')
	await expect(row(page, readers[1])).toBeHidden()
	const download = page.waitForEvent('download')
	await recipients.getByRole('button', { name: 'Export' }).click()
	const lines = (await readFile(await (await download).path(), 'utf8')).trim().split('\n')
	expect(lines).toHaveLength(2)
	expect(lines[1]).toContain(gone)
})

test('a campaign for later is changed before it goes out', async ({ page, api }) => {
	const { name, readers } = await makeGroup(api)
	await page.goto('/market/task/edit')
	const form = page.locator('.page')
	await field(form, 'Subject').locator('input').fill(name)
	await choose(field(form, 'Contact group'), name)
	const senders = field(form, 'More senders')
	await choose(senders, 'billing@northwind.test')
	await form.getByText('At a set time').click()
	await page.locator('.n-date-picker input').click()
	// The next month always lies ahead
	await page.locator('.n-date-panel-month__next').click()
	await page.locator('.n-date-panel-date:not(.n-date-panel-date--excluded)').first().click()
	await page.locator('.n-date-panel').getByRole('button', { name: 'Confirm' }).click()
	await form.getByRole('button', { name: 'Schedule campaign' }).click()

	const campaign = row(page, name)
	await campaign.getByRole('button', { name: 'Edit' }).click()
	await expect(field(form, 'Subject').locator('input')).toHaveValue(name)
	await expect(senders).toContainText('billing@northwind.test')
	await field(form, 'Subject').locator('input').fill(`${name}, once more`)
	await form.getByRole('button', { name: 'Save', exact: true }).click()
	await expect(row(page, `${name}, once more`)).toBeVisible()
	expect(await mailsTo(readers[0])).toEqual([])
})
