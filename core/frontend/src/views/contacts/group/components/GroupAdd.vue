<template>
	<modal :title="t('contacts.group.add.title')" width="540">
		<div class="pt-12px">
			<bt-form ref="formRef" :model="form" :rules="rules">
				<n-form-item :label="t('contacts.group.form.name')" path="name">
					<n-input
						v-model:value="form.name"
						:placeholder="t('market.task.createGroup.groupNamePlaceholder')">
					</n-input>
				</n-form-item>
				<n-form-item :label="t('contacts.group.columns.type')">
					<n-select v-model:value="form.double_optin" :options="statusOptions"></n-select>
				</n-form-item>
				<n-form-item :label="t('contacts.group.form.file')" path="file_data" :show-feedback="false">
					<div class="flex-1">
						<bt-file-upload
							:is-upload="false"
							:max-size="10"
							:accept="['csv']"
							@change="handleChangeFile">
						</bt-file-upload>
						<csv-example />
					</div>
				</n-form-item>
			</bt-form>
		</div>
	</modal>
</template>

<script lang="ts" setup>
import { UploadFileInfo } from 'naive-ui'
import { useModal } from '@/hooks/modal/useModal'
import { createGroup } from '@/api/modules/contacts/group'

import CsvExample from '../../components/CsvExample.vue'

const { t } = useI18n()

const formRef = useTemplateRef('formRef')

const form = reactive({
	create_type: 2,
	name: '',
	description: '',
	double_optin: 0,
	file_data: '',
	file_type: '',
})

const rules = {
	name: {
		required: true,
		message: t('contacts.group.form.nameRequired'),
		trigger: ['blur', 'input'],
	},
}

const statusOptions = [
	{ label: t('contacts.group.type.singleOptin'), value: 0 },
	{ label: t('contacts.group.type.doubleOptin'), value: 1 },
]

const handleChangeFile = (file: UploadFileInfo) => {
	const reader = new FileReader()
	reader.onload = e => {
		form.file_type = file.name.substring(file.name.lastIndexOf('.') + 1)
		form.file_data = e.target?.result as string
	}
	if (file.file) {
		reader.readAsText(file.file)
	}
}

const [Modal, modalApi] = useModal({
	onChangeState: isOpen => {
		if (isOpen) {
			form.name = ''
			form.double_optin = 0
			form.file_data = ''
			form.file_type = ''
		}
	},
	onConfirm: async () => {
		await formRef.value?.validate()
		await createGroup(toRaw(form))
		const state = modalApi.getState<{ refresh: () => void }>()
		state?.refresh()
	},
})
</script>
