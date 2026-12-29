import { instance } from '@/api'
import i18n from '@/i18n'

const { t } = i18n.global

export const login = (params: { username: string; password: string }) => {
	return instance.post('/login', params)
}

/**
 * @description The second step, when the answer to `login` has `two_step`
 */
export const loginTwoStep = (params: { ticket: string; code: string }) => {
	return instance.post('/login/two_step', params)
}

/** A new token for the same sign-in, before the one in use ends */
export const renewSession = () => {
	return instance.post('/session/renew', {}, { fetchOptions: { quiet: true } })
}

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
