<template>
	<modal :title="t('settings.aiModel.addModel')" :width="480" :confirm-text="t('common.actions.add')">
		<bt-form ref="formRef" class="pt-8px" :model="form" :rules="rules">
			<n-form-item :label="t('settings.aiModel.modelId')" path="modelId">
				<n-input v-model:value="form.modelId" class="font-mono" placeholder="gpt-5-mini"></n-input>
			</n-form-item>
			<n-form-item :label="t('settings.aiModel.modelAlias')" path="title">
				<n-input v-model:value="form.title" placeholder="GPT-5 mini"></n-input>
			</n-form-item>
			<n-form-item :label="t('settings.aiModel.modelFeature')" path="capability">
				<n-select v-model:value="form.capability" :options="capabilities" multiple></n-select>
			</n-form-item>
			<n-form-item :label="t('settings.aiModel.contentLength')" path="max_tokens">
				<n-input-number v-model:value="form.max_tokens" class="w-full" :min="1" :show-button="false">
				</n-input-number>
			</n-form-item>
		</bt-form>
	</modal>
</template>

<script setup lang="ts">
import type { FormRules, SelectOption } from 'naive-ui'
import { useModal } from '@/hooks/modal/useModal'
import type { ModelForm } from '../types'
import { addModel } from '../controller'

const { t } = useI18n()

const formRef = useTemplateRef('formRef')

const emptyForm = (): ModelForm => ({ title: '', modelId: '', max_tokens: 8192, capability: ['llm'] })

const form = reactive<ModelForm>(emptyForm())

// A model writes text or creates images, never both
const capabilities = computed<SelectOption[]>(() => {
	const image = form.capability.includes('text-to-image')
	const text = form.capability.length > 0 && !image
	return [
		{ label: t('settings.aiModel.capability.llm'), value: 'llm', disabled: image },
		{ label: t('settings.aiModel.capability.vision'), value: 'vision', disabled: image },
		{ label: t('settings.aiModel.capability.tools'), value: 'tools', disabled: image },
		{ label: t('settings.aiModel.capability.textToImage'), value: 'text-to-image', disabled: text },
	]
})

const required = () => new Error(t('settings.aiModel.required'))

const rules: FormRules = {
	modelId: { trigger: 'blur', validator: () => !!form.modelId.trim() || required() },
	title: { trigger: 'blur', validator: () => !!form.title.trim() || required() },
	capability: { trigger: 'change', validator: () => form.capability.length > 0 || required() },
	max_tokens: { trigger: 'blur', validator: () => !!form.max_tokens || required() },
}

const [Modal, modalApi] = useModal({
	onChangeState: isOpen => {
		if (isOpen) Object.assign(form, emptyForm())
	},
	onConfirm: async () => {
		await formRef.value?.validate()
		const { supplierName, refresh } = modalApi.getState<{ supplierName: string; refresh: () => void }>()
		await addModel({ ...toRaw(form), supplierName })
		refresh()
	},
})
</script>
