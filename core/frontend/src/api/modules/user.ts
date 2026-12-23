import { instance } from '@/api'
import i18n from '@/i18n'

const { t } = i18n.global

/**
 * @description 登录
 * @param params
 * @returns
 */
export const login = (params: { username: string; password: string }) => {
	return instance.post('/login', params)
}

/**
 * @description The second step, when the answer to `login` has `two_step`
 */
export const loginTwoStep = (params: { ticket: string; code: string }) => {
	return instance.post('/login/two_step', params)
}

/**
 * @description 退出登录
 * @param params
 * @returns
 */
export const logout = () => {
	return instance.post(
		'/logout',
		{},
		{
			fetchOptions: {
				loading: t('user.api.loading.logout'),
				successMessage: true,
			},
		}
	)
}

/**
 * @description 获取验证码
 * @param params
 * @returns
 */
export const getValidateCode = () => {
	return instance.get('/get_validate_code')
}

export interface OwnAccount {
	username: string
	role: string
	/** Paths of the pages the account can use */
	pages: string[]
}

export const getOwnAccount = () => {
	return instance.get('/account/me')
}

/** Ends every session of the account */
export const changeOwnPassword = (params: { password: string; new_password: string }) => {
	return instance.post('/account/password', params, {
		fetchOptions: {
			loading: t('settings.users.loading.saving'),
			successMessage: true,
		},
	})
}
