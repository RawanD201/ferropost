import { afterEach, describe, expect, it } from 'vitest'
import {
	appears,
	attach,
	closeConsole,
	openConsole,
	pick,
	press,
	pressIn,
	refuse,
	row,
	select,
	sent,
	serve,
	shown,
	signIn,
	tick,
	type,
	written,
} from '@/test/console'

const GB = 1024 ** 3

const sales = {
	username: 'sales@shop.test',
	full_name: 'Sales',
	local_part: 'sales',
	domain: 'shop.test',
	is_admin: 0,
	mx: 'mail.shop.test',
	quota: 2.5 * GB,
	quota_active: 1,
	used_quota: GB,
	active: 1,
}
const info = { ...sales, username: 'info@fair.test', local_part: 'info', domain: 'fair.test', full_name: '' }

const openMailboxes = async (answers: Record<string, unknown> = {}) => {
	const requests = serve({
		'GET /account/me': { username: 'admin', role: 'admin', pages: ['/'] },
		'GET /mailbox/list': { total: 2, list: [sales, info] },
		'GET /domains/all': [{ domain: 'fair.test' }, { domain: 'shop.test' }],
		...answers,
	})
	signIn()
	await openConsole('/mailbox')
	await appears('2 in total')
	return requests
}

afterEach(closeConsole)

describe('a new mailbox', () => {
	it('gets a password that is shown once', async () => {
		const requests = await openMailboxes({ 'POST /mailbox/create': null })
		await press('Add mailbox')
		await press('Add mailbox')
		expect(shown()).toContain('Enter an address and choose a domain')
		expect(sent(requests, 'POST /mailbox/create')).toEqual([])

		await type('Address', 'anna')
		const password = written('Password')
		expect(password.length).toBeGreaterThanOrEqual(8)
		await press('Add mailbox')
		expect(sent(requests, 'POST /mailbox/create')).toEqual([
			{
				local_part: 'anna',
				domain: 'fair.test',
				// The name follows the address
				full_name: 'anna',
				password,
				quota: 5 * GB,
				quota_active: 1,
				isAdmin: 0,
				active: 1,
			},
		])
		expect(shown()).toContain('Save these passwords now')
		expect(shown()).toContain(`anna@fair.test${password}`)
	})

	it('needs a password that is hard to guess', async () => {
		const requests = await openMailboxes({ 'POST /mailbox/create': null })
		await press('Add mailbox')
		await type('Address', 'anna')
		await type('Password', 'short')
		expect(shown()).toContain('Password must be at least 8 characters')
		await type('Password', 'longenough')
		expect(shown()).toContain('Use at least one uppercase letter')
		await press('Add mailbox')
		expect(sent(requests, 'POST /mailbox/create')).toEqual([])
	})

	it('keeps a name that was typed, and its limits', async () => {
		const requests = await openMailboxes({ 'POST /mailbox/create': null })
		await press('Add mailbox')
		await type('Address', 'anna')
		await type('Display name', 'Anna B.')
		await type('Address', 'anna.b')
		await type('Storage', '750')
		await pick('Storage', 'MB')
		await pick('Type', 'Admin')
		await press('Add mailbox')
		expect(sent(requests, 'POST /mailbox/create')[0]).toMatchObject({
			local_part: 'anna.b',
			full_name: 'Anna B.',
			quota: 750 * 1024 ** 2,
			isAdmin: 1,
		})
	})

	it('can be without a limit, but not with one of 0', async () => {
		const requests = await openMailboxes({ 'POST /mailbox/create': null })
		await press('Add mailbox')
		await type('Address', 'anna')
		await type('Storage', '0')
		await press('Add mailbox')
		expect(shown()).toContain('Enter a limit above 0')
		expect(sent(requests, 'POST /mailbox/create')).toEqual([])
		await tick('Limit the storage')
		await press('Add mailbox')
		expect(sent(requests, 'POST /mailbox/create')[0]).toMatchObject({ quota_active: 0 })
	})

	it('stays in the form when the server refuses it', async () => {
		await openMailboxes({ 'POST /mailbox/create': refuse(400, 'The domain has no room for it') })
		await press('Add mailbox')
		await type('Address', 'anna')
		await press('Add mailbox')
		expect(shown()).toContain('The domain has no room for it')
		expect(shown()).not.toContain('Save these passwords now')
		expect(written('Address')).toBe('anna')
	})
})

describe('several mailboxes', () => {
	it('are made at once', async () => {
		const requests = await openMailboxes({
			'POST /mailbox/batch_create': [
				{ username: 'user1ab@shop.test', password: 'First-1' },
				{ username: 'user2cd@shop.test', password: 'Second-2' },
			],
		})
		await press('Add several')
		await press('Add several')
		expect(shown()).toContain('Enter the start of the name')
		expect(sent(requests, 'POST /mailbox/batch_create')).toEqual([])

		await pick('Domain', 'shop.test')
		await type('Name starts with', 'user')
		await type('How many', '2')
		await press('Add several')
		expect(sent(requests, 'POST /mailbox/batch_create')).toEqual([
			{ domain: 'shop.test', prefix: 'user', count: 2, quota: 5 * GB, quota_active: 1 },
		])
		expect(shown()).toContain('user2cd@shop.testSecond-2')
	})

	it('come from a file, and the good rows of a bad one stay', async () => {
		let list = [sales, info]
		const requests = await openMailboxes({
			'GET /mailbox/list': () => ({ total: list.length, list }),
			'POST /mailbox/import': refuse(400, 'Line 3: the address is taken'),
		})
		await press('Import')
		// The dialog's button has the same name
		await press('Import')
		expect(shown()).toContain('Choose a file')
		expect(sent(requests, 'POST /mailbox/import')).toEqual([])

		await attach([new File(['username\nnew@shop.test'], 'boxes.csv')])
		list = [...list, { ...sales, username: 'new@shop.test' }]
		await press('Import')
		expect(sent(requests, 'POST /mailbox/import')).toEqual([
			{ file_data: 'username\nnew@shop.test', file_type: 'csv' },
		])
		expect(shown()).toContain('Line 3: the address is taken')
		await appears('3 in total')
	})
})

describe('a mailbox', () => {
	it('is changed without its password', async () => {
		const requests = await openMailboxes({ 'POST /mailbox/update': null })
		await pressIn('info@fair.test', 'Edit')
		// One without a name is called as its address
		expect(written('Display name')).toBe('info')
		expect(written('Password')).toBe('')
		await type('Display name', 'Information')
		await press('Save')
		expect(sent(requests, 'POST /mailbox/update')).toEqual([
			{
				local_part: 'info',
				domain: 'fair.test',
				full_name: 'Information',
				password: '',
				quota: 2.5 * GB,
				quota_active: 1,
				isAdmin: 0,
				active: 1,
			},
		])
		expect(shown()).not.toContain('Save these passwords now')
	})

	it('is switched off in the table', async () => {
		const requests = await openMailboxes({ 'POST /mailbox/update': null })
		await tick('Active: sales@shop.test')
		expect(sent(requests, 'POST /mailbox/update')).toEqual([
			{
				local_part: 'sales',
				domain: 'shop.test',
				full_name: 'Sales',
				password: '',
				quota: 2.5 * GB,
				quota_active: 1,
				isAdmin: 0,
				active: 0,
			},
		])
		const active = row('sales@shop.test').querySelector('[role=switch]')
		expect(active?.getAttribute('aria-checked')).toBe('false')
	})

	it('is deleted after a question, alone or with others', async () => {
		const requests = await openMailboxes({ 'POST /mailbox/delete': null })
		await select('sales@shop.test', 'info@fair.test')
		await press('Delete')
		expect(shown()).toContain('Delete 2 mailboxes?')
		expect(sent(requests, 'POST /mailbox/delete')).toEqual([])
		await press('Delete')
		expect(sent(requests, 'POST /mailbox/delete')).toEqual([
			{ emails: ['sales@shop.test', 'info@fair.test'] },
		])
	})

	it('is found by its domain', async () => {
		const requests = await openMailboxes({
			'GET /mailbox/list': (_: unknown, { domain }: { domain: string }) =>
				domain ? { total: 1, list: [info] } : { total: 2, list: [sales, info] },
		})
		await pick('', 'fair.test')
		await appears('1 in total')
		const last = requests.findLast(({ route }) => route === 'GET /mailbox/list')
		expect(last?.params).toMatchObject({ domain: 'fair.test', keyword: '', page: 1 })
	})
})
