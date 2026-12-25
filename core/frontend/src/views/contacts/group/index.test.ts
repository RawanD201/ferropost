import { afterEach, describe, expect, it, vi } from 'vitest'
import {
	appears,
	attach,
	closeConsole,
	openConsole,
	path,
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
	type,
} from '@/test/console'

// Drawing needs a real browser
vi.mock('@/components/base/bt-charts/index.vue', () => ({ default: { render: () => null } }))

const customers = {
	id: 1,
	name: 'Customers',
	total_count: 120,
	unsubscribe_count: 20,
	double_optin: 0,
	create_time: 1_800_000_000,
}
const leads = { ...customers, id: 2, name: 'Leads', total_count: 7, unsubscribe_count: 0, double_optin: 1 }

const openGroups = async (answers: Record<string, unknown> = {}) => {
	const requests = serve({
		'GET /account/me': { username: 'writer', role: 'marketing', pages: ['/'] },
		'GET /contact/group/list': { total: 2, list: [customers, leads] },
		'GET /contact/group/all': { list: [customers, leads] },
		...answers,
	})
	signIn()
	await openConsole('/contacts/group')
	await appears('2 in total')
	return requests
}

afterEach(closeConsole)

describe('groups', () => {
	it('count who still gets mail', async () => {
		await openGroups()
		expect(row('Customers').textContent).toContain('100')
		expect(row('Leads').textContent).toContain('Confirmed by email')
	})

	it('are made with a file of contacts', async () => {
		const requests = await openGroups({ 'POST /contact/group/create': { id: 3 } })
		await press('Add group')
		await press('Confirm')
		expect(shown()).toContain('Enter a name for the group')
		expect(sent(requests, 'POST /contact/group/create')).toEqual([])

		await type('Name', 'Fair')
		await pick('Sign-up', 'Confirmed by email')
		await attach([new File(['email\nanna@home.test'], 'fair.csv')], 'Contacts (optional)')
		await press('Confirm')
		expect(sent(requests, 'POST /contact/group/create')).toEqual([
			{
				create_type: 2,
				name: 'Fair',
				description: '',
				double_optin: 1,
				file_data: 'email\nanna@home.test',
				file_type: 'csv',
			},
		])
	})

	it('get another name', async () => {
		const requests = await openGroups({ 'POST /contact/group/update': null })
		await pressIn('Leads', 'Rename')
		await type('Name', 'Visitors')
		await press('Confirm')
		expect(sent(requests, 'POST /contact/group/update')).toEqual([{ group_id: 2, name: 'Visitors' }])
	})

	it('are deleted with their contacts, after a question', async () => {
		const requests = await openGroups({ 'POST /contact/group/delete': refuse(400, 'A campaign uses it') })
		await pressIn('Leads', 'Delete')
		expect(shown()).toContain('Delete the group Leads and its contacts?')
		expect(sent(requests, 'POST /contact/group/delete')).toEqual([])
		await press('Delete')
		expect(sent(requests, 'POST /contact/group/delete')).toEqual([{ group_ids: [2] }])
		expect(shown()).toContain('A campaign uses it')
	})

	it('are exported together', async () => {
		const requests = await openGroups({ 'POST /contact/group/export': null })
		await select('Customers', 'Leads')
		await press('Export')
		expect(shown()).toContain('Export the contacts of the selected groups (2)')
		await press('Export')
		expect(sent(requests, 'POST /contact/group/export')).toEqual([
			{ format: 'csv', include_unsubscribe: true, group_ids: [1, 2], export_type: 1 },
		])
	})

	it('lead to their contacts', async () => {
		const requests = await openGroups({
			'GET /tags/all': { list: [] },
			'GET /contact/list_ndp': { total: 0, list: [] },
			'GET /contact/trend': { time_granularity: 'daily', daily_data: [] },
		})
		await press('Leads')
		expect(path()).toBe('/contacts/subscribers')
		await appears('No contact matches these filters')
		const search = requests.find(({ route }) => route === 'GET /contact/list_ndp')
		expect(search?.params).toMatchObject({ group_id: 2, tags: '' })
	})
})
