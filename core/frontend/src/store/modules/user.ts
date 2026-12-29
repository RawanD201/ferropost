import { defineStore } from 'pinia'
import { confirm, isObject } from '@/utils'
import { getOwnAccount, logout as logoutApi, type OwnAccount } from '@/api/modules/user'
import i18n from '@/i18n'
import router from '@/router'

export default defineStore(
	'UserStore',
	() => {
		const { t } = i18n.global

		const login = ref({
			token: '', // Token
			ttl: 0, // Token valid time/second
			expire: 0, // Token expiration time
		})

		/** Who is signed in and which pages they can use; loaded with the first page */
		const account = ref<OwnAccount | null>(null)

		const loadAccount = async () => {
			const res = await getOwnAccount()
			if (isObject<OwnAccount>(res)) account.value = res
		}

		/**
		 * @description Determine if the user is logged in
		 */
		const isLogin = computed(() => {
			return login.value.token && login.value.expire > Date.now()
		})

		/** A token for the account that is signed in; `ttl` in seconds */
		const setToken = ({ token, ttl }: { token: string; ttl: number }) => {
			login.value = { token, ttl, expire: ttl * 1000 + Date.now() }
		}

		/** Somebody signed in */
		const setLoginInfo = (session: { token: string; ttl: number }) => {
			account.value = null
			setToken(session)
		}

		const resetLoginInfo = () => {
			account.value = null
			login.value.token = ''
			login.value.ttl = 0
			login.value.expire = 0
		}

		const logout = () => {
			confirm({
				title: t('user.logout.title'),
				content: t('user.logout.content'),
				onConfirm: async () => {
					await logoutApi()
					resetLoginInfo()
					router.push('/login')
				},
			})
		}

		return {
			login,
			account,
			loadAccount,
			isLogin,
			logout,
			setLoginInfo,
			setToken,
			resetLoginInfo,
		}
	},
	{
		persist: {
			pick: ['login'],
		},
	}
)
