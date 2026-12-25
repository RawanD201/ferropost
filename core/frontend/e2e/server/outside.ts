/**
 * What is around the core, on this computer: DNS, the way mail takes, Cloudflare, Rspamd's
 * own page, and another system that a webhook tells what happened.
 */
import { createSocket } from 'node:dgram'
import { appendFileSync } from 'node:fs'
import { createServer, type IncomingMessage } from 'node:http'
import { createServer as createTcpServer, type AddressInfo, type Socket } from 'node:net'
import { CLOUDFLARE_TOKEN, SERVER_IP } from './addresses.ts'

// ---- DNS ---------------------------------------------------------------------

type DnsRecord = [type: 'A' | 'MX' | 'TXT' | 'PTR', value: string]

/** northwind.test is set up; harbour-coffee.test still has everything before it. */
const ZONE: Record<string, DnsRecord[]> = {
	'northwind.test': [
		['MX', 'mail.northwind.test'],
		['TXT', `v=spf1 ip4:${SERVER_IP} -all`],
	],
	'mail.northwind.test': [['A', SERVER_IP]],
	'_dmarc.northwind.test': [['TXT', 'v=DMARC1; p=quarantine']],
	[`${SERVER_IP.split('.').reverse().join('.')}.in-addr.arpa`]: [['PTR', 'mail.northwind.test']],
	'harbour-coffee.test': [['MX', 'mx.old-host.test']],
	// Where the readers have their mail
	'readers.test': [['MX', 'mx.readers.test']],
	'mx.readers.test': [['A', '203.0.113.4']],
}
const TYPES = { A: 1, PTR: 12, MX: 15, TXT: 16 }

const nameOf = (name: string) =>
	Buffer.concat([
		...name.split('.').map(label => Buffer.concat([Buffer.of(label.length), Buffer.from(label)])),
		Buffer.of(0),
	])

const dataOf = ([type, value]: DnsRecord) => {
	if (type === 'A') return Buffer.from(value.split('.').map(Number))
	if (type === 'TXT') return Buffer.concat([Buffer.of(value.length), Buffer.from(value)])
	return type === 'MX' ? Buffer.concat([Buffer.of(0, 10), nameOf(value)]) : nameOf(value)
}

const answerDns = (query: Buffer) => {
	const labels: string[] = []
	let at = 12
	for (; query[at]; at += query[at] + 1)
		labels.push(query.toString('latin1', at + 1, at + 1 + query[at]))
	const question = query.subarray(12, at + 5)
	const type = query.readUInt16BE(at + 1)
	const known = ZONE[labels.join('.').toLowerCase()]
	const records = (known ?? []).filter(record => TYPES[record[0]] === type)
	const head = Buffer.alloc(12)
	query.copy(head, 0, 0, 2)
	// An answer with authority; code 3: there is no such name
	head.writeUInt16BE(0x8580 | (known ? 0 : 3), 2)
	head.writeUInt16BE(1, 4)
	head.writeUInt16BE(records.length, 6)
	const answers = records.map(record => {
		const data = dataOf(record)
		const fixed = Buffer.alloc(12)
		// The name is the one asked for
		fixed.writeUInt16BE(0xc00c, 0)
		fixed.writeUInt16BE(type, 2)
		fixed.writeUInt16BE(1, 4)
		fixed.writeUInt32BE(60, 6)
		fixed.writeUInt16BE(data.length, 10)
		return Buffer.concat([fixed, data])
	})
	return Buffer.concat([head, question, ...answers])
}

const startDns = async () => {
	const socket = createSocket('udp4')
	socket.on('message', (query, from) => socket.send(answerDns(query), from.port, from.address))
	await new Promise<void>(done => socket.bind(0, '127.0.0.1', done))
	return `127.0.0.1:${socket.address().port}`
}

// ---- mail --------------------------------------------------------------------

export interface Mail {
	from: string
	to: string[]
	text: string
}

const mails: Mail[] = []

/** Postfix' name for a mail in its log */
const queueId = () => `4E2E${mails.length.toString(16).toUpperCase().padStart(6, '0')}`

/** Writes what Postfix would. Nobody has a mailbox whose name starts with "gone". */
const log = (file: string, mail: Mail, id: string) => {
	const time = new Date()
		.toUTCString()
		.replace(/^\w+, 0?(\d+) (\w+) \d+ ([\d:]+) GMT$/, (_, day, month, clock) =>
			[month, day.padStart(2, ' '), clock].join(' ')
		)
	const line = (program: string, text: string) =>
		`${time} mail postfix/${program}[7]: ${id}: ${text}\n`
	const messageId = /^message-id:\s*(<[^>]+>)/im.exec(mail.text)?.[1] ?? '<>'
	const deliveries = mail.to.map(to => {
		const [dsn, status] = to.startsWith('gone')
			? ['5.1.1', 'bounced (host mx.readers.test[203.0.113.4] said: 550 5.1.1 No such user)']
			: ['2.0.0', 'sent (250 2.0.0 OK)']
		return line(
			'smtp',
			`to=<${to}>, relay=mx.readers.test[203.0.113.4]:25, delay=0.4, delays=0.1/0/0.1/0.2, dsn=${dsn}, status=${status}`
		)
	})
	appendFileSync(
		file,
		[
			line('cleanup', `message-id=${messageId}`),
			line(
				'qmgr',
				`from=<${mail.from}>, size=${mail.text.length}, nrcpt=${mail.to.length} (queue active)`
			),
			...deliveries,
			line('qmgr', 'removed'),
		].join('')
	)
}

const address = (command: string) => /<([^>]*)>/.exec(command)?.[1] ?? ''

const talkSmtp = (socket: Socket, logFile: string) => {
	const say = (line: string) => socket.write(`${line}\r\n`)
	let mail: Mail = { from: '', to: [], text: '' }
	let received = ''
	let inText = false
	const obey = (command: string) => {
		const verb = command.slice(0, 4).toUpperCase()
		if (verb === 'EHLO') return say('250-mail.test\r\n250-AUTH PLAIN LOGIN\r\n250 8BITMIME')
		if (verb === 'AUTH') return say('235 2.7.0 Signed in')
		if (verb === 'MAIL') mail = { from: address(command), to: [], text: '' }
		if (verb === 'RCPT') mail.to.push(address(command))
		if (verb === 'DATA') {
			inText = true
			return say('354 Go on')
		}
		if (verb === 'QUIT') return socket.end('221 2.0.0 Bye\r\n')
		say('250 2.0.0 OK')
	}
	socket.on('error', () => {})
	socket.on('data', data => {
		received += data.toString('latin1')
		for (;;) {
			const end = received.indexOf(inText ? '\r\n.\r\n' : '\r\n')
			if (end < 0) return
			const part = received.slice(0, end)
			received = received.slice(end + (inText ? 5 : 2))
			if (inText) {
				inText = false
				mail.text = part.replaceAll('\r\n..', '\r\n.')
				mails.push(mail)
				say(`250 2.0.0 Ok: queued as ${queueId()}`)
				log(logFile, mail, queueId())
			} else obey(part)
		}
	})
	say('220 mail.test ESMTP')
}

const startSmtp = async (logFile: string) => {
	const server = createTcpServer(socket => talkSmtp(socket, logFile))
	await new Promise<void>(done => server.listen(0, '127.0.0.1', done))
	return (server.address() as AddressInfo).port
}

// ---- Cloudflare --------------------------------------------------------------

interface ZoneRecord {
	id: string
	type: string
	name: string
	content?: string
	proxied?: boolean
}

/** Before Ferropost: behind Cloudflare's proxy, and with mail elsewhere */
const cloudflare: ZoneRecord[] = [
	{ id: 'a', type: 'A', name: 'mail.fieldnotes.test', content: '192.0.2.9', proxied: true },
	{ id: 'm', type: 'MX', name: 'fieldnotes.test', content: 'mx.old-host.test' },
	{
		id: 's',
		type: 'TXT',
		name: 'fieldnotes.test',
		content: '"v=spf1 include:_spf.old-host.test ~all"',
	},
]

const askCloudflare = (request: IncomingMessage, url: URL, body: string): [number, unknown] => {
	const refuse = (status: number, message: string): [number, unknown] => [
		status,
		{ success: false, errors: [{ code: 1, message }], result: null },
	]
	const give = (result: unknown): [number, unknown] => [200, { success: true, errors: [], result }]
	if (request.headers.authorization !== `Bearer ${CLOUDFLARE_TOKEN}`)
		return refuse(403, 'Invalid access token')
	const name = url.searchParams.get('name')
	if (url.pathname === '/cloudflare/zones') {
		const mine = !name || name === 'fieldnotes.test'
		return give(
			mine ? [{ id: 'z', name: 'fieldnotes.test', status: 'active', name_servers: [] }] : []
		)
	}
	if (request.method === 'GET')
		return give(cloudflare.filter(record => !name || record.name === name))
	const change = JSON.parse(body || '{}')
	if (request.method === 'POST') {
		if (change.name.startsWith('_dmarc')) return refuse(400, 'Record quota exceeded.')
		cloudflare.push({ ...change, id: `n${cloudflare.length}` })
		return give(cloudflare.at(-1))
	}
	const record = cloudflare.find(one => one.id === url.pathname.split('/').at(-1))
	return record ? give(Object.assign(record, change)) : refuse(404, 'No such record')
}

const RSPAMD = '<!doctype html><title>Rspamd</title><h1>Rspamd of the browser tests</h1>'

// ---- the other system --------------------------------------------------------

export interface WebhookCall {
	path: string
	signature: string
	body: string
}

const calls: WebhookCall[] = []

const startHttp = async (port: number, isReady: () => boolean) => {
	const server = createServer(async (request, response) => {
		const url = new URL(request.url ?? '/', 'http://outside')
		let body = ''
		for await (const part of request) body += part
		const answer = (status: number, value: unknown = null) =>
			response.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify(value))
		if (url.pathname === '/ready') return answer(isReady() ? 200 : 503)
		if (url.pathname === '/mails') return answer(200, mails)
		if (url.pathname === '/calls') return answer(200, calls)
		if (url.pathname.startsWith('/cloudflare/')) return answer(...askCloudflare(request, url, body))
		if (url.pathname.startsWith('/hook/')) {
			calls.push({
				path: url.pathname,
				signature: `${request.headers['x-ferropost-signature'] ?? ''}`,
				body,
			})
			return answer(url.pathname.endsWith('/broken') ? 500 : 200)
		}
		if (url.pathname === '/')
			return response.writeHead(200, { 'content-type': 'text/html' }).end(RSPAMD)
		answer(404)
	})
	await new Promise<void>((done, failed) =>
		server.once('error', failed).listen(port, '127.0.0.1', done)
	)
}

export const startOutside = async (options: {
	port: number
	mailLog: string
	isReady: () => boolean
}) => {
	await startHttp(options.port, options.isReady)
	return { dns: await startDns(), smtpPort: await startSmtp(options.mailLog) }
}
