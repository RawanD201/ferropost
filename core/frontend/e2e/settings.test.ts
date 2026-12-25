import { choose, expect, test } from './test.ts'

test('old mail is deleted only after a question', async ({ page }) => {
	await page.goto('/settings/common?section=system')
	const setting = page.locator('.setting-row').filter({ hasText: 'Old mail' })
	const trash = setting.locator('label').filter({ hasText: 'Trash' })
	const save = setting.getByRole('button', { name: 'Save' })
	const question = page.locator('.n-dialog')
	await choose(trash, 'After 30 days')
	await save.click()
	await expect(question).toContainText('Mail that is already older than this is deleted for good')
	await question.getByRole('button', { name: /Save|Confirm/ }).click()
	await expect(question).toBeHidden()
	await page.reload()
	await expect(trash).toContainText('After 30 days')

	await choose(trash, 'Never delete')
	await save.click()
	await expect(save, 'nothing more is deleted: no question').toBeDisabled()
	await page.reload()
	await expect(trash).toContainText('Never delete')
})
