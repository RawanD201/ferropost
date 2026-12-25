import { afterEach, describe, expect, it, vi } from 'vitest'
import {
	appears,
	closeConsole,
	openConsole,
	path,
	pick,
	press,
	pressIn,
	refuse,
	sent,
	serve,
	shown,
	signIn,
	type,
} from '@/test/console'

// Drawing needs a real browser
vi.mock('@/components/base/bt-charts/index.vue', () => ({ default: { render: () => null } }))

const vip = { id: 11, group_id: 1, group_name: 'Customers', name: 'vip', create_time: 1_800_000_000 }
const fair = { ...vip, id: 21, group_id: 2, group_name: 'Leads', name: 'fair' }

const openTags = async (answers: Record<string, unknown> = {}) => {
	const requests = serve({
		'GET /account/me': { username: 'writer', role: 'marketing', pages: ['/'] },
		'GET /tags/list': { total: 2, list: [vip, fair] },
		'GET /tags/all': { list: [vip, fair] },
		'GET /contact/group/all': {
			list: [
				{ id: 1, name: 'Customers' },
				{ id: 2, name: 'Leads' },
			],
		},
		...answers,
	})
	signIn()
	await openConsole('/contacts/tags')
	await appears('2 in total')
	return requests
}

afterEach(closeConsole)

describe('tags', () => {
	it('are added to a group', async () => {
		const requests = await openTags({ 'POST /tags/create': null })
		await press('Add tag')
		await press('Confirm')
		expect(shown()).toContain('Enter a name for the tag')
		expect(sent(requests, 'POST /tags/create')).toEqual([])
		await type('Name', 'new')
		await pick('Group', 'Leads')
		await press('Confirm')
		expect(sent(requests, 'POST /tags/create')).toEqual([{ name: 'new', group_id: 2 }])
	})

	it('get another name, but no other group', async () => {
		const requests = await openTags({ 'POST /tags/update': null })
		await pressIn('fair', 'Edit')
		await expect(pick('Group', 'Customers')).rejects.toThrow('No "Customers"')
		await type('Name', 'spring fair')
		await press('Confirm')
		expect(sent(requests, 'POST /tags/update')).toEqual([{ id: 21, name: 'spring fair' }])
	})

	it('stay in the form when the server refuses them', async () => {
		await openTags({ 'POST /tags/create': refuse(400, 'This tag exists already') })
		await press('Add tag')
		await type('Name', 'vip')
		await press('Confirm')
		expect(shown()).toContain('This tag exists already')
		expect(shown()).toContain('Confirm')
	})

	it('are deleted after a question', async () => {
		const requests = await openTags({ 'POST /tags/delete': null })
		await pressIn('fair', 'Delete')
		expect(shown()).toContain('Delete the tag fair?')
		expect(sent(requests, 'POST /tags/delete')).toEqual([])
		await press('Delete')
		expect(sent(requests, 'POST /tags/delete')).toEqual([{ id: 21 }])
	})

	it('lead to their contacts', async () => {
		const requests = await openTags({
			'GET /contact/list_ndp': { total: 0, list: [] },
			'GET /contact/trend': { time_granularity: 'daily', daily_data: [] },
		})
		await pressIn('fair', 'Show contacts')
		expect(path()).toBe('/contacts/subscribers')
		await appears('No contact matches these filters')
		const search = requests.find(({ route }) => route === 'GET /contact/list_ndp')
		expect(search?.params).toMatchObject({ group_id: 2, tags: '21' })
	})

	it('go to many contacts at once', async () => {
		const requests = await openTags({ 'POST /tags/batch_contacts': null })
		await press('Tag many contacts')
		await press('Confirm')
		expect(shown()).toContain('Choose at least one tag')
		expect(shown()).toContain('Enter at least one address')

		await pick('Tags', 'vip')
		// Tags belong to one group
		await pick('Group', 'Leads')
		await expect(pick('Tags', 'vip')).rejects.toThrow('No "vip"')
		await pick('Tags', 'fair')
		await type('Addresses', 'anna@home.test\nben@home.test')
		await pick('Who gets the tags', 'Everyone in the group except these addresses')
		await press('Confirm')
		expect(sent(requests, 'POST /tags/batch_contacts')).toEqual([
			{ group_id: 2, tag_ids: [21], data: 'anna@home.test\nben@home.test', mark_include: 0 },
		])
	})
})
