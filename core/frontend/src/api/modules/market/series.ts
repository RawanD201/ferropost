import { i18n } from '@/i18n'
import { instance } from '@/api'
import type { SeriesParams } from '@/views/series/interface'

const { t } = i18n.global

export const getSeriesList = (params: { page: number; page_size: number; keyword: string }) => {
	return instance.get('/automation/list', { params })
}

/** A series with its steps and their results */
export const getSeries = (id: number) => {
	return instance.get('/automation/find', { params: { id } })
}

export const getSeriesPeople = (params: {
	id: number
	state: string
	keyword: string
	page: number
	page_size: number
}) => {
	return instance.get('/automation/people', { params })
}

export const saveSeries = (params: SeriesParams) => {
	return instance.post('/automation/save', params, {
		fetchOptions: { loading: t('series.api.saving'), successMessage: true },
	})
}

/** `existing` also takes in who is in the group already */
export const setSeriesActive = (params: { id: number; active: boolean; existing?: boolean }) => {
	return instance.post('/automation/set_active', params, {
		fetchOptions: { successMessage: true },
	})
}

export const deleteSeries = (id: number) => {
	return instance.post('/automation/delete', { id }, { fetchOptions: { successMessage: true } })
}
