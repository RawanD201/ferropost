/** Fills a new server with invented data: domains, mailboxes and their mail, sample-data.sql, and a series. */
import { mkdirSync, writeFileSync } from 'node:fs'
import { request } from 'node:https'
import { dirname, join } from 'node:path'
import { ADMIN, CONSOLE } from './addresses.ts'

/** Asks the core; its certificate is one it made itself. */
export const ask = (path: string, body?: unknown, token?: string) =>
	new Promise<any>((done, failed) => {
		const options = {
			method: body ? 'POST' : 'GET',
			rejectUnauthorized: false,
			headers: {
				'content-type': 'application/json',
				...(token && { authorization: `Bearer ${token}` }),
			},
		}
		request(`${CONSOLE}/api/${path}`, options, async response => {
			let text = ''
			for await (const part of response) text += part
			const answer = JSON.parse(text)
			if (answer.success) done(answer.data)
			else failed(new Error(`${path}: ${answer.msg}`))
		})
			.on('error', failed)
			.end(body && JSON.stringify(body))
	})

const RECEIVED = [
	{
		file: 'northwind.test/hello/new/1766000300.invoice',
		mail: [
			'From: Maya Lindqvist <maya@paper-mill.test>',
			'To: hello@northwind.test',
			'Subject: Invoice 1042',
			'Date: Wed, 17 Dec 2025 19:38:20 +0000',
			'MIME-Version: 1.0',
			'Content-Type: multipart/mixed; boundary=part',
			'',
			'--part',
			'Content-Type: text/html; charset=utf-8',
			'',
			'<p>Hello, the invoice is attached.</p><img src="https://paper-mill.test/seen.png">',
			"<script>document.body.textContent = 'a script ran'</script>",
			'--part',
			'Content-Type: application/pdf',
			"Content-Disposition: attachment; filename*=utf-8''Invoice%20M%C3%A4rz.pdf",
			'Content-Transfer-Encoding: base64',
			'',
			'JVBERg==',
			'--part--',
		],
	},
	{
		file: 'northwind.test/billing/cur/1766000200.question:2,S',
		mail: [
			'From: Tom <tom@readers.test>',
			'To: billing@northwind.test',
			'Subject: A question',
			'',
			'When does it ship?',
		],
	},
	{
		file: 'northwind.test/hello/.Junk/cur/1766000100.prize:2,',
		mail: [
			'From: win@prizes.test',
			'To: hello@northwind.test',
			'Subject: You have won',
			'',
			'Click here.',
		],
	},
]

export const fill = async (vmail: string, runSql: (file: string) => void) => {
	const { token } = await ask('login', ADMIN)
	for (const domain of ['northwind.test', 'harbour-coffee.test', 'fieldnotes.test']) {
		await ask('domains/create', { domain, hostname: `mail.${domain}` }, token)
	}
	for (const address of ['hello', 'billing', 'news'].flatMap(name => [
		`${name}@northwind.test`,
		`${name}@harbour-coffee.test`,
	])) {
		const [local_part, domain] = address.split('@')
		const mailbox = {
			domain,
			local_part,
			full_name: '',
			password: 'Mailbox-pass-1',
			quota: 2 ** 30,
			active: 1,
			isAdmin: 0,
		}
		await ask('mailbox/create', mailbox, token)
	}
	for (const { file, mail } of RECEIVED) {
		mkdirSync(dirname(join(vmail, file)), { recursive: true })
		writeFileSync(join(vmail, file), mail.join('\r\n'))
	}
	runSql(join(import.meta.dirname, 'sample-data.sql'))

	const groups = await ask('contact/group/all', undefined, token)
	const templates = await ask('email_template/all', undefined, token)
	const template_id = templates.find((template: any) => template.temp_name === 'Welcome').id
	await ask(
		'automation/save',
		{
			name: 'Welcome new readers',
			group_id: groups.list.find((group: any) => group.name === 'Newsletter').id,
			addresser: 'news@northwind.test',
			full_name: 'Northwind',
			steps: [
				{ template_id, subject: 'Good to have you', wait_minutes: 0 },
				{ template_id, subject: 'Three things to try', wait_minutes: 3 * 24 * 60 },
			],
		},
		token
	)
}
