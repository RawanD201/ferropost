/**
 * Opens the real console in a test: router, stores, texts and requests are the
 * ones people use. Only the server is a stand-in, with the answers a test gives.
 */
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils'
import { vi } from 'vitest'
import App from '@/App.vue'
import { instance } from '@/api'
import { setAppContext } from '@/config/appContext'
import i18n from '@/i18n'
import router from '@/router'
import { Message } from '@/utils'
import pinia, { useGlobalStore, useUserStore } from '@/store'
// The theme reads its colours from there
import '@/styles/variables.scss'

type Values = Record<string, unknown>

/** What the server says to a request: the data, or a function that makes it */
type Answer = unknown | ((body: Values, params: Values) => unknown)

class Refusal {
	constructor(
		readonly code: number,
		readonly msg: string
	) {}
}

/** An answer that says no, in the server's words */
export const refuse = (code: number, msg: string) => new Refusal(code, msg)

export interface Request {
	/** Such as `POST /login` */
	route: string
	body: Values
	/** What stands in the address after the `?` */
	params: Values
	authorization?: string
}

const everyPage: Record<string, Answer> = {
	'GET /languages/get': {
		current_language: 'en',
		available_languages: [{ cn: 'English', name: 'en' }],
	},
	'GET /settings/get_version': { version: '1.0.0' },
}

/** Answers the console's requests; returns those that were made */
export const serve = (answers: Record<string, Answer>) => {
	const all = { ...everyPage, ...answers }
	const requests: Request[] = []
	instance.defaults.adapter = async config => {
		const url = (config.url || '').replace(/^\/api/, '').split('?')[0]
		const route = `${(config.method || 'get').toUpperCase()} ${url}`
		const body = typeof config.data === 'string' ? JSON.parse(config.data) : (config.data ?? {})
		const params = config.params ?? {}
		requests.push({
			route,
			body,
			params,
			authorization: String(config.headers.Authorization ?? ''),
		})
		if (!(route in all)) throw new Error(`The test has no answer to ${route}`)
		const given = all[route]
		const answer = typeof given === 'function' ? given(body, params) : given
		const data =
			answer instanceof Refusal
				? { success: false, code: answer.code, msg: answer.msg, data: null }
				: // A copy, as a page may change what it was given
					{ success: true, code: 0, msg: 'Success', data: structuredClone(answer) }
		return { data, status: 200, statusText: 'OK', headers: {}, config }
	}
	return requests
}

/** What was sent to one route */
export const sent = (requests: Request[], route: string) =>
	requests.filter(request => request.route === route).map(request => request.body)

/** Lets requests, page changes and dialogs finish */
export const settle = async () => {
	for (let i = 0; i < 5; i++) {
		await flushPromises()
		// Pages are loaded when they are opened
		await vi.dynamicImportSettled()
	}
}

/** Signs in without the form; who it is, `GET /account/me` answers */
export const signIn = () => {
	useUserStore(pinia).setLoginInfo({ token: 'access', refresh_token: 'refresh', ttl: 3600 })
}

const visible = <T extends Element>(selector: string) => [
	...document.body.querySelectorAll<T>(selector),
]

/** For what comes a moment later: a busy computer takes long */
export const patience = { timeout: 20_000 }

let app: VueWrapper | undefined

export const openConsole = async (path: string) => {
	if (!app) {
		app = mount(App, {
			attachTo: document.body,
			// A dialog is gone only when its transition says so
			global: {
				plugins: [i18n, pinia, router],
				stubs: { transition: false, 'transition-group': false },
			},
		})
		setAppContext(app.vm.$.appContext)
	}
	await router.push(path)
	await settle()
}

/** An empty page: what stood there before is gone, and nothing asks the server */
router.addRoute({ path: '/closed', component: { render: () => null } })

/** Leaves the page as it would be for somebody new; for `afterEach` */
export const closeConsole = async () => {
	serve({ 'GET /account/me': { username: 'writer', role: 'admin', pages: ['/'] } })
	// Without an account only the sign-in page opens
	signIn()
	await router.push('/closed')
	useUserStore(pinia).resetLoginInfo()
	Message.clear()
	for (const close of visible<HTMLElement>('.n-dialog .n-base-close')) close.click()
	await settle()
	await vi.waitUntil(() => visible('.n-dialog, .bt-message-container').length === 0, patience)
	localStorage.clear()
	useGlobalStore(pinia).langList = []
}

/** What stands on the page, dialogs and messages included */
export const shown = () => (document.body.textContent || '').replace(/\s+/g, ' ')

/** Waits for what comes a moment later, such as the rows of a table */
export const appears = async (text: string) => {
	await vi.waitFor(() => {
		if (!shown().includes(text)) throw new Error(`No "${text}" in: ${shown()}`)
	}, patience)
	await settle()
}

/** The last one is the topmost: that of an open dialog */
export const press = async (label: string) => {
	const button = visible<HTMLElement>('button, [role=button], a, .n-tabs-tab').findLast(
		el => el.textContent?.trim() === label || el.getAttribute('aria-label') === label
	)
	if (!button) throw new Error(`No button "${label}" in: ${shown().slice(0, 400)}`)
	button.click()
	await settle()
}

/** The row of a table that has this text */
export const row = (text: string) => {
	const found = visible<HTMLElement>('tbody tr').find(el => el.textContent?.includes(text))
	if (!found) throw new Error(`No row "${text}" in: ${shown().slice(0, 400)}`)
	return found
}

/** Presses a button in the row with this text */
export const pressIn = async (text: string, label: string) => {
	const button = [...row(text).querySelectorAll('button')].find(
		el => el.textContent?.trim() === label || el.getAttribute('aria-label') === label
	)
	if (!button) throw new Error(`No button "${label}" in the row "${text}"`)
	button.click()
	await settle()
}

/** Selects the rows with these texts, or takes the selection back */
export const select = async (...texts: string[]) => {
	for (const text of texts) {
		row(text).querySelector<HTMLElement>('.n-checkbox')?.click()
		await settle()
	}
}

/** Chooses an entry of the open menu, such as that of a "More" button */
export const chooseEntry = async (label: string) => {
	const entry = visible<HTMLElement>('.n-dropdown-option-body').find(
		el => el.textContent?.trim() === label
	)
	if (!entry) throw new Error(`No entry "${label}" in the menu`)
	entry.click()
	await settle()
}

const field = (label: string) =>
	visible<HTMLElement>('.n-form-item').findLast(
		el => el.querySelector('.n-form-item-label')?.textContent?.replace('*', '').trim() === label
	)

/** Sets a radio button, a box or a switch; `within` is the label of the field it is in */
export const tick = async (label: string, within?: string) => {
	const scope = within ? field(within) : document.body
	const choices = [...(scope?.querySelectorAll('.n-radio, .n-radio-button, .n-checkbox') ?? [])]
	const choice = choices.findLast(el => el.textContent?.trim().startsWith(label))
	const control =
		choice?.querySelector<HTMLElement>('input') ??
		choice ??
		scope?.querySelector(`[role=switch][aria-label="${label}"]`)
	if (!(control instanceof HTMLElement)) throw new Error(`Nothing to set named "${label}"`)
	control.click()
	await settle()
}

/** Chooses from the list of a field; `nth` when the field, or the page for no label, has more than one */
export const pick = async (label: string, option: string, nth = 0) => {
	const scope = label ? field(label) : document.body
	const list = scope?.querySelectorAll<HTMLElement>('.n-base-selection')[nth]
	if (!list) throw new Error(`No list "${label}" in: ${shown().slice(0, 400)}`)
	list.click()
	await settle()
	const options = visible<HTMLElement>('.n-base-select-option')
	const entry = options.findLast(el => el.textContent?.trim() === option)
	if (!entry) {
		throw new Error(`No "${option}" in the list "${label}": ${options.map(el => el.textContent)}`)
	}
	entry.click()
	await settle()
	// One for several values stays open
	document.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }))
	await settle()
}

const textField = (label: string) => {
	const typed = 'input:not([type=radio]):not([type=file]), textarea'
	const input =
		field(label)?.querySelector<HTMLInputElement>(typed) ??
		visible<HTMLInputElement>(typed).findLast(
			el => el.getAttribute('aria-label') === label || el.placeholder === label
		)
	if (!input) throw new Error(`No field "${label}" in: ${shown().slice(0, 400)}`)
	return input
}

/** What stands in the field with this label or placeholder */
export const written = (label: string) => textField(label).value

/** Types into the field with this label or placeholder */
export const type = async (label: string, value: string) => {
	await fill(textField(label), value)
}

/** Types into a field that has no label */
export const fill = async (input: HTMLInputElement | HTMLTextAreaElement, value: string) => {
	input.value = value
	input.dispatchEvent(new Event('input', { bubbles: true }))
	await settle()
	// Some fields take a value only when they are left
	input.dispatchEvent(new FocusEvent('blur'))
	await settle()
}

/** Gives the files to the field with this label, or to the last one that takes files */
export const attach = async (files: File[], label = '') => {
	const input =
		field(label)?.querySelector<HTMLInputElement>('input[type=file]') ??
		visible<HTMLInputElement>('input[type=file]').at(-1)
	if (!input) throw new Error('Nothing takes files')
	Object.defineProperty(input, 'files', { value: files, configurable: true })
	input.dispatchEvent(new Event('change', { bubbles: true }))
	// They are read in the background
	await new Promise(resolve => setTimeout(resolve, 20))
	await settle()
}

export const path = () => router.currentRoute.value.path
