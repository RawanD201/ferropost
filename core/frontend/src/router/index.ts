import { useGlobalStore, useUserStore } from '@/store'
import { setLanguage } from '@/i18n'
import { clearPendingRequests } from '@/api'
import { canOpen, nearestPage } from '@/router/access'
import router from '@/router/router'
import loadingBar from '@/config/loadingBar'

// Route white list
const whitePathList = ['/login']

router.beforeEach(async (to, from, next) => {
	loadingBar.start()

	clearPendingRequests()

	const globalStore = useGlobalStore()

	// Set the language
	try {
		await globalStore.getLang()
	} catch {
		// The console opens in the language it has
	}
	await setLanguage(globalStore.lang)

	// A path without a page
	if (!to.matched.length) {
		next()
		return
	}

	const userStore = useUserStore()

	// User is logged in
	if (userStore.isLogin) {
		// If the visited route is in the white list, jump to the home page
		if (whitePathList.includes(to.path)) {
			next('/')
			return
		}
		if (!userStore.account) {
			// Without an answer the page still opens; the server refuses what it must
			await userStore.loadAccount().catch(() => {})
			// The session had ended
			if (!userStore.isLogin) {
				next('/login')
				return
			}
		}
		const pages = userStore.account?.pages || ['/']
		if (canOpen(pages, to.path)) {
			next()
		} else {
			next(nearestPage(pages, to.path))
		}
	} else if (whitePathList.includes(to.path)) {
		// If the visited route is in the white list, go directly
		next()
	} else {
		next('/login')
	}
})

router.afterEach(() => {
	loadingBar.finish()
})

export default router
