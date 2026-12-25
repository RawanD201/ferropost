import { afterEach, describe, expect, it } from 'vitest'
import {
	attach,
	closeConsole,
	openConsole,
	path,
	pick,
	press,
	refuse,
	sent,
	serve,
	shown,
	signIn,
	tick,
	type,
	written,
} from '@/test/console'

const mailbox = (username: string, full_name: string, active = 1) => ({
	username,
	full_name,
	active,
	domain: username.split('@')[1],
})

const everything = {
	'GET /account/me': { username: 'writer', role: 'marketing', pages: ['/'] },
	'GET /batch_mail/task/list': { total: 0, list: [] },
	'GET /domains/all': [
		{ domain: 'empty.test', default: 0 },
		{ domain: 'new.test', default: 0 },
		{ domain: 'shop.test', default: 1 },
		{ domain: 'other.test', default: 0 },
	],
	'GET /mailbox/list': {
		total: 4,
		list: [
			mailbox('abuse@new.test', 'abuse'),
			mailbox('info@other.test', 'Other'),
			mailbox('abuse@shop.test', 'abuse'),
			mailbox('admin@shop.test', 'admin'),
			mailbox('news@shop.test', 'The Shop'),
			mailbox('sales@shop.test', 'Sales'),
			mailbox('old@shop.test', 'Old', 0),
		],
	},
	'GET /email_template/all': [
		{ id: 4, temp_name: 'Winter', html_content: '<p>Snow</p>' },
		{ id: 5, temp_name: 'Spring', html_content: '<p>Flowers</p>' },
	],
	'GET /contact/group/all': {
		list: [
			{ id: 1, name: 'Customers' },
			{ id: 2, name: 'Leads' },
		],
	},
	'POST /contact/group/tag_contact_count': { total: 1200 },
	'GET /tags/all': {
		list: [
			{ id: 11, group_id: 1, name: 'vip' },
			{ id: 21, group_id: 2, name: 'fair' },
		],
	},
	'POST /batch_mail/task/create': { id: 9 },
	'POST /batch_mail/task/update': null,
}

const openForm = async (answers: Record<string, unknown> = {}, query = '') => {
	const requests = serve({ ...everything, ...answers })
	signIn()
	await openConsole(`/market/task/edit${query}`)
	return requests
}

const created = (requests: Parameters<typeof sent>[0]) =>
	sent(requests, 'POST /batch_mail/task/create')

const fillIn = async () => {
	await type('Subject', 'Sale')
	await pick('Contact group', 'Customers')
}

const file = (name: string, bytes: number) => new File(['x'.repeat(bytes)], name)

afterEach(closeConsole)

describe('a new campaign', () => {
	it('starts with the mailbox of the main domain and the first template', async () => {
		const requests = await openForm()
		await fillIn()
		const before = Math.floor(Date.now() / 1000)
		await press('Send campaign')
		const [campaign] = created(requests)
		expect(campaign).toEqual({
			addresser: 'news@shop.test',
			full_name: 'The Shop',
			reply_to: '',
			more_senders: [],
			subject: 'Sale',
			template_id: 4,
			attachments: [],
			group_id: 1,
			tag_ids: [],
			tag_logic: 'OR',
			start_time: campaign.start_time,
			threads: 0,
			emails_per_hour: 0,
			remark: '',
			unsubscribe: 1,
			track_open: 1,
			track_click: 1,
			warmup: 0,
			is_record: 1,
		})
		expect(campaign.start_time).toBeGreaterThanOrEqual(before)
		expect(campaign.start_time).toBeLessThanOrEqual(Date.now() / 1000)
		expect(path()).toBe('/market/task')
	})

	it('says what is missing and sends nothing', async () => {
		const requests = await openForm({ 'GET /email_template/all': [] })
		await type('Sender name', '')
		await type('Replies go to', 'nobody')
		await press('Send campaign')
		expect(shown()).toContain('Enter a sender name')
		expect(shown()).toContain('Enter a valid address')
		expect(shown()).toContain('Enter a subject')
		expect(shown()).toContain('Choose a template')
		expect(shown()).toContain('Choose a contact group')
		expect(created(requests)).toEqual([])
		expect(path()).toBe('/market/task/edit')
	})

	it('stays open when the server refuses it', async () => {
		await openForm({ 'POST /batch_mail/task/create': refuse(400, 'The group has no contacts') })
		await fillIn()
		await press('Send campaign')
		expect(shown()).toContain('The group has no contacts')
		expect(path()).toBe('/market/task/edit')
	})

	it('waits for its time', async () => {
		const requests = await openForm()
		await fillIn()
		await tick('At a set time')
		await press('Schedule campaign')
		expect(shown()).toContain('Choose a date and time')
		expect(created(requests)).toEqual([])

		await type('Send time', '2040-05-06 07:08:09')
		await press('Schedule campaign')
		expect(created(requests)[0].start_time).toBe(new Date(2040, 4, 6, 7, 8, 9).getTime() / 1000)
	})

	it('forgets the time when it is sent now after all', async () => {
		const requests = await openForm()
		await fillIn()
		await tick('At a set time')
		await type('Send time', '2040-05-06 07:08:09')
		await tick('Now', 'Send time')
		await press('Send campaign')
		expect(created(requests)[0].start_time).toBeLessThanOrEqual(Date.now() / 1000)
	})

	it('goes out from several mailboxes in turn', async () => {
		const requests = await openForm()
		await fillIn()
		// One that is switched off cannot send
		await expect(pick('More senders', 'old@shop.test')).rejects.toThrow('No "old@shop.test"')
		await pick('More senders', 'sales@shop.test')
		await pick('More senders', 'info@other.test')
		expect(shown()).toContain('3 mailboxes share the mail evenly')
		// The first sender does not count twice
		await pick('From', 'sales@shop.test', 1)
		await press('Send campaign')
		expect(created(requests)[0]).toMatchObject({
			addresser: 'sales@shop.test',
			full_name: 'Sales',
			more_senders: ['info@other.test'],
		})
	})

	it('takes the first mailbox of another domain', async () => {
		const requests = await openForm()
		await fillIn()
		await pick('From', 'other.test')
		await press('Send campaign')
		expect(created(requests)[0]).toMatchObject({ addresser: 'info@other.test', full_name: 'Other' })
	})

	it('comes from a technical mailbox only when the domain has no other', async () => {
		const requests = await openForm()
		await fillIn()
		await pick('From', 'new.test')
		await press('Send campaign')
		expect(created(requests)[0]).toMatchObject({ addresser: 'abuse@new.test' })
	})

	it('keeps to the speed that was chosen', async () => {
		const requests = await openForm()
		await fillIn()
		await tick('Custom', 'Sending speed (threads)')
		await type('Sending speed (threads)', '8')
		await tick('Emails per hour', 'Hourly limit')
		// 1200 contacts at the suggested 500 an hour, then at 100
		expect(shown()).toMatch(/2\.4 hours/)
		await type('Hourly limit', '100')
		expect(shown()).toMatch(/12(\.0)? hours/)
		await press('Send campaign')
		expect(created(requests)[0]).toMatchObject({ threads: 8, emails_per_hour: 100 })
	})

	it('goes only to contacts with the tags', async () => {
		const requests = await openForm({
			'POST /contact/group/tag_contact_count': (question: { tag_ids: number[] }) => ({
				total: question.tag_ids.length ? 7 : 1200,
			}),
		})
		await fillIn()
		expect(shown()).toContain('1200')
		// Those of another group are not offered
		await expect(pick('Only contacts with these tags', 'fair', 1)).rejects.toThrow('No "fair"')
		await pick('Only contacts with these tags', 'vip', 1)
		expect(shown()).not.toContain('1200')
		await press('Send campaign')
		expect(created(requests)[0]).toMatchObject({ group_id: 1, tag_ids: [11], tag_logic: 'OR' })
	})

	it('forgets the tags when the group changes', async () => {
		const requests = await openForm()
		await fillIn()
		await pick('Only contacts with these tags', 'vip', 1)
		await pick('Contact group', 'Leads')
		await press('Send campaign')
		expect(created(requests)[0]).toMatchObject({ group_id: 2, tag_ids: [] })
	})

	it('carries files', async () => {
		const requests = await openForm()
		await fillIn()
		await attach([new File(['Hello'], 'a.txt'), new File(['Bye'], 'b.txt')])
		// 8 bytes for each of 1200 contacts
		expect(shown()).toMatch(/9\.38 KB to send over all contacts/)
		await press('Remove a.txt')
		await press('Send campaign')
		expect(created(requests)[0].attachments).toEqual([{ filename: 'b.txt', content: btoa('Bye') }])
	})

	it('takes no more files than the server does', async () => {
		const requests = await openForm()
		await fillIn()
		await attach([file('empty.txt', 0)])
		expect(shown()).toContain('One of the files is empty')
		await attach([file('large.bin', 5 * 1024 * 1024 + 1)])
		expect(shown()).toContain('The files are larger than 5 MB together')
		await attach(Array.from({ length: 11 }, (_, i) => file(`${i}.txt`, 1)))
		expect(shown()).toContain('At most 10 files')
		await press('Send campaign')
		expect(created(requests)[0].attachments).toEqual([])
	})

	it('switches its options', async () => {
		const requests = await openForm()
		await fillIn()
		for (const option of ['Unsubscribe link', 'Track opens', 'Track clicks', 'IP warmup'])
			await tick(option)
		await press('Send campaign')
		expect(created(requests)[0]).toMatchObject({
			unsubscribe: 0,
			track_open: 0,
			track_click: 0,
			warmup: 1,
		})
	})

	it('is tried out first', async () => {
		const requests = await openForm({ 'POST /batch_mail/task/send_test': null })
		await press('Send test mail')
		expect(shown()).toContain('Enter an address for the test mail')
		await type('Address for a test mail', 'me@home.test')
		await press('Send test mail')
		expect(shown()).toContain('Enter a subject')
		await type('Subject', 'Sale')
		await type('Replies go to', ' desk@shop.test ')
		await pick('Template', 'Spring')
		await press('Send test mail')
		expect(sent(requests, 'POST /batch_mail/task/send_test')).toEqual([
			{
				addresser: 'news@shop.test',
				subject: 'Sale',
				recipient: 'me@home.test',
				template_id: 5,
				reply_to: 'desk@shop.test',
				attachments: [],
			},
		])
	})

	it('asks before it is thrown away', async () => {
		await openForm()
		await type('Subject', 'Sale')
		await press('Cancel')
		expect(shown()).toContain('Your changes are lost')
		expect(path()).toBe('/market/task/edit')
		await press('Discard')
		expect(path()).toBe('/market/task')
	})

	it('is left without a question while it is empty', async () => {
		await openForm()
		await press('Cancel')
		expect(path()).toBe('/market/task')
	})
})

const inAnHour = Math.floor(Date.now() / 1000) + 3600

const campaign = {
	id: 7,
	addresser: 'info@other.test',
	full_name: 'Fair',
	reply_to: 'desk@shop.test',
	more_senders: ['news@shop.test'],
	subject: 'Come and see',
	template_id: 5,
	attachments: [{ id: 'f1', filename: 'map.pdf', size: 2048 }],
	group_id: 2,
	tag_ids: [21],
	tag_logic: 'NOT',
	start_time: inAnHour,
	threads: 3,
	emails_per_hour: 250,
	remark: 'For May',
	unsubscribe: 0,
	track_open: 0,
	track_click: 1,
	warmup: 1,
	is_record: 1,
}

/** What the form sends of it when nothing is changed */
const { id: task_id, ...values } = { ...campaign, attachments: [{ id: 'f1' }] }

describe('a planned campaign', () => {
	const answers = { 'GET /batch_mail/task/find': campaign }

	it('is saved as it was, except for what was changed', async () => {
		const requests = await openForm(answers, '?task_id=7&type=edit')
		expect(shown()).toContain('Edit campaign')
		expect(written('Hourly limit')).toBe('250')
		await type('Subject', 'Come and see us')
		await press('Save')
		expect(sent(requests, 'POST /batch_mail/task/update')).toEqual([
			{ ...values, task_id, subject: 'Come and see us' },
		])
		expect(created(requests)).toEqual([])
		expect(path()).toBe('/market/task')
	})

	it('keeps its contacts', async () => {
		await openForm(answers, '?task_id=7&type=edit')
		await expect(pick('Contact group', 'Customers')).rejects.toThrow('No "Customers"')
	})

	it('is copied without its time', async () => {
		const requests = await openForm(answers, '?task_id=7')
		expect(shown()).toContain('New campaign')
		await press('Send campaign')
		const [copy] = created(requests)
		expect(copy).toEqual({ ...values, start_time: copy.start_time })
		expect(copy.start_time).toBeLessThan(inAnHour)
	})
})
