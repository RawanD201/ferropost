<template>
	<modal
		:title="$t(isEdit ? 'market.template.edit.title' : 'market.template.add.title')"
		:confirm-text="$t('common.actions.save')"
		width="min(1360px, calc(100vw - 48px))">
		<bt-form ref="formRef" class="template-form" :model="form" :rules="rules">
			<div class="fields">
				<n-form-item class="name" :label="$t('market.template.columns.name')" path="temp_name">
					<n-input
						v-model:value="form.temp_name"
						:placeholder="$t('market.template.add.namePlaceholder')">
					</n-input>
				</n-form-item>
				<n-form-item class="w-180px" :label="$t('market.template.columns.type')" path="add_type">
					<n-select v-model:value="form.add_type" :disabled="isEdit" :options="typeOptions">
					</n-select>
				</n-form-item>
				<div class="tools">
					<bt-file-upload
						v-if="form.add_type === 0"
						mode="button"
						:accept="['html']"
						@change="handleFileUpload">
						{{ $t('market.template.uploadHtml') }}
					</bt-file-upload>
					<n-button @click="handlePreview">
						{{ $t('common.actions.preview') }}
					</n-button>
				</div>
			</div>
			<p v-if="form.add_type === 1 && isPhone" class="mb-12px text-desc">
				{{ $t('market.template.dragOnPhone') }}
			</p>
			<div class="workspace">
				<email-editor
					v-if="form.add_type === 1"
					ref="emailEditorRef"
					v-model:config="form.drag_data"
					v-model:html="form.html_content">
				</email-editor>
				<bt-editor v-else v-model:value="form.html_content" language="html"></bt-editor>
			</div>
		</bt-form>
	</modal>
</template>

<script lang="ts" setup>
import { FormRules, NSpin, UploadFileInfo } from 'naive-ui'
import { useIsPhone } from '@/hooks/useIsPhone'
import { useModal } from '@/hooks/modal/useModal'
import { addTemplate, updateTemplate } from '@/api/modules/market/template'
import type { Template } from '../interface'

const EmailEditor = defineAsyncComponent({
	loader: () => import('@/features/EmailEditor/index.vue'),
	loadingComponent: () => h(NSpin, { class: 'w-full! h-full' }),
})

const { t } = useI18n()

const isPhone = useIsPhone()

const formRef = useTemplateRef<{ validate: () => Promise<unknown> }>('formRef')

const emailEditorRef = useTemplateRef<{ flush: () => void }>('emailEditorRef')

const isEdit = ref(false)

const id = ref(0)

const form = reactive({
	temp_name: '',
	add_type: 0,
	html_content: '',
	drag_data: '',
})

const rules: FormRules = {
	temp_name: {
		required: true,
		whitespace: true,
		trigger: 'blur',
		message: t('market.template.add.nameRequired'),
	},
}

const typeOptions = computed(() => {
	const options = [
		{ label: t('market.template.types.drag'), value: 1 },
		{ label: t('market.template.types.html'), value: 0 },
	]
	// An AI template without its chat opens as HTML and keeps its type
	if (form.add_type === 2) options.push({ label: t('market.template.types.ai'), value: 2 })
	return options
})

const handleFileUpload = (file: UploadFileInfo) => {
	const reader = new FileReader()
	reader.onload = e => {
		form.html_content = e.target?.result as string
	}
	if (file.file) {
		reader.readAsText(file.file)
	}
}

const handlePreview = async () => {
	emailEditorRef.value?.flush()
	await nextTick()
	// eslint-disable-next-line no-unused-vars
	const state = modalApi.getState<{ preview?: (content: string) => void }>()
	state.preview?.(form.html_content)
}

const [Modal, modalApi] = useModal({
	onChangeState: isOpen => {
		if (isOpen) {
			const state = modalApi.getState<{ isEdit: boolean; type: number; row: Template }>()
			const { row } = state
			isEdit.value = state.isEdit
			if (state.type) {
				form.add_type = state.type
			}
			if (row) {
				id.value = row.id
				form.temp_name = row.temp_name
				form.add_type = row.add_type
				form.html_content = row.html_content
				form.drag_data = row.drag_data
			}
		} else {
			id.value = 0
			form.temp_name = ''
			form.add_type = 0
			form.html_content = ''
			form.drag_data = ''
		}
	},
	onConfirm: async () => {
		await formRef.value?.validate()
		// The last change can still be waiting to be written into the form
		emailEditorRef.value?.flush()
		await nextTick()
		if (isEdit.value) {
			await updateTemplate({ id: id.value, ...toRaw(form) })
		} else {
			await addTemplate(toRaw(form))
		}
		const state = modalApi.getState<{ refresh: () => void }>()
		state.refresh()
	},
})
</script>

<style lang="scss" scoped>
.template-form {
	padding-top: 4px;
}

.fields {
	display: flex;
	align-items: flex-start;
	gap: 16px;

	@media (max-width: 760px) {
		flex-wrap: wrap;
		gap: 0 12px;
	}
}

.name {
	flex: 1;

	@media (max-width: 760px) {
		flex-basis: 100%;
	}
}

// Level with the inputs, below the height of a label
.tools {
	display: flex;
	gap: 8px;
	padding-top: 26px;

	@media (max-width: 760px) {
		padding: 0 0 12px;
	}
}

.workspace {
	height: calc(100vh - 290px);
	min-height: 420px;

	@media (max-width: 760px) {
		overflow-x: auto;
	}
}
</style>
