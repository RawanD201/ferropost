import { expect, field, own, row, test } from './test.ts'

test('a template is written as HTML, with colours and a preview', async ({ page }) => {
	const name = own('Spring')
	await page.goto('/template')
	await page.getByRole('button', { name: 'Add template' }).click()
	await page.getByText('Write the HTML yourself or upload a file.').click()
	await page.getByRole('button', { name: 'Create' }).click()
	const editor = page.locator('.monaco-editor').first()
	await editor.locator('.view-lines').click()
	await page.keyboard.insertText('<h1 class="big">Hello {{ .Subscriber.Email }}</h1>')
	const colours = await editor
		.locator('.view-line span span')
		.evaluateAll(parts => new Set(parts.map(part => getComputedStyle(part).color)).size)
	expect(colours, 'the editor knows HTML').toBeGreaterThan(2)
	await field(page, 'Name').locator('input').fill(name)
	await page.getByRole('button', { name: 'Save' }).click()

	await row(page, name).getByRole('button', { name: 'Preview' }).click()
	await expect(page.frameLocator('iframe').getByRole('heading', { name: /^Hello/ })).toBeVisible()
})

test('a template is built from blocks', async ({ page }) => {
	const name = own('Blocks')
	await page.goto('/template')
	await page.getByRole('button', { name: 'Add template' }).click()
	await page.getByRole('button', { name: 'Create' }).click()
	await field(page, 'Name').locator('input').fill(name)
	const column = page.getByText('Drag blocks into this column')
	await page.getByText('Heading', { exact: true }).dragTo(column)
	await expect(column).toBeHidden()
	await page.getByRole('button', { name: 'Save' }).click()
	await row(page, name).getByRole('button', { name: 'Preview' }).click()
	const mail = page.frameLocator('iframe')
	await expect(mail.getByText('Header', { exact: true })).toBeVisible()
	await expect(mail.getByText('Unsubscribe'), 'which every new mail has').toBeVisible()
})
