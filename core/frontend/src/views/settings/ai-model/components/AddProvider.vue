<template>
	<modal :title="t('settings.aiModel.addProvider')" :width="480" :confirm-text="t('common.actions.add')">
		<bt-form ref="formRef" class="pt-8px" :model="form" :rules="rules">
			<n-form-item :label="t('settings.aiModel.supplierTitle')" path="supplierTitle">
				<n-input v-model:value="form.supplierTitle" placeholder="Mistral"></n-input>
			</n-form-item>
			<n-form-item :label="t('settings.aiModel.supplierName')" path="supplierName">
				<n-input
					v-model:value="form.supplierName"
					class="font-mono"
					:placeholder="t('settings.aiModel.supplierNameHelp')">
				</n-input>
			</n-form-item>
			<n-form-item :label="t('settings.aiModel.apiPath')" path="baseUrl">
				<n-input v-model:value="form.baseUrl" class="font-mono" placeholder="https://api.mistral.ai/v1">
				</n-input>
			</n-form-item>
			<n-form-item :label="t('settings.aiModel.aPIKey')" path="apiKey">
				<n-input
					v-model:value="form.apiKey"
					type="password"
					show-password-on="click"
					placeholder=""
					:input-props="{ autocomplete: 'new-password' }">
				</n-input>
			</n-form-item>
		</bt-form>
	</modal>
</template>

<script setup lang="ts">
import type { FormRules } from 'naive-ui'
import { useModal } from '@/hooks/modal/useModal'
import type { ProviderForm } from '../types'
import { addProvider, testProvider } from '../controller'

const { t } = useI18n()

const formRef = useTemplateRef('formRef')

const emptyForm = (): ProviderForm => ({ supplierTitle: '', supplierName: '', baseUrl: '', apiKey: '' })

const form = reactive<ProviderForm>(emptyForm())

const required = (key: keyof ProviderForm) => ({
	trigger: 'blur',
	validator: () => !!form[key].trim() || new Error(t('settings.aiModel.required')),
})

const rules: FormRules = {
	supplierTitle: required('supplierTitle'),
	supplierName: {
		trigger: 'blur',
		validator: () =>
			/^[\w.-]+$/.test(form.supplierName) || new Error(t('settings.aiModel.supplierNameHelp')),
	},
	baseUrl: required('baseUrl'),
	apiKey: required('apiKey'),
}

const [Modal, modalApi] = useModal({
	onChangeState: isOpen => {
		if (isOpen) Object.assign(form, emptyForm())
	},
	onConfirm: async () => {
		await formRef.value?.validate()
		await testProvider(toRaw(form))
		await addProvider(toRaw(form))
		const { refresh } = modalApi.getState<{ refresh: Function }>()
		refresh(form.supplierName)
	},
})
</script>
