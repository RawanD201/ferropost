import { afterEach, describe, expect, it } from 'vitest'
import {
	appears,
	closeConsole,
	openConsole,
	pick,
	press,
	pressIn,
	refuse,
	row,
	sent,
	serve,
	shown,
	signIn,
	tick,
} from '@/test/console'

const gone = {
	id: 5,
	recipient: 'gone@home.test',
	description: 'User unknown',
	state: true,
	count: 1,
	create_time: 1_800_000_000,
}
const often = { ...gone, id: 6, recipient: 'often@home.test', state: false, count: 3 }
const once = { ...gone, id: 7, recipient: 'once@home.test', state: false, count: 2 }

const openList = async (answers: Record<string, unknown> = {}) => {
	const requests = serve({
		'GET /account/me': { username: 'writer', role: 'marketing', pages: ['/'] },
		'GET /abnormal_recipient/list': { total: 3, list: [gone, often, once] },
		'GET /abnormal_recipient/check_switch': 1,
		'GET /contact/group/all': { list: [{ id: 2, name: 'Leads' }] },
		...answers,
	})
	signIn()
	await openConsole('/contacts/suspend')
	await appears('3 in total')
	return requests
}

const automatic = () => document.querySelector<HTMLElement>('label [role=switch]')!

afterEach(closeConsole)

describe('the suspend list', () => {
	it('tells who gets no more mail', async () => {
		await openList()
		expect(row('gone@home.test').textContent).toContain('Blocked')
		expect(row('often@home.test').textContent).toContain('Blocked')
		expect(row('once@home.test').textContent).toContain('Watching')
	})

	it('lets one address go, after a question', async () => {
		const requests = await openList({ 'POST /abnormal_recipient/delete': null })
		await pressIn('gone@home.test', 'Delete')
		expect(shown()).toContain('Remove gone@home.test from this list?')
		expect(sent(requests, 'POST /abnormal_recipient/delete')).toEqual([])
		await press('Delete')
		expect(sent(requests, 'POST /abnormal_recipient/delete')).toEqual([{ id: 5 }])
	})

	it('is cleared after a question', async () => {
		const requests = await openList({ 'POST /abnormal_recipient/clear_abnormal': null })
		await press('Clear list')
		expect(shown()).toContain('Remove all addresses from this list?')
		expect(sent(requests, 'POST /abnormal_recipient/clear_abnormal')).toEqual([])
		await press('Clear list')
		expect(sent(requests, 'POST /abnormal_recipient/clear_abnormal')).toHaveLength(1)
	})

	it('keeps its switch as it is when the server refuses', async () => {
		const requests = await openList({
			'POST /abnormal_recipient/set_check_switch': refuse(500, 'Not saved'),
		})
		expect(automatic().getAttribute('aria-checked')).toBe('true')
		automatic().click()
		await appears('Not saved')
		expect(sent(requests, 'POST /abnormal_recipient/set_check_switch')).toEqual([{ oper: 0 }])
		expect(automatic().getAttribute('aria-checked')).toBe('true')
	})

	it('scans a group and shows the log', async () => {
		const requests = await openList({
			'POST /abnormal_recipient/check_group': null,
			'POST /abnormal_recipient/get_scan_log': 'nowhere.test takes no mail\nCheck finished',
		})
		await press('Scan a group')
		await press('Scan')
		expect(shown()).toContain('Choose a group')
		expect(sent(requests, 'POST /abnormal_recipient/check_group')).toEqual([])
		await pick('Group', 'Leads')
		await tick('Add them to the suspend list')
		await press('Scan')
		expect(sent(requests, 'POST /abnormal_recipient/check_group')).toEqual([{ group_id: 2, oper: 2 }])
		await press('Scan log')
		await appears('nowhere.test takes no mail')
	})
})
