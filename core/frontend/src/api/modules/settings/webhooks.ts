import { instance } from '@/api'
import i18n from '@/i18n'

const { t } = i18n.global

export const getWebhooks = () => {
	return instance.get('/webhooks/list')
}

type WebhookParams = {
	name: string
	url: string
	events: string[]
	active: boolean
}

export const addWebhook = (params: WebhookParams) => {
	return instance.post('/webhooks/create', params, {
		fetchOptions: {
			loading: t('settings.webhooks.loading.saving'),
			successMessage: true,
		},
	})
}

export const editWebhook = (params: WebhookParams & { id: number }) => {
	return instance.post('/webhooks/update', params, {
		fetchOptions: {
			loading: t('settings.webhooks.loading.saving'),
			successMessage: true,
		},
	})
}

export const deleteWebhook = (params: { id: number }) => {
	return instance.post('/webhooks/delete', params, {
		fetchOptions: {
			loading: t('settings.webhooks.loading.deleting'),
			successMessage: true,
		},
	})
}

/** Posts a test event to the webhook's address */
export const testWebhook = (params: { id: number }) => {
	return instance.post('/webhooks/test', params, {
		fetchOptions: {
			loading: t('settings.webhooks.loading.testing'),
			successMessage: true,
		},
	})
}
