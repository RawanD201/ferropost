/**
 * Playwright's `test` for the console: signed in as the administrator, and with an eye on
 * everything a page does. A script error, a refused request, a request to somewhere else or
 * something the content policy stops makes the test fail, also when the page looks right.
 */
import {
	test as base,
	expect,
	type APIRequest,
	type APIRequestContext,
	type BrowserContext,
	type Locator,
	type Page,
} from '@playwright/test'
import { ADMIN, CONSOLE, MAIL_HOST, OUTSIDE } from './server/addresses.ts'
import type { Mail, WebhookCall } from './server/outside.ts'
import { ask } from './server/sample-data.ts'

export { expect }

export interface Account {
	username: string
	password: string
}

interface Session {
	cookies: Awaited<ReturnType<APIRequestContext['storageState']>>['cookies']
	token: string
	ttl: number
}

interface Fixtures {
	/** Who the page is signed in as; `null` for nobody */
	account: Account | null
	/** What the test means to go wrong: part of the address or of the message */
	expected: RegExp[]
	/** Asks the core as the administrator, to prepare something without the console */
	api: (path: string, body?: unknown) => Promise<any>
	watched: void
}

const signInByApi = async (
	playwright: { request: APIRequest },
	account: Account
): Promise<Session> => {
	const request = await playwright.request.newContext({ baseURL: CONSOLE, ignoreHTTPSErrors: true })
	const { data } = await (await request.post('/api/login', { data: account })).json()
	// The one that lets the console show Rspamd's page
	const { cookies } = await request.storageState()
	await request.dispose()
	return { ...data, cookies }
}

/** The server by its address, and by the name in its mails */
const OWN = [`${CONSOLE}/`, `${CONSOLE.replace('127.0.0.1', MAIL_HOST)}/`]

const watch = (context: BrowserContext) => {
	const seen: Promise<string | false>[] = []
	const note = (what: string | false) => seen.push(Promise.resolve(what))
	// Without a stack it is no error: a form rejects what is missing in it, a page what the server
	// refused. And a page that is left takes back what it still asked.
	context.on('weberror', error => {
		const { stack = '' } = error.error()
		note(!!stack && !stack.startsWith('CanceledError') && `script error: ${stack}`)
	})
	// The content policy reports here, too. A refused request is told below, with its message;
	// a script in a mail that is shown must not run, and the browser says that it did not.
	const usual = /^(Failed to load resource|Blocked script execution in 'about:srcdoc')/
	context.on('console', message =>
		note(message.type() === 'error' && !usual.test(message.text()) && `console: ${message.text()}`)
	)
	context.on('request', request =>
		note(
			!OWN.some(own => request.url().startsWith(own)) &&
				!/^(data|blob|about):/.test(request.url()) &&
				`asks ${request.url()}`
		)
	)
	context.on('response', response => {
		const about = `${response.request().method()} ${response.url().replace(CONSOLE, '')}`
		if (response.status() >= 400) note(`${about}: ${response.status()}`)
		else if (response.headers()['content-type']?.includes('json')) {
			// Without a body when the page was left meanwhile
			const answer = response.json().catch(() => null)
			seen.push(answer.then(value => value?.success === false && `${about}: ${value.msg}`))
		}
	})
	return seen
}

export const test = base.extend<Fixtures, { administrator: Session }>({
	administrator: [
		async ({ playwright }, use) => use(await signInByApi(playwright, ADMIN)),
		{ scope: 'worker' },
	],

	account: [ADMIN, { option: true }],

	expected: async ({}, use) => use([]),

	api: async ({ administrator }, use) => use((path, body) => ask(path, body, administrator.token)),

	storageState: async ({ account, administrator, playwright }, use) => {
		if (!account) return use({ cookies: [], origins: [] })
		const session = account === ADMIN ? administrator : await signInByApi(playwright, account)
		const { cookies, ...login } = session
		const value = JSON.stringify({ login: { ...login, expire: Date.now() + login.ttl * 1000 } })
		await use({
			cookies,
			origins: [{ origin: CONSOLE, localStorage: [{ name: 'UserStore', value }] }],
		})
	},

	watched: [
		async ({ context, expected }, use) => {
			const seen = watch(context)
			await use()
			const wrong = (await Promise.all(seen)).filter(
				what => what && !expected.some(one => one.test(what))
			)
			expect(wrong, 'what went wrong in the page').toEqual([])
		},
		{ auto: true },
	],
})

/**
 * The headers of a visitor from another address. After a wrong password the core asks
 * everybody from there for a verification code.
 */
export const visitor = (address: string) => ({ 'x-forwarded-for': address })

/** A name no other test uses, and no earlier run */
export const own = (name: string) => `${name} ${Math.random().toString(36).slice(2, 7)}`

/** A field of a form by its label */
export const field = (within: Page | Locator, label: string) => {
	const page = 'page' in within ? within.page() : within
	return within
		.locator('.n-form-item')
		.filter({ has: page.locator('.n-form-item-label').getByText(label, { exact: true }) })
}

/** Opens a list and chooses what holds `option`; the first entry without one */
export const choose = async (list: Locator, option?: string) => {
	const menu = list.page().locator('.n-base-select-menu:visible')
	await list.locator('.n-base-selection').first().click()
	const entries = menu.locator('.n-base-select-option')
	// Of a long list only the part in sight is drawn, so look for it where that is possible
	const search = list.locator('.n-base-selection').first().locator('input:not([readonly])')
	if (option && (await search.count())) await search.fill(option)
	await (option ? entries.filter({ hasText: option }) : entries).first().click()
	// A list of several stays open
	if (await list.locator('.n-base-selection-tags').count())
		await list.page().keyboard.press('Escape')
	await expect(menu).toHaveCount(0)
}

/** A table's row by something it says */
export const row = (page: Page, text: string) =>
	page.locator('.n-data-table-tbody tr').filter({ hasText: text })

export const signIn = async (page: Page, { username, password }: Account) => {
	await page.goto('/login')
	await page.locator('input').first().fill(username)
	await page.locator('input[type=password]').fill(password)
	await page.getByRole('button', { name: 'Sign in' }).click()
}

const fromOutside = async <T>(path: string): Promise<T> =>
	(await fetch(`${OUTSIDE}/${path}`)).json()

/** The mails to an address that left the server, their text readable */
export const mailsTo = async (address: string) =>
	(await fromOutside<Mail[]>('mails'))
		.filter(mail => mail.to.includes(address))
		.map(mail => mail.text.replaceAll('=\r\n', '').replaceAll('=3D', '='))

/** What a webhook told the address `/hook/<name>` */
export const callsTo = async (name: string) =>
	(await fromOutside<WebhookCall[]>('calls')).filter(call => call.path === `/hook/${name}`)
