import { createHmac } from 'node:crypto'
import { OUTSIDE } from './server/addresses.ts'
import { callsTo, expect, field, own, row, test } from './test.ts'

test('a webhook is added, tried out, and tells when it is not heard', async ({
	page,
	expected,
}) => {
	const name = own('crm').replace(' ', '-')
	await page.goto('/settings/webhooks')
	await page.getByRole('button', { name: 'Add webhook' }).click()
	const form = page.locator('.n-modal')
	const save = form.getByRole('button', { name: 'Save' })
	await save.click()
	await expect(form.getByText('Choose at least one event')).toBeVisible()
	await field(form, 'Name').locator('input').fill(name)
	await field(form, 'Address').locator('input').fill(`${OUTSIDE}/hook/${name}`)
	for (const event of ['Mail bounced', 'Link clicked'])
		await form.getByText(event, { exact: true }).click()
	await save.click()

	const webhook = row(page, name)
	const choose = async (action: string) => {
		await webhook.getByRole('button', { name: action }).click()
	}
	await choose('Test')
	await expect.poll(() => callsTo(name)).toHaveLength(1)
	await choose('Edit')
	const secret = await field(form, 'Secret').locator('.font-mono, code, .value').first().innerText()
	const [call] = await callsTo(name)
	const [, time, signature] = /^t=(\d+),v1=(\w+)$/.exec(call.signature)!
	expect(signature).toBe(createHmac('sha256', secret).update(`${time}.${call.body}`).digest('hex'))

	await field(form, 'Address').locator('input').fill(`${OUTSIDE}/hook/${name}/broken`)
	await save.click()
	await expect(form).toBeHidden()
	expected.push(/webhooks\/test/)
	await choose('Test')
	await expect(page.getByText(/500/).first()).toBeVisible()
})
