import { readFileSync } from 'node:fs'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { closeConsole, openConsole, path, press, refuse, serve, shown, signIn, type } from '@/test/console'
import { canOpen } from '@/router/access'
import { menuList } from '@/router/router'

vi.mock('@/views/overview/index.vue', () => ({ default: { template: '<p>The overview</p>' } }))

/** The pages of each role, from the core, which tells them to the console */
const rolePages = (() => {
	const source = readFileSync('../../core-rs/crates/domain/src/roles.rs', 'utf8')
	const list = source.slice(source.indexOf('pub fn pages(self)'))
	return (role: string) => {
		const found = list.match(new RegExp(`Self::${role} => &\\[([^\\]]*)\\]`))
		return [...found![1].matchAll(/"([^"]+)"/g)].map(match => match[1])
	}
})()

const signInAs = async (role: string, pages: string[], answers: Record<string, unknown> = {}) => {
	const requests = serve({ 'GET /account/me': { username: 'somebody', role, pages }, ...answers })
	signIn()
	await openConsole('/overview')
	return requests
}

const menu = () => [...document.querySelectorAll('.nav-item')].map(el => el.textContent?.trim())

afterEach(closeConsole)

describe('menu', () => {
	it.each([
		[
			'Admin',
			[
				'Overview',
				'Email marketing',
				'Email series',
				'Templates',
				'Contacts',
				'Send API',
				'Domains',
				'Mailboxes',
				'Received mail',
				'SMTP',
				'Logs',
				'Settings',
			],
		],
		[
			'Marketing',
			['Overview', 'Email marketing', 'Email series', 'Templates', 'Contacts', 'Send API'],
		],
		['MailServer', ['Overview', 'Domains', 'Mailboxes', 'SMTP', 'Settings']],
		['Viewer', ['Overview', 'Email marketing', 'Email series', 'Templates', 'Contacts']],
	])('of %s', async (role, entries) => {
		await signInAs(role, rolePages(role))
		expect(menu()).toEqual(entries)
	})

	it('leaves no way to a page the role may not open', async () => {
		await signInAs('viewer', rolePages('Viewer'))
		await openConsole('/settings/users')
		expect(path()).toBe('/overview')
	})

	it.each(['Marketing', 'MailServer', 'Viewer'])('has a page for each one of %s', role => {
		for (const page of rolePages(role)) {
			const known = menuList.some(
				menu => menu.path === page || canOpen([menu.path], page) || canOpen([page], menu.path)
			)
			expect(known, page).toBe(true)
		}
	})
})

describe('own account', () => {
	const openAccount = async (answers: Record<string, unknown>) => {
		const requests = await signInAs('viewer', rolePages('Viewer'), {
			'GET /two_step/status': { enabled: false, recovery_left: 0 },
			'GET /get_validate_code': { mustValidateCode: false, validateCodeBase64: '', validateCodeId: '' },
			...answers,
		})
		await press('Your account')
		return requests
	}

	it('gets a new password and has to sign in with it', async () => {
		const requests = await openAccount({ 'POST /account/password': null })
		expect(shown()).toContain('somebody')
		await type('Current password', 'old-secret')
		await type('New password', 'new-secret')
		await type('Repeat the new password', 'new-secret')
		await press('Change password')
		expect(requests.find(request => request.route === 'POST /account/password')?.body).toEqual({
			password: 'old-secret',
			new_password: 'new-secret',
		})
		expect(path()).toBe('/login')
	})

	it('says when the new passwords differ', async () => {
		const requests = await openAccount({})
		await type('Current password', 'old-secret')
		await type('New password', 'new-secret')
		await type('Repeat the new password', 'new-secrey')
		await press('Change password')
		expect(shown()).toContain('The passwords do not match')
		expect(requests.map(request => request.route)).not.toContain('POST /account/password')
	})

	it('stays signed in when the present password is wrong', async () => {
		await openAccount({ 'POST /account/password': refuse(400, 'The password is wrong') })
		await type('Current password', 'not-mine')
		await type('New password', 'new-secret')
		await type('Repeat the new password', 'new-secret')
		await press('Change password')
		expect(shown()).toContain('The password is wrong')
		expect(path()).toBe('/overview')
	})
})
