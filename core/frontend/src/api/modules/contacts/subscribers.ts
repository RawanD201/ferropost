import { instance } from '@/api'
import { i18n } from '@/i18n'
import { SubscriberParams } from '@/views/contacts/subscribers/interface'

const { t } = i18n.global

export const getSubscriberListNdp = (params: Omit<SubscriberParams, 'tags'> & { tags: string }) => {
	return instance.get('/contact/list_ndp', { params })
}

export const getSubscriberTrend = (params: {
	group_id: number
	active: number
	last_active_status: number
	time_interval: number
	tags: string
}) => {
	return instance.get('/contact/trend', { params })
}

export const importSubscribers = (data: {
	group_ids: number[]
	file_data: string
	file_type: string
	contacts: string
	import_type: number
	overwrite: number
	default_active: number
	status: number
}) => {
	return instance.post('/contact/group/import', data, {
		fetchOptions: {
			loading: t('contacts.subscribers.loading.importSubscribers'),
			successMessage: true,
		},
	})
}

export const editContactNdp = (data: {
	id: number
	active: number
	status: number
	attribs: string
}) => {
	return instance.post('/contact/edit_ndp', data, {
		fetchOptions: {
			loading: t('contacts.subscribers.loading.updateSubscriberGroup'),
			successMessage: true,
		},
	})
}

export const deleteSubscriberNdp = (data: { ids: number[] }) => {
	return instance.post('/contact/delete_ndp', data, {
		fetchOptions: {
			loading: t('contacts.subscribers.loading.deleteSubscriber'),
			successMessage: true,
		},
	})
}

/** Deletes all contacts a filter finds, if there still are `expected` of them */
export const deleteSubscribersFiltered = (data: {
	group_id: number
	keyword: string
	active: number
	last_active_status: number
	time_interval: number
	tags: string
	expected: number
}) => {
	return instance.post('/contact/delete_filtered', data, {
		fetchOptions: {
			loading: t('contacts.subscribers.loading.deleteSubscriber'),
			successMessage: true,
		},
	})
}

export const batchSetTag = (data: { ids: number[]; tag_ids: number[]; action: number }) => {
	return instance.post('/contact/batch_tags_opt', data, {
		fetchOptions: {
			loading: t('contacts.subscribers.loading.batchSetTag'),
			successMessage: true,
		},
	})
}
