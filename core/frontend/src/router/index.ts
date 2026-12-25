import { useGlobalStore, useUserStore } from '@/store'
import { setLanguage } from '@/i18n'
import { clearPendingRequests } from '@/api'
import { canOpen, nearestPage } from '@/router/access'
import router from '@/router/router'
import loadingBar from '@/config/loadingBar'

// Route white list
const whitePathList = ['/login']

router.beforeEach(async to => {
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
	if (!to.matched.length) return true

	const userStore = useUserStore()
	const isPublic = whitePathList.includes(to.path)

	if (!userStore.isLogin) return isPublic || '/login'

	// Signed in already: there is nothing to do on the sign-in page
	if (isPublic) return '/'

	if (!userStore.account) {
		// Without an answer the page still opens; the server refuses what it must
		await userStore.loadAccount().catch(() => {})
		// The session had ended
		if (!userStore.isLogin) return '/login'
	}

	const pages = userStore.account?.pages || ['/']
	return canOpen(pages, to.path) || nearestPage(pages, to.path)
})

router.afterEach(() => {
	loadingBar.finish()
})

export default router
