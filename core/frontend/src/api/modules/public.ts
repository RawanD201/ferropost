import { instance } from '@/api'
import i18n from '@/i18n'

export const getLanguages = () => {
	return instance.get('/languages/get')
}

export const setLanguage = (params: { language: string }) => {
	return instance.post('/languages/set', params, {
		fetchOptions: {
			loading: i18n.global.t('settings.api.loading.setting'),
			successMessage: true,
		},
	})
}
