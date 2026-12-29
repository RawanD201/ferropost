import { expect, test } from './test.ts'

/** One dark pixel */
const PICTURE =
	'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg=='

test('a picture of a brand is taken out again', async ({ page, api }) => {
	const domain = 'northwind.test'
	await api('askai/project/create', { domain })
	for (const name of ['Roasted beans', 'Old banner']) {
		await api('askai/project/upload_image', {
			domain,
			image: PICTURE,
			filename: `${name}.png`,
			alt_text: name,
		})
	}
	await page.goto(`/domain/edit-domain/${domain}`)
	await page.locator('.n-tabs-tab').filter({ hasText: 'Brand' }).click()
	const pictures = page.locator('.pictures .picture')
	await expect(pictures).toHaveCount(2)
	const image = pictures.filter({ hasText: 'Roasted beans' }).locator('img')
	await expect
		.poll(() => image.evaluate((img: HTMLImageElement) => img.naturalWidth), 'it is loaded')
		.toBe(1)

	await page.getByRole('button', { name: 'Remove Old banner' }).click()
	const question = page.locator('.n-dialog')
	await expect(question).toContainText('also those already sent')
	await question.getByRole('button', { name: 'Delete' }).click()
	await expect(pictures).toHaveCount(1)
	await page.reload()
	await page.locator('.n-tabs-tab').filter({ hasText: 'Brand' }).click()
	await expect(pictures).toHaveText(['Roasted beans'])
})
