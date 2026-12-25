import { afterEach, describe, expect, it } from 'vitest'
import {
	chooseEntry,
	closeConsole,
	openConsole,
	path,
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

const GB = 1024 ** 3

const record = (type: string, valid: boolean) => ({ type, host: 'shop.test', value: `${type} value`, valid })

const shop = {
	domain: 'shop.test',
	a_record: 'mail.shop.test',
	mailboxes: 50,
	mailbox_quota: 5 * GB,
	quota: 1.5 * GB,
	current_usage: GB,
	default: 0,
	email: 'all@shop.test',
	hasbrandinfo: 0,
	receives_mail: 1,
	urls: ['https://www.shop.test'],
	dns_records: {
		a: record('A', true),
		mx: record('MX', false),
		spf: record('TXT', true),
		dkim: { ...record('TXT', false), value: 'long key' },
		dkim_short: { ...record('TXT', true), value: 'short key' },
		dmarc: record('TXT', false),
		ptr: record('PTR', true),
	},
	cert_info: { endtime: 0, key_pem: '', cert_pem: '' },
	multi_ip_domains: { outbound_ip: '192.0.2.7', status: 'success' },
	black_check_result: { time: 0 },
}
const fair = {
	...shop,
	domain: 'fair.test',
	default: 1,
	receives_mail: 0,
	dns_records: { ...shop.dns_records, mx: undefined, dmarc: record('TXT', true) },
	multi_ip_domains: null,
}

const openDomains = async (answers: Record<string, unknown> = {}) => {
	const requests = serve({
		'GET /account/me': { username: 'admin', role: 'admin', pages: ['/'] },
		'GET /domains/list': { total: 2, list: [shop, fair] },
		'POST /askai/supplier/status': { is_configured: false },
		...answers,
	})
	signIn()
	await openConsole('/domain')
	return requests
}

afterEach(closeConsole)

describe('a new domain', () => {
	it('is added with its limits', async () => {
		const requests = await openDomains({ 'POST /domains/create': null })
		await press('Add domain')
		await press('Add domain')
		expect(shown()).toContain('Enter a domain')
		expect(sent(requests, 'POST /domains/create')).toEqual([])

		await type('Domain', 'new.test')
		await type('Storage for the domain', '1.5')
		await pick('Storage for the domain', 'TB')
		await type('Mailbox limit', '20')
		await press('Add domain')
		expect(sent(requests, 'POST /domains/create')).toEqual([
			{
				domain: 'new.test',
				hostname: '',
				quota: 1.5 * 1024 * GB,
				mailboxes: 20,
				email: '',
				outbound_ip: '',
				urls: ['https://new.test'],
				hasbrandinfo: 0,
				receives_mail: 1,
			},
		])
		expect(sent(requests, 'GET /domains/list')).toHaveLength(2)
	})

	it('can have another server for its mail, and an address of its own', async () => {
		const requests = await openDomains({
			'POST /domains/create': null,
			'POST /multi_ip_domain/test': refuse(400, 'This server does not have the address'),
		})
		await press('Add domain')
		await press('Catch-all and dedicated IP')
		await press('Test connection')
		expect(shown()).toContain('Enter a domain first')
		await type('Domain', 'new.test')
		await press('Test connection')
		expect(shown()).toContain('Enter a dedicated IP first')
		await type('Dedicated IP', '192.0.2.9')
		await press('Test connection')
		expect(sent(requests, 'POST /multi_ip_domain/test')).toEqual([
			{ domain: 'new.test', outbound_ip: '192.0.2.9' },
		])
		expect(shown()).toContain('This server does not have the address')

		await tick("Another server receives this domain's mail")
		await type('Catch-all address', 'all@new.test')
		await press('Add domain')
		expect(sent(requests, 'POST /domains/create')[0]).toMatchObject({
			outbound_ip: '192.0.2.9',
			email: 'all@new.test',
			receives_mail: 0,
		})
	})

	it('stays in the form when the server refuses it', async () => {
		await openDomains({ 'POST /domains/create': refuse(400, 'This domain exists already') })
		await press('Add domain')
		await type('Domain', 'shop.test')
		await press('Add domain')
		expect(shown()).toContain('This domain exists already')
		expect(written('Domain')).toBe('shop.test')
		// The next one starts afresh
		await press('Cancel')
		await press('Add domain')
		expect(written('Domain')).toBe('')
	})
})

describe('a domain', () => {
	it('tells how many DNS records are missing', async () => {
		await openDomains()
		// MX and DMARC; the short DKIM key counts
		expect(row('shop.test').textContent).toContain('2 missing')
		// One that only sends needs no MX record
		expect(row('fair.test').textContent).toContain('Verified')
	})

	it('shows its records and checks them again', async () => {
		const records = Object.fromEntries(
			Object.entries(shop.dns_records).map(([name, item]) => [name, { ...item, valid: true }])
		)
		const requests = await openDomains({ 'POST /domains/fresh_dns_records': records })
		await press('2 missing')
		expect(shown()).toContain('4 of 6 records verified')
		// The key it already uses
		expect(shown()).toContain('short key')
		await tick('2048-bit')
		expect(shown()).toContain('long key')
		await press('Check records')
		expect(sent(requests, 'POST /domains/fresh_dns_records')).toEqual([{ domain: 'shop.test' }])
		expect(shown()).toContain('6 of 6 records verified')
	})

	it('gets a certificate of its own', async () => {
		const later = Math.floor(Date.now() / 1000) + 30 * 86400 + 3600
		const requests = await openDomains({
			'POST /domains/set_ssl': null,
			'GET /domains/get_ssl': { endtime: later, issuer: 'Test CA', dns: ['mail.shop.test'] },
		})
		await pressIn('shop.test', 'Not set')
		await type('-----BEGIN PRIVATE KEY-----', 'the key')
		await press('Save certificate')
		// Both are needed
		expect(sent(requests, 'POST /domains/set_ssl')).toEqual([])
		await type('-----BEGIN CERTIFICATE-----', 'the certificate')
		await press('Save certificate')
		expect(sent(requests, 'POST /domains/set_ssl')).toEqual([
			{ domain: 'shop.test', key: 'the key', certificate: 'the certificate' },
		])
		expect(shown()).toContain('30 days left')
		expect(shown()).toContain('Test CA')
	})

	it('says why it got no free certificate', async () => {
		const requests = await openDomains({
			'POST /ssl/apply_cert': refuse(400, 'mail.shop.test does not point to this server'),
		})
		await pressIn('shop.test', 'Not set')
		await press('Get free certificate')
		expect(sent(requests, 'POST /ssl/apply_cert')).toEqual([{ domain: 'shop.test' }])
		expect(shown()).toContain('mail.shop.test does not point to this server')
		expect(sent(requests, 'GET /domains/get_ssl')).toEqual([])
	})

	it('becomes the default after a question', async () => {
		const requests = await openDomains({ 'POST /domains/set_default_domain': null })
		await pressIn('shop.test', 'More')
		await chooseEntry('Make default')
		expect(shown()).toContain('Make shop.test the default?')
		expect(sent(requests, 'POST /domains/set_default_domain')).toEqual([])
		await press('Confirm')
		expect(sent(requests, 'POST /domains/set_default_domain')).toEqual([{ domain: 'shop.test' }])
	})

	it('is deleted after a question', async () => {
		const requests = await openDomains({ 'POST /domains/delete': refuse(400, 'It has mailboxes') })
		await pressIn('shop.test', 'More')
		await chooseEntry('Delete')
		expect(shown()).toContain('Delete shop.test?')
		expect(sent(requests, 'POST /domains/delete')).toEqual([])
		await press('Delete')
		expect(sent(requests, 'POST /domains/delete')).toEqual([{ domain: 'shop.test' }])
		expect(shown()).toContain('It has mailboxes')
	})
})

describe('the settings of a domain', () => {
	const answers = { 'POST /askai/project/get_project_status': { create_status: false, status: false } }

	it('are saved as they were, except for what was changed', async () => {
		const requests = await openDomains({ ...answers, 'POST /domains/update': null })
		await press('shop.test')
		expect(path()).toBe('/domain/edit-domain/shop.test')
		expect(written('Mail server name')).toBe('mail.shop.test')
		await type('Mailbox limit', '60')
		await press('Save changes')
		expect(sent(requests, 'POST /domains/update')).toEqual([
			{
				domain: 'shop.test',
				hostname: 'mail.shop.test',
				quota: 1.5 * GB,
				mailboxes: 60,
				email: 'all@shop.test',
				urls: ['https://www.shop.test'],
				outbound_ip: '192.0.2.7',
				receives_mail: 1,
			},
		])
	})

	it('need limits above 0', async () => {
		const requests = await openDomains({ ...answers, 'POST /domains/update': null })
		await press('shop.test')
		await type('Storage for the domain', '0')
		await press('Save changes')
		expect(shown()).toContain('must be more than 0')
		expect(sent(requests, 'POST /domains/update')).toEqual([])
	})

	it('cannot be saved for a domain that is not there', async () => {
		const requests = await openDomains(answers)
		await openConsole('/domain/edit-domain/test')
		// The search finds longer names too
		expect(shown()).toContain('The domain test does not exist')
		await press('Save changes')
		expect(sent(requests, 'POST /domains/update')).toEqual([])
	})
})
