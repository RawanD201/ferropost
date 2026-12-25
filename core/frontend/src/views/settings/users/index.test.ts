import { afterEach, describe, expect, it } from 'vitest'
import {
	closeConsole,
	openConsole,
	press,
	refuse,
	serve,
	settle,
	shown,
	signIn,
	type,
	type Request,
} from '@/test/console'
import type { User } from './types/base'

const user = (id: number, username: string, more: Partial<User> = {}): User => ({
	id,
	username,
	role: 'marketing',
	active: true,
	last_login: 0,
	two_step: false,
	main: false,
	...more,
})

const users = [
	user(1, 'owner', { role: 'admin', main: true }),
	user(2, 'second', { role: 'admin' }),
	user(3, 'writer', { two_step: true }),
	user(4, 'guest', { role: 'viewer', active: false }),
]

const openUsers = async (answers: Record<string, unknown> = {}) => {
	const requests = serve({
		'GET /account/me': { username: 'second', role: 'admin', pages: ['/'] },
		'GET /account/list': users,
		...answers,
	})
	signIn()
	await openConsole('/settings/users')
	return requests
}

const row = (username: string) =>
	[...document.querySelectorAll<HTMLElement>('tbody tr')].find(el => el.textContent?.includes(username))!

const pressIn = async (username: string, label: string) => {
	const button = [...row(username).querySelectorAll('button')].find(
		el => el.textContent?.trim() === label || el.getAttribute('aria-label') === label
	)
	button!.click()
	await settle()
}

const choose = async (label: string) => {
	const item = [...document.querySelectorAll<HTMLElement>('.n-dropdown-option-body')].find(
		el => el.textContent?.trim() === label
	)
	item!.click()
	await settle()
}

const chooseRole = async (label: string) => {
	const radio = [...document.querySelectorAll<HTMLElement>('.n-radio')].find(el =>
		el.textContent?.trim().startsWith(label)
	)
	radio!.querySelector('input')!.click()
	await settle()
}

const sent = (requests: Request[], route: string) =>
	requests.filter(request => request.route === route).map(request => request.body)

afterEach(closeConsole)

describe('users', () => {
	it('shows who has which role', async () => {
		await openUsers()
		expect(row('writer').textContent).toContain('Marketing')
		expect(row('guest').textContent).toContain('Viewer')
		expect(row('guest').textContent).toContain('Never')
	})

	it('leaves the main administrator and oneself alone', async () => {
		await openUsers()
		expect(row('owner').textContent).toContain('Main administrator')
		expect(row('second').textContent).toContain('You.')
		expect(row('owner').querySelectorAll('button')).toHaveLength(0)
		expect(row('second').querySelectorAll('button')).toHaveLength(0)
		expect(row('writer').querySelectorAll('button').length).toBeGreaterThan(0)
	})

	it('adds one', async () => {
		const requests = await openUsers({ 'POST /account/create': null })
		await press('Add user')
		await type('Username', 'helper')
		await type('Password', 'long-enough')
		await chooseRole('Mail server')
		await press('Save')
		expect(sent(requests, 'POST /account/create')).toEqual([
			{ username: 'helper', password: 'long-enough', role: 'mail_server' },
		])
		expect(sent(requests, 'GET /account/list')).toHaveLength(2)
	})

	it('refuses short names and passwords before the server is asked', async () => {
		const requests = await openUsers()
		await press('Add user')
		await type('Username', 'abc')
		await type('Password', 'short')
		await press('Save')
		expect(shown()).toContain('4 to 32 letters, numbers or underscores')
		expect(document.querySelectorAll('.n-form-item-feedback--error')).toHaveLength(2)
		expect(sent(requests, 'POST /account/create')).toEqual([])
	})

	it('keeps the form open when the server refuses', async () => {
		await openUsers({ 'POST /account/create': refuse(400, 'This username is taken') })
		await press('Add user')
		await type('Username', 'writer')
		await type('Password', 'long-enough')
		await press('Save')
		expect(shown()).toContain('This username is taken')
		expect(document.querySelector('.n-dialog')).not.toBeNull()
	})

	it('changes the role and keeps the password', async () => {
		const requests = await openUsers({ 'POST /account/update': null })
		await pressIn('writer', 'Edit')
		await chooseRole('Viewer')
		await press('Save')
		expect(sent(requests, 'POST /account/update')).toEqual([
			{ id: 3, role: 'viewer', active: true, password: '' },
		])
	})

	it('asks before it deletes', async () => {
		const requests = await openUsers({ 'POST /account/delete': null })
		await pressIn('guest', 'Delete')
		expect(shown()).toContain('Delete "guest"?')
		expect(sent(requests, 'POST /account/delete')).toEqual([])
		await press('Delete')
		expect(sent(requests, 'POST /account/delete')).toEqual([{ id: 4 }])
	})

	it('turns off the second step for somebody who lost their phone', async () => {
		const requests = await openUsers({ 'POST /account/two_step_off': null })
		await pressIn('writer', 'More')
		await choose('Turn off two-step sign-in')
		expect(shown()).toContain('Turn it off for "writer"?')
		await press('Confirm')
		expect(sent(requests, 'POST /account/two_step_off')).toEqual([{ id: 3 }])
	})
})
