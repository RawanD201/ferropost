import router from '@/router'
import { useUserStore } from '@/store'
import { renewSession } from '@/api/modules/user'
import { isObject } from '@/utils'

/** Milliseconds between two looks at the token */
const EVERY = 60_000

/** A token this old is changed for a new one, so that a night without the console is no end */
const OLD = 3_600_000

/**
 * @description Keeps a sign-in going while the console is open. All tabs use the same
 * token, and sign out together.
 */
export const useSession = () => {
	const userStore = useUserStore()

	const renew = async () => {
		const { token, ttl, expire } = userStore.login
		const age = ttl * 1000 - (expire - Date.now())
		if (!userStore.isLogin || age < OLD) return
		// Without an answer the next look tries again; a refusal leads to the sign-in page
		const session = await renewSession().catch(() => null)
		// Not after signing out meanwhile
		if (isObject<{ token: string; ttl: number }>(session) && userStore.login.token === token) {
			userStore.setToken(session)
		}
	}

	/** What another tab stored: a new token, a sign-in or a sign-out */
	const follow = async ({ key }: StorageEvent) => {
		if (key !== userStore.$id) return
		const { token } = userStore.login
		userStore.$hydrate()
		const now = userStore.login.token
		if (now === token) return
		if (!now) {
			userStore.resetLoginInfo()
			await router.push('/login')
		} else if (!token) {
			await router.push('/')
		} else {
			// It may be somebody else's
			await userStore.loadAccount().catch(() => {})
		}
	}

	void renew()
	const timer = setInterval(renew, EVERY)
	// A timer sleeps with the computer
	document.addEventListener('visibilitychange', renew)
	window.addEventListener('storage', follow)

	onUnmounted(() => {
		clearInterval(timer)
		document.removeEventListener('visibilitychange', renew)
		window.removeEventListener('storage', follow)
	})
}
