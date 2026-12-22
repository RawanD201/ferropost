import { instance } from '@/api'
import i18n from '@/i18n'
import type { Model, ModelForm, Provider, ProviderForm } from '../types'

const { t } = i18n.global

const post = (path: string, params: object, loading: string) =>
	instance.post(`/askai/supplier/${path}`, params, {
		fetchOptions: {
			loading,
			successMessage: true,
		},
	})

const saving = () => t('settings.api.loading.setting')

export const getProviderList = async () => {
	return (await instance.post('/askai/supplier/list')) as unknown as Provider[]
}

export const getModelList = async (supplierName: string) => {
	return (await instance.post('/askai/supplier/models', { supplierName })) as unknown as Model[]
}

export const getProviderConfig = async (supplierName: string) => {
	return (await instance.post('/askai/supplier/get_supplier_config', { supplierName })) as unknown as Provider
}

export const setProviderConfig = (params: { supplierName: string; baseUrl: string; apiKey: string }) => {
	return post('set_supplier_config', params, saving())
}

/** Connects to the provider with this address and key */
export const testProvider = (params: { supplierName: string; baseUrl: string; apiKey: string }) => {
	return post('testing', params, t('settings.aiModel.loading.testing'))
}

export const setProviderStatus = (supplierName: string, status: boolean) => {
	return post('set_supplier_status', { supplierName, status }, saving())
}

export const addProvider = (params: ProviderForm) => {
	return post('add_supplier', params, t('settings.api.loading.adding'))
}

export const removeProvider = (supplierName: string) => {
	return post('remove_supplier', { supplierName }, t('settings.api.loading.deleting'))
}

export const addModel = (params: ModelForm & { supplierName: string }) => {
	return post('add_model', params, t('settings.api.loading.adding'))
}

export const removeModel = (supplierName: string, modelId: string) => {
	return post('remove_model', { supplierName, modelId }, t('settings.api.loading.deleting'))
}

export const setModelStatus = (supplierName: string, modelId: string, status: boolean) => {
	return post('set_model_status', { supplierName, modelId, status }, saving())
}
