import { afterEach, describe, expect, it, vi } from 'vitest'
import {
	appears,
	attach,
	closeConsole,
	openConsole,
	patience,
	pick,
	press,
	pressIn,
	refuse,
	type Request,
	row,
	select,
	sent,
	serve,
	shown,
	signIn,
	tick,
	type,
} from '@/test/console'

// Drawing needs a real browser
vi.mock('@/components/base/bt-charts/index.vue', () => ({ default: { render: () => null } }))

const contact = (id: number, email: string, more = {}) => ({
	id,
	email,
	active: 1,
	status: 1,
	last_active_at: 0,
	group_id: 1,
	group_name: 'Customers',
	attribs: {},
	tags: [],
	...more,
})

const everything = {
	'GET /account/me': { username: 'writer', role: 'marketing', pages: ['/'] },
	'GET /contact/list_ndp': {
		total: 42,
		list: [
			contact(1, 'anna@home.test', { attribs: { city: 'Oslo' }, tags: [{ id: 11, name: 'vip' }] }),
			contact(2, 'ben@home.test', { active: 0 }),
			contact(3, 'carl@home.test', { status: 0 }),
		],
	},
	'GET /contact/trend': { time_granularity: 'daily', daily_data: [] },
	'GET /contact/group/all': {
		list: [
			{ id: 1, name: 'Customers' },
			{ id: 2, name: 'Leads' },
		],
	},
	'GET /tags/all': {
		list: [
			{ id: 11, group_id: 1, name: 'vip' },
			{ id: 21, group_id: 2, name: 'fair' },
		],
	},
}

const openContacts = async (answers: Record<string, unknown> = {}) => {
	const requests = serve({ ...everything, ...answers })
	signIn()
	await openConsole('/contacts/subscribers')
	await appears('anna@home.test')
	return requests
}

const searches = (requests: Request[]) =>
	requests.filter(({ route }) => route === 'GET /contact/list_ndp').map(({ params }) => params)

/** Waits for the next search, returns its filter */
const nextSearch = async (requests: Request[], change: () => Promise<unknown>) => {
	const before = searches(requests).length
	await change()
	await vi.waitFor(() => expect(searches(requests).length).toBeGreaterThan(before), patience)
	await appears('in total')
	return searches(requests).at(-1)
}

afterEach(closeConsole)

describe('contacts', () => {
	it('show what each one is', async () => {
		await openContacts()
		expect(row('anna@home.test').textContent).toContain('Subscribed')
		expect(row('anna@home.test').textContent).toContain('vip')
		expect(row('ben@home.test').textContent).toContain('Unsubscribed')
		expect(row('carl@home.test').textContent).toContain('Unconfirmed')
	})

	it('are found by group, tag, status and activity', async () => {
		const requests = await openContacts()
		const all = {
			page: 1,
			page_size: 10,
			group_id: 0,
			keyword: '',
			active: -1,
			last_active_status: -1,
			time_interval: 0,
			tags: '',
		}
		expect(searches(requests)).toEqual([all])
		expect(shown()).not.toContain('Delete all')

		const choose = (nth: number, option: string) => nextSearch(requests, () => pick('', option, nth))
		expect(await choose(0, 'Customers')).toEqual({ ...all, group_id: 1 })
		// Tags of other groups are not offered
		await expect(pick('', 'fair', 2)).rejects.toThrow('No "fair"')
		expect(await choose(2, 'vip')).toEqual({ ...all, group_id: 1, tags: '11' })
		expect(await choose(1, 'Unsubscribed')).toMatchObject({ active: 0, tags: '11' })
		// Without another choice activity means that of the past year
		expect(await choose(3, 'Not active')).toMatchObject({ last_active_status: 0, time_interval: 365 })
		expect(await choose(4, 'Past 90 days')).toMatchObject({ last_active_status: 0, time_interval: 90 })
		expect(await choose(3, 'Any activity')).toMatchObject({ last_active_status: -1, time_interval: 0 })
		// The tags belong to the group that was left
		expect(await choose(0, 'Leads')).toMatchObject({ group_id: 2, tags: '' })
	})

	it('are deleted one at a time, after a question', async () => {
		const requests = await openContacts({ 'POST /contact/delete_ndp': null })
		await pressIn('ben@home.test', 'Delete')
		expect(shown()).toContain('Delete ben@home.test from this group?')
		expect(sent(requests, 'POST /contact/delete_ndp')).toEqual([])
		await press('Delete')
		expect(sent(requests, 'POST /contact/delete_ndp')).toEqual([{ ids: [2] }])
	})

	it('are deleted by selection', async () => {
		const requests = await openContacts({ 'POST /contact/delete_ndp': null })
		await select('anna@home.test', 'carl@home.test')
		await press('Delete')
		expect(shown()).toContain('Delete the 2 selected contacts?')
		await press('Delete')
		expect(sent(requests, 'POST /contact/delete_ndp')).toEqual([{ ids: [1, 3] }])
	})
})

describe('deleting all contacts found', () => {
	const search = async (requests: Request[], word: string) => {
		await type('Search by email', word)
		return nextSearch(requests, async () => {
			const input = document.querySelector<HTMLInputElement>('.bt-search input')!
			input.dispatchEvent(new KeyboardEvent('keyup', { key: 'Enter', bubbles: true }))
		})
	}

	it('goes by the filter on screen and the number that was shown', async () => {
		const requests = await openContacts({ 'POST /contact/delete_filtered': null })
		await search(requests, 'home')
		// What is typed but not searched for does not count
		await type('Search by email', 'h')
		await press('Delete all 42 found')
		expect(shown()).toContain('The current filter finds 42 contacts')
		expect(sent(requests, 'POST /contact/delete_filtered')).toEqual([])
		await press('Delete')
		expect(sent(requests, 'POST /contact/delete_filtered')).toEqual([
			{
				group_id: 0,
				keyword: 'home',
				active: -1,
				last_active_status: -1,
				time_interval: 0,
				tags: '',
				expected: 42,
			},
		])
	})

	it('shows the new number when the server finds another one', async () => {
		let total = 42
		const requests = await openContacts({
			'GET /contact/list_ndp': () => ({ ...everything['GET /contact/list_ndp'], total }),
			'POST /contact/delete_filtered': refuse(409, 'The filter finds other contacts now'),
		})
		await search(requests, 'home')
		total = 43
		await press('Delete all 42 found')
		await press('Delete')
		expect(shown()).toContain('The filter finds other contacts now')
		await appears('Delete all 43 found')
	})
})

describe('importing contacts', () => {
	const imported = (requests: Request[]) => sent(requests, 'POST /contact/group/import')
	const answers = { 'POST /contact/group/import': null }

	it('takes a file', async () => {
		const requests = await openContacts(answers)
		await press('Import contacts')
		await press('Confirm')
		expect(shown()).toContain('Choose at least one group')

		await pick('Groups', 'Customers')
		await pick('Groups', 'Leads')
		await press('Confirm')
		expect(shown()).toContain('Choose a CSV file')
		expect(imported(requests)).toEqual([])

		await attach([new File(['email\nanna@home.test'], 'people.csv', { type: 'text/csv' })], 'Contacts')
		expect(shown()).toContain('people.csv')
		await tick('Overwrite existing contacts')
		await press('Confirm')
		expect(imported(requests)).toEqual([
			{
				group_ids: [1, 2],
				import_type: 1,
				contacts: '',
				file_data: 'email\nanna@home.test',
				file_type: 'csv',
				overwrite: 1,
				default_active: 1,
				status: 1,
			},
		])
	})

	it('takes text', async () => {
		const requests = await openContacts(answers)
		await press('Import contacts')
		await pick('Groups', 'Leads')
		await tick('Paste text')
		await press('Confirm')
		expect(shown()).toContain('Paste at least one address')
		await type('Contacts', 'anna@home.test')
		await pick('Subscription', 'Unsubscribed')
		await pick('Address', 'Not confirmed')
		await press('Confirm')
		expect(imported(requests)).toEqual([
			{
				group_ids: [2],
				import_type: 2,
				contacts: 'anna@home.test',
				file_data: '',
				file_type: '',
				overwrite: 0,
				default_active: 0,
				status: 0,
			},
		])
	})

	it('starts with the group on screen', async () => {
		const requests = await openContacts(answers)
		await nextSearch(requests, () => pick('', 'Leads', 0))
		await press('Import contacts')
		await tick('Paste text')
		await type('Contacts', 'anna@home.test')
		await press('Confirm')
		expect(imported(requests)[0].group_ids).toEqual([2])
	})

	it('refuses a file that is too large', async () => {
		const requests = await openContacts(answers)
		await press('Import contacts')
		await pick('Groups', 'Leads')
		await attach([new File(['x'.repeat(5 * 1024 * 1024 + 1)], 'many.csv')], 'Contacts')
		expect(shown()).toContain('many.csv')
		await press('Confirm')
		expect(imported(requests)).toEqual([])
	})

	it('stays open with what the server found wrong', async () => {
		await openContacts({ 'POST /contact/group/import': refuse(400, 'Line 3 has no address') })
		await press('Import contacts')
		await pick('Groups', 'Leads')
		await tick('Paste text')
		await type('Contacts', 'anna')
		await press('Confirm')
		expect(shown()).toContain('Line 3 has no address')
		expect(shown()).toContain('Overwrite existing contacts')
	})
})

describe('one contact', () => {
	it('is changed', async () => {
		const requests = await openContacts({ 'POST /contact/edit_ndp': null })
		await pressIn('anna@home.test', 'Edit')
		await type('Attributes (JSON)', '["Oslo"]')
		await press('Confirm')
		expect(shown()).toContain('Attributes must be a JSON object')
		expect(sent(requests, 'POST /contact/edit_ndp')).toEqual([])

		await type('Attributes (JSON)', '{ "city": "Bergen" }')
		await pick('Subscription', 'Unsubscribed')
		await press('Confirm')
		expect(sent(requests, 'POST /contact/edit_ndp')).toEqual([
			{ id: 1, active: 0, status: 1, attribs: '{"city":"Bergen"}' },
		])
	})
})

describe('tagging the selected contacts', () => {
	it('needs one group and a tag', async () => {
		const requests = await openContacts({ 'POST /contact/batch_tags_opt': null })
		await select('anna@home.test')
		// Tags belong to a group
		await press('Set tags')
		expect(shown()).not.toContain('Add these tags')

		await nextSearch(requests, () => pick('', 'Customers', 0))
		await select('anna@home.test', 'ben@home.test')
		await press('Set tags')
		await press('Confirm')
		expect(shown()).toContain('Choose at least one tag')
		await pick('Tags', 'vip')
		await pick('Action', 'Remove these tags')
		await press('Confirm')
		expect(sent(requests, 'POST /contact/batch_tags_opt')).toEqual([{ ids: [1, 2], tag_ids: [11], action: 2 }])
	})
})
