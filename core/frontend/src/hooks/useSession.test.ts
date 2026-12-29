import { flushPromises, mount, type VueWrapper } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import pinia, { useUserStore } from '@/store'
import { refuse, serve, type Request } from '@/test/console'
import router from '@/router'
import { useSession } from './useSession'

const HOUR = 3_600_000
const DAY = 24 * HOUR
const RENEW = 'POST /session/renew'
// The store is kept in the browser only when an app has it
createApp({}).use(pinia)
const store = () => useUserStore(pinia)

let tab: VueWrapper
const open = () => {
	tab = mount({ setup: () => (useSession(), () => null) })
}

const pass = async (time: number) => {
	await vi.advanceTimersByTimeAsync(time)
	await flushPromises()
}

const renewals = (requests: Request[]) => requests.filter(({ route }) => route === RENEW)

/** What another tab does with the sign-in they share */
const elsewhere = async (login: { token: string; ttl: number; expire: number }) => {
	localStorage.setItem('UserStore', JSON.stringify({ login }))
	window.dispatchEvent(new StorageEvent('storage', { key: 'UserStore' }))
	await flushPromises()
}

describe('useSession', () => {
	beforeEach(() => {
		vi.useFakeTimers()
		vi.spyOn(router, 'push').mockResolvedValue(undefined)
		store().setLoginInfo({ token: 'first', ttl: DAY / 1000 })
	})

	afterEach(() => {
		tab.unmount()
		store().resetLoginInfo()
		vi.useRealTimers()
		vi.restoreAllMocks()
	})

	it('keeps a tab signed in for days', async () => {
		let count = 0
		const requests = serve({ [RENEW]: () => ({ token: `new-${++count}`, ttl: DAY / 1000 }) })
		open()
		await pass(HOUR - 60_000)
		expect(renewals(requests)).toHaveLength(0)
		await pass(60_000)
		expect(renewals(requests).map(({ authorization }) => authorization)).toEqual(['Bearer first'])
		expect(store().login.token).toBe('new-1')

		await pass(2 * DAY)
		expect(store().isLogin).toBeTruthy()
		expect(store().login.expire - Date.now()).toBeGreaterThan(DAY - 2 * HOUR)
		expect(router.push).not.toHaveBeenCalled()
	})

	it('renews at once when the computer wakes up or the console opens again', async () => {
		const requests = serve({ [RENEW]: { token: 'second', ttl: DAY / 1000 } })
		open()
		vi.setSystemTime(Date.now() + 15 * HOUR)
		document.dispatchEvent(new Event('visibilitychange'))
		await flushPromises()
		expect(store().login.token).toBe('second')

		tab.unmount()
		vi.setSystemTime(Date.now() + 15 * HOUR)
		await flushPromises()
		expect(renewals(requests), 'a closed tab asks nothing').toHaveLength(1)
		open()
		await flushPromises()
		expect(renewals(requests)).toHaveLength(2)
	})

	it('tries again when the server did not answer, without a message', async () => {
		let down = true
		const requests = serve({
			[RENEW]: () => (down ? refuse(503, 'Not now') : { token: 'second', ttl: DAY / 1000 }),
		})
		open()
		await pass(HOUR)
		expect(store().login.token).toBe('first')
		expect(document.body.textContent).not.toContain('Not now')
		down = false
		await pass(60_000)
		expect(renewals(requests)).toHaveLength(2)
		expect(store().login.token).toBe('second')
	})

	it('leads to the sign-in page when the session has ended', async () => {
		serve({ [RENEW]: refuse(401, 'Sign in again') })
		open()
		await pass(HOUR)
		expect(store().login.token).toBe('')
		expect(router.push).toHaveBeenCalledWith('/login')
	})

	it('stays signed out when the answer comes too late', async () => {
		serve({
			[RENEW]: () => {
				store().resetLoginInfo()
				return { token: 'late', ttl: DAY / 1000 }
			},
		})
		open()
		await pass(HOUR)
		expect(store().login.token).toBe('')
	})

	it('follows the other tabs', async () => {
		const requests = serve({
			'GET /account/me': { username: 'writer', role: 'marketing', pages: ['/'] },
		})
		open()
		await elsewhere({ token: 'theirs', ttl: DAY / 1000, expire: Date.now() + DAY })
		expect(store().login.token).toBe('theirs')
		expect(store().account?.username).toBe('writer')
		await pass(HOUR - 60_000)
		expect(renewals(requests), 'one renewal is enough for all').toHaveLength(0)

		await elsewhere({ token: '', ttl: 0, expire: 0 })
		expect(store().isLogin).toBeFalsy()
		expect(store().account).toBeNull()
		expect(router.push).toHaveBeenLastCalledWith('/login')

		await elsewhere({ token: 'again', ttl: DAY / 1000, expire: Date.now() + DAY })
		expect(router.push).toHaveBeenLastCalledWith('/')
	})
})
