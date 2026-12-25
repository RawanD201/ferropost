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

/** What the server says to a request: the data, or a function that makes it */
type Answer = unknown | ((body: Record<string, unknown>) => unknown)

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
	body: Record<string, unknown>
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
		requests.push({ route, body, authorization: String(config.headers.Authorization ?? '') })
		if (!(route in all)) throw new Error(`The test has no answer to ${route}`)
		const given = all[route]
		const answer = typeof given === 'function' ? given(body) : given
		const data =
			answer instanceof Refusal
				? { success: false, code: answer.code, msg: answer.msg, data: null }
				: { success: true, code: 0, msg: 'Success', data: answer }
		return { data, status: 200, statusText: 'OK', headers: {}, config }
	}
	return requests
}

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

const visible = <T extends Element>(selector: string) => [...document.body.querySelectorAll<T>(selector)]

let app: VueWrapper | undefined

export const openConsole = async (path: string) => {
	if (!app) {
		app = mount(App, {
			attachTo: document.body,
			// A dialog is gone only when its transition says so
			global: { plugins: [i18n, pinia, router], stubs: { transition: false, 'transition-group': false } },
		})
		setAppContext(app.vm.$.appContext)
	}
	await router.push(path)
	await settle()
}

/** Leaves the page as it would be for somebody new; for `afterEach` */
export const closeConsole = async () => {
	useUserStore(pinia).resetLoginInfo()
	serve({})
	const quiet = vi.spyOn(console, 'warn').mockImplementation(() => {})
	await router.push('/no-page')
	quiet.mockRestore()
	Message.clear()
	for (const close of visible<HTMLElement>('.n-dialog .n-base-close')) close.click()
	await settle()
	await vi.waitUntil(() => visible('.n-dialog, .bt-message-container').length === 0)
	localStorage.clear()
	useGlobalStore(pinia).langList = []
}

/** What stands on the page, dialogs and messages included */
export const shown = () => (document.body.textContent || '').replace(/\s+/g, ' ')

/** The last one is the topmost: that of an open dialog */
export const press = async (label: string) => {
	const button = visible<HTMLElement>('button, [role=button], a').findLast(
		el => el.textContent?.trim() === label || el.getAttribute('aria-label') === label
	)
	if (!button) throw new Error(`No button "${label}" in: ${shown().slice(0, 400)}`)
	button.click()
	await settle()
}

/** Types into the field with this label or placeholder */
export const type = async (label: string, value: string) => {
	const item = visible('.n-form-item').findLast(
		el => el.querySelector('.n-form-item-label')?.textContent?.replace('*', '').trim() === label
	)
	const input =
		item?.querySelector<HTMLInputElement>('input, textarea') ??
		visible<HTMLInputElement>('input, textarea').findLast(
			el => el.getAttribute('aria-label') === label || el.placeholder === label
		)
	if (!input) throw new Error(`No field "${label}" in: ${shown().slice(0, 400)}`)
	input.value = value
	input.dispatchEvent(new Event('input', { bubbles: true }))
	await settle()
}

export const path = () => router.currentRoute.value.path
