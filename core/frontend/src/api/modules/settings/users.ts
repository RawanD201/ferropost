import { instance } from '@/api'
import i18n from '@/i18n'

const { t } = i18n.global

const options = (loading: string) => ({ fetchOptions: { loading: t(loading), successMessage: true } })

export const getUsers = () => {
	return instance.get('/account/list')
}

export const addUser = (params: { username: string; password: string; role: string }) => {
	return instance.post('/account/create', params, options('settings.users.loading.saving'))
}

/** An empty password keeps the present one */
export const editUser = (params: { id: number; role: string; active: boolean; password: string }) => {
	return instance.post('/account/update', params, options('settings.users.loading.saving'))
}

export const deleteUser = (params: { id: number }) => {
	return instance.post('/account/delete', params, options('settings.users.loading.deleting'))
}

/** For a user who lost their phone */
export const turnOffTwoStep = (params: { id: number }) => {
	return instance.post('/account/two_step_off', params, options('settings.users.loading.saving'))
}
