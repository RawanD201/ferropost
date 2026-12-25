import { afterEach, describe, expect, it, vi } from 'vitest'
import {
	closeConsole,
	openConsole,
	path,
	press,
	refuse,
	serve,
	shown,
	signIn,
	type,
} from '@/test/console'

// Where people arrive after signing in; its charts are not part of this test
vi.mock('@/views/overview/index.vue', () => ({ default: { template: '<p>The overview</p>' } }))

const tokens = { token: 'access', refresh_token: 'refresh', ttl: 3600 }

const pages = {
	'GET /account/me': { username: 'admin', role: 'admin', pages: ['/'] },
	'GET /get_validate_code': { mustValidateCode: false, validateCodeBase64: '', validateCodeId: '' },
}

/** A captcha with a new id for every request */
const captchas = () => {
	let count = 0
	return () => ({
		mustValidateCode: true,
		validateCodeBase64: `data:image/png;base64,${++count}`,
		validateCodeId: `captcha-${count}`,
	})
}

const picture = () => document.querySelector<HTMLImageElement>('.code img')

const enter = async (username: string, password: string) => {
	await type('Username', username)
	await type('Password', password)
	await press('Sign in')
}

afterEach(closeConsole)

describe('password', () => {
	it('opens the console and signs its requests', async () => {
		const requests = serve({ ...pages, 'POST /login': tokens })
		await openConsole('/overview')
		expect(path()).toBe('/login')

		await enter('admin', 'secret-1')
		expect(path()).toBe('/overview')
		expect(shown()).toContain('The overview')

		const login = requests.find(request => request.route === 'POST /login')
		expect(login?.body).toMatchObject({ username: 'admin', password: 'secret-1' })
		const account = requests.find(request => request.route === 'GET /account/me')
		expect(account?.authorization).toBe('Bearer access')
	})

	it('opens the first page for an address without one', async () => {
		serve({ ...pages, 'POST /login': tokens })
		await openConsole('/no/such/page')
		expect(path()).toBe('/login')
		await enter('admin', 'secret-1')
		await openConsole('/no/such/page')
		expect(path()).toBe('/overview')
	})

	it('asks for name and password before the server is asked', async () => {
		const requests = serve(pages)
		await openConsole('/login')
		await press('Sign in')
		expect(shown()).toContain('Username cannot be empty!')
		expect(shown()).toContain('Password cannot be empty!')
		expect(requests.map(request => request.route)).not.toContain('POST /login')
	})

	it('says why it was refused and stays on the page', async () => {
		serve({ ...pages, 'POST /login': refuse(400, 'Invalid username or password') })
		await openConsole('/login')
		await enter('admin', 'wrong')
		expect(shown()).toContain('Invalid username or password')
		expect(path()).toBe('/login')
	})
})

describe('captcha', () => {
	it('is asked for after a wrong password and sent with the next one', async () => {
		let mustValidate = false
		const captcha = captchas()
		const requests = serve({
			...pages,
			'GET /get_validate_code': () => (mustValidate ? captcha() : pages['GET /get_validate_code']),
			'POST /login': (body: Record<string, unknown>) => {
				mustValidate = true
				return body.validate_code === 'k7mq' && body.validate_code_id === 'captcha-1'
					? tokens
					: refuse(400, 'Invalid username or password')
			},
		})
		await openConsole('/login')
		expect(picture()).toBeNull()

		await enter('admin', 'wrong')
		expect(picture()).not.toBeNull()

		await press('Sign in')
		expect(shown()).toContain('Please enter the verification code')
		expect(requests.filter(request => request.route === 'POST /login')).toHaveLength(1)
	})

	it('sends the id of the picture that is shown', async () => {
		const requests = serve({
			...pages,
			'GET /get_validate_code': captchas(),
			'POST /login': (body: Record<string, unknown>) =>
				body.validate_code === 'k7mq' ? tokens : refuse(400, 'Invalid validation code'),
		})
		await openConsole('/login')
		const sent = () => requests.findLast(request => request.route === 'POST /login')?.body

		// A click brings another picture
		const first = picture()?.src
		picture()?.click()
		await vi.waitFor(() => expect(picture()?.src).not.toBe(first))

		await type('Verification code', 'aaaa')
		await enter('admin', 'secret-1')
		expect(sent()).toMatchObject({ validate_code: 'aaaa', validate_code_id: 'captcha-2' })
		expect(shown()).toContain('Invalid validation code')

		// So does a refusal
		await type('Verification code', 'k7mq')
		await press('Sign in')
		expect(sent()).toMatchObject({ validate_code: 'k7mq', validate_code_id: 'captcha-3' })
		expect(path()).toBe('/overview')
	})
})

describe('second step', () => {
	const openSecondStep = async (answer: (body: Record<string, unknown>) => unknown) => {
		const requests = serve({
			...pages,
			'POST /login': { two_step: 'ticket-1' },
			'POST /login/two_step': answer,
		})
		await openConsole('/login')
		await enter('admin', 'secret-1')
		expect(shown()).toContain('Enter your code')
		expect(path()).toBe('/login')
		return requests
	}

	it.each([
		['the app', '123456'],
		['a recovery code', 'ab3de-fg5hj'],
	])('takes a code of %s', async (_, code) => {
		const requests = await openSecondStep(() => tokens)
		expect(shown()).toContain('Type one of your recovery codes instead')
		await type('Code', code)
		await press('Sign in')
		expect(requests.find(request => request.route === 'POST /login/two_step')?.body).toEqual({
			ticket: 'ticket-1',
			code,
		})
		expect(path()).toBe('/overview')
	})

	it('empties the field after a wrong code, and the next one counts', async () => {
		await openSecondStep(body =>
			body.code === '654321' ? tokens : refuse(400, 'The code is wrong or was used already')
		)
		await type('Code', '111111')
		await press('Sign in')
		expect(shown()).toContain('The code is wrong or was used already')
		expect(document.querySelector<HTMLInputElement>('.second-step input')?.value).toBe('')

		await type('Code', '654321')
		await press('Sign in')
		expect(path()).toBe('/overview')
	})

	it('goes back to the password when it took too long', async () => {
		await openSecondStep(() => refuse(409, 'Sign in again: it took too long'))
		await type('Code', '123456')
		await press('Sign in')
		expect(shown()).toContain('Sign in again: it took too long')
		expect(shown()).toContain('Welcome back')
		expect(document.querySelector<HTMLInputElement>('input[type=password]')?.value).toBe('')
	})

	it('can be left', async () => {
		await openSecondStep(() => tokens)
		await press('Back')
		expect(shown()).toContain('Welcome back')
	})
})

describe('session', () => {
	const me = pages['GET /account/me']

	it('leads past the sign-in page while it lasts', async () => {
		serve(pages)
		signIn()
		await openConsole('/login')
		expect(path()).toBe('/overview')
	})

	it('leads to the sign-in page when the server has ended it', async () => {
		serve({ ...pages, 'GET /account/me': refuse(401, 'Please sign in again') })
		signIn()
		await openConsole('/overview')
		expect(path()).toBe('/login')
		expect(shown()).toContain('Please sign in again')
	})

	it('leads there when its time is over', async () => {
		serve({ ...pages, 'POST /login': { ...tokens, ttl: 0 }, 'GET /account/me': me })
		await openConsole('/login')
		await enter('admin', 'secret-1')
		expect(path()).toBe('/login')
	})

	it('ends when somebody signs out', async () => {
		const requests = serve({ ...pages, 'POST /logout': null })
		signIn()
		await openConsole('/overview')
		await press('Sign out')
		expect(shown()).toContain('Are you sure you want to logout?')
		await press('Confirm')
		expect(requests.map(request => request.route)).toContain('POST /logout')
		expect(path()).toBe('/login')
	})
})
