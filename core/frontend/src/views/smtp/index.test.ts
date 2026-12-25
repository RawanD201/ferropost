import { afterEach, describe, expect, it } from 'vitest'
import {
	chooseEntry,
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

const mailgun = {
	id: 3,
	rtype: 'mailgun',
	smtp_name: 'Mailgun',
	remark: 'Newsletters',
	sender_domains: ['shop.test'],
	relay_host: 'smtp.mailgun.org',
	relay_port: '2525',
	auth_user: 'postmaster',
	auth_password: '',
	active: 1,
	auth_method: 'NONE',
	skip_tls_verify: 1,
	helo_name: 'mail.shop.test',
	check_spf: 1,
	spf_records: [
		{ check: 1, dns_record: { type: 'TXT', host: 'shop.test', value: 'v=spf1 include:mailgun.org ~all' } },
		{ check: 0, dns_record: { type: 'TXT', host: 'fine.test', value: 'v=spf1 mx ~all' } },
	],
	smtp_status: { status: true, msg: '' },
}

const openRelays = async (answers: Record<string, unknown> = {}) => {
	const requests = serve({
		'GET /account/me': { username: 'admin', role: 'admin', pages: ['/'] },
		'GET /relay/list': { list: [mailgun] },
		'GET /relay/get_unbound_domains': [
			{ domain: 'shop.test', is_bound: true },
			{ domain: 'fair.test', is_bound: false },
		],
		...answers,
	})
	signIn()
	await openConsole('/smtp')
	return requests
}

const add = async (provider: string) => {
	await press('Add relay')
	await chooseEntry(provider)
}

afterEach(closeConsole)

describe('a new relay', () => {
	it('knows the server of its provider', async () => {
		const requests = await openRelays({ 'POST /relay/add': null })
		await add('SendGrid')
		// One that another relay uses is not free
		await pick('Sender domains', 'shop.test (used by another relay)')
		await pick('Sender domains', 'fair.test')
		await type('Password', 'secret')
		await press('Add relay')
		expect(sent(requests, 'POST /relay/add')).toEqual([
			{
				rtype: 'sendgrid',
				smtp_name: 'SendGrid',
				remark: 'SendGrid',
				sender_domains: ['fair.test'],
				relay_host: 'smtp.sendgrid.net',
				relay_port: 587,
				auth_user: 'apikey',
				auth_password: 'secret',
				active: 1,
				skip_tls_verify: 0,
				auth_method: '',
				helo_name: '',
			},
		])
		expect(sent(requests, 'GET /relay/list')).toHaveLength(2)
	})

	it('needs a server when it has no provider', async () => {
		const requests = await openRelays({ 'POST /relay/add': null })
		await add('Other SMTP server')
		await press('Add relay')
		expect(shown()).toContain('Enter a server')
		expect(sent(requests, 'POST /relay/add')).toEqual([])

		await type('Server', 'smtp.other.test')
		await type('Port', '465')
		await press('Advanced')
		await pick('Authentication', 'CRAM-MD5')
		await type('HELO name', 'mail.fair.test')
		await tick('Accept a server certificate')
		await press('Add relay')
		expect(sent(requests, 'POST /relay/add')[0]).toMatchObject({
			relay_host: 'smtp.other.test',
			relay_port: 465,
			auth_method: 'CRAM-MD5',
			helo_name: 'mail.fair.test',
			skip_tls_verify: 1,
		})
	})

	it('is tried out without being saved', async () => {
		const requests = await openRelays({
			'POST /relay/test_connection': refuse(400, 'The server refused the password'),
		})
		await add('Mailgun')
		await type('Username', 'me')
		await type('Password', 'wrong')
		await press('Test connection')
		expect(sent(requests, 'POST /relay/test_connection')).toEqual([
			{
				sender_domains: [],
				relay_host: 'smtp.mailgun.org',
				relay_port: 587,
				auth_user: 'me',
				auth_password: 'wrong',
				skip_tls_verify: 0,
			},
		])
		expect(shown()).toContain('The server refused the password')
		// What was typed is still there
		expect(written('Password')).toBe('wrong')
		expect(sent(requests, 'POST /relay/add')).toEqual([])
	})

	it('stays in the form when the server refuses it', async () => {
		await openRelays({ 'POST /relay/add': refuse(400, 'This relay exists already') })
		await add('Mailgun')
		await press('Add relay')
		expect(shown()).toContain('This relay exists already')
		expect(written('Server')).toBe('smtp.mailgun.org')
	})
})

describe('a relay', () => {
	it('is changed, and keeps the rest', async () => {
		const requests = await openRelays({ 'POST /relay/edit': null })
		await pressIn('Newsletters', 'Edit')
		// Its own domain can be chosen, and an empty password keeps the old one
		await pick('Sender domains', 'fair.test')
		await type('Name', 'All mail')
		await press('Save')
		expect(sent(requests, 'POST /relay/edit')).toEqual([
			{
				id: 3,
				rtype: 'mailgun',
				smtp_name: 'Mailgun',
				remark: 'All mail',
				sender_domains: ['shop.test', 'fair.test'],
				relay_host: 'smtp.mailgun.org',
				relay_port: 2525,
				auth_user: 'postmaster',
				auth_password: '',
				active: 1,
				skip_tls_verify: 1,
				// A login added later needs a method
				auth_method: '',
				helo_name: 'mail.shop.test',
			},
		])
	})

	it('leaves nothing behind in the form of the next one', async () => {
		const requests = await openRelays({ 'POST /relay/add': null })
		await pressIn('Newsletters', 'Edit')
		await press('Cancel')
		await add('Gmail')
		await press('Add relay')
		expect(sent(requests, 'POST /relay/add')[0]).toMatchObject({
			rtype: 'gmail',
			sender_domains: [],
			relay_port: 587,
			auth_user: '',
			skip_tls_verify: 0,
			helo_name: '',
		})
	})

	it('is switched off in the table', async () => {
		const requests = await openRelays({ 'POST /relay/edit': null })
		await tick('Active: Newsletters')
		expect(sent(requests, 'POST /relay/edit')).toEqual([{ id: 3, active: 0 }])
		expect(sent(requests, 'GET /relay/list')).toHaveLength(2)
	})

	it('says which SPF record to change', async () => {
		await openRelays()
		await press('Update SPF')
		expect(shown()).toContain('v=spf1 include:mailgun.org ~all')
		expect(shown()).not.toContain('fine.test')
	})

	it('is deleted after a question', async () => {
		const requests = await openRelays({ 'POST /relay/delete': null })
		expect(row('Newsletters').textContent).toContain('Connected')
		await pressIn('Newsletters', 'Delete')
		expect(shown()).toContain('Delete Newsletters?')
		expect(sent(requests, 'POST /relay/delete')).toEqual([])
		await press('Delete')
		expect(sent(requests, 'POST /relay/delete')).toEqual([{ id: 3 }])
	})
})
