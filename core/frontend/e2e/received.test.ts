import { expect, test } from './test.ts'

test('a received mail is read without its script or pictures', async ({ page, expected }) => {
	expected.push(/^console: Loading the image 'https:\/\/paper-mill.test/)
	await page.goto('/received')
	await page.getByText('Invoice 1042').click()
	const mail = page.frameLocator('iframe')
	await expect(mail.getByText('Hello, the invoice is attached.')).toBeVisible()
	await expect(page.getByText('Pictures from the internet are not loaded')).toBeVisible()
	const download = page.waitForEvent('download')
	await page.getByRole('button', { name: /Invoice März/ }).click()
	expect((await download).suggestedFilename()).toBe('Invoice März.pdf')
	await page.getByText('Headers', { exact: true }).click()
	await expect(page.getByText('multipart/mixed')).toBeVisible()
})

test('received mail is searched', async ({ page }) => {
	await page.goto('/received')
	await expect(page.getByText('You have won')).toBeVisible()
	await page.getByPlaceholder('Search sender or subject').fill('tom')
	await page.keyboard.press('Enter')
	await expect(page.getByText('You have won')).toBeHidden()
	await expect(page.getByText('A question')).toBeVisible()
})
