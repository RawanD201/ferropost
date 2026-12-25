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
	type,
	written,
} from '@/test/console'

const shop = {
	id: 8,
	api_key: 'k-123',
	api_name: 'Web shop',
	template_id: 5,
	subject: 'Your order',
	addresser: 'sales@shop.test',
	full_name: 'Orders',
	server_addresser: 'https://mail.shop.test/api/batch_mail/api/send',
	unsubscribe: 0,
	track_open: 0,
	track_click: 1,
	active: 1,
	send_count: 12,
	open_rate: 50,
	click_rate: 25,
	bounce_rate: 0,
	group_id: 2,
	ip_whitelist: ['192.0.2.1', '192.0.2.2'],
}

const openKeys = async (answers: Record<string, unknown> = {}) => {
	const requests = serve({
		'GET /account/me': { username: 'admin', role: 'admin', pages: ['/'] },
		'GET /batch_mail/api/list': { total: 1, list: [shop] },
		'GET /batch_mail/api/overview_stats': { total_send: 12 },
		'GET /domains/all': [{ domain: 'shop.test', default: 1 }],
		'GET /mailbox/list': {
			total: 2,
			list: [
				{ username: 'news@shop.test', full_name: 'The Shop', domain: 'shop.test', active: 1 },
				{ username: 'sales@shop.test', full_name: 'Sales', domain: 'shop.test', active: 1 },
			],
		},
		'GET /email_template/all': [
			{ id: 4, temp_name: 'Winter', html_content: '<p>Snow</p>' },
			{ id: 5, temp_name: 'Order', html_content: '<p>Thanks</p>' },
		],
		'GET /contact/group/all': {
			list: [
				{ id: 1, name: 'Customers' },
				{ id: 2, name: 'Leads' },
			],
		},
		...answers,
	})
	signIn()
	await openConsole('/send')
	await appears('Web shop')
	return requests
}

afterEach(closeConsole)

describe('a new API key', () => {
	it('needs a name and a subject', async () => {
		const requests = await openKeys({ 'POST /batch_mail/api/create': null })
		await press('Add API key')
		await press('Confirm')
		expect(shown()).toContain('Enter a name')
		expect(shown()).toContain('What the mail is about')
		expect(sent(requests, 'POST /batch_mail/api/create')).toEqual([])

		await type('Name', 'Passwords')
		await type('Subject', 'A new password')
		await press('More options')
		await tick('Track clicks')
		await type('Allowed IP addresses', ' 192.0.2.1, ,192.0.2.2 ')
		await pick('Group for new recipients', 'Customers')
		await press('Confirm')
		expect(sent(requests, 'POST /batch_mail/api/create')).toEqual([
			{
				api_name: 'Passwords',
				addresser: 'news@shop.test',
				full_name: 'The Shop',
				subject: 'A new password',
				template_id: 4,
				active: 1,
				unsubscribe: 1,
				track_open: 1,
				track_click: 0,
				ip_whitelist: ['192.0.2.1', '192.0.2.2'],
				group_id: 1,
			},
		])
	})

	it('stays in the form when the server refuses it', async () => {
		await openKeys({ 'POST /batch_mail/api/create': refuse(400, 'This name is taken') })
		await press('Add API key')
		await type('Name', 'Web shop')
		await type('Subject', 'Your order')
		await press('Confirm')
		expect(shown()).toContain('This name is taken')
		expect(written('Name')).toBe('Web shop')
	})
})

describe('an API key', () => {
	it('is changed, and keeps the rest', async () => {
		const requests = await openKeys({ 'POST /batch_mail/api/update': null })
		await pressIn('Web shop', 'Edit')
		await type('Subject', 'Thank you')
		await tick('Active')
		await press('Confirm')
		expect(sent(requests, 'POST /batch_mail/api/update')).toEqual([
			{
				id: 8,
				api_name: 'Web shop',
				addresser: 'sales@shop.test',
				full_name: 'Orders',
				subject: 'Thank you',
				template_id: 5,
				active: 0,
				unsubscribe: 0,
				track_open: 0,
				track_click: 1,
				ip_whitelist: ['192.0.2.1', '192.0.2.2'],
				group_id: 2,
			},
		])
	})

	it('comes with a command to try it', async () => {
		await openKeys()
		await pressIn('Web shop', 'Test')
		await type('Address for a test mail', 'me@home.test')
		expect(shown()).toContain("'https://mail.shop.test/api/batch_mail/api/send'")
		expect(shown()).toContain('X-API-Key: k-123')
		expect(shown()).toContain('"recipient": "me@home.test"')
	})

	it('is deleted after a question', async () => {
		const requests = await openKeys({ 'POST /batch_mail/api/delete': null })
		expect(row('Web shop').textContent).toContain('50%')
		await pressIn('Web shop', 'Delete')
		expect(shown()).toContain('Software that uses it can no longer send mail')
		expect(sent(requests, 'POST /batch_mail/api/delete')).toEqual([])
		await press('Delete')
		expect(sent(requests, 'POST /batch_mail/api/delete')).toEqual([{ id: 8 }])
	})
})
