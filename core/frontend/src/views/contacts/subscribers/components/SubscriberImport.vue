<template>
	<modal :title="$t('contacts.subscribers.import.title')" width="640">
		<div class="pt-12px">
			<bt-form ref="formRef" :model="form" :rules="rules">
				<n-form-item :label="$t('contacts.subscribers.import.group')" path="group_ids">
					<group-select v-model:value="form.group_ids"></group-select>
				</n-form-item>
				<n-grid :cols="2" :x-gap="24">
					<n-form-item-gi :span="1" :label="$t('contacts.subscribers.import.subscriptionStatus')">
						<n-select v-model:value="form.default_active" :options="modeOptions"></n-select>
					</n-form-item-gi>
					<n-form-item-gi :span="1" :label="$t('contacts.subscribers.import.status')">
						<n-select v-model:value="form.status" :options="statusOptions"></n-select>
					</n-form-item-gi>
				</n-grid>
				<n-form-item
					:show-feedback="form.import_type === 2"
					:label="$t('contacts.subscribers.import.data')" path="contacts">
					<div class="flex-1">
						<n-radio-group v-model:value="form.import_type">
							<n-radio-button :value="1">
								{{ $t('contacts.subscribers.import.uploadFile') }}
							</n-radio-button>
							<n-radio-button :value="2">
								{{ $t('contacts.subscribers.import.pasteData') }}
							</n-radio-button>
						</n-radio-group>
						<div class="mt-8px">
							<template v-if="form.import_type === 1">
								<bt-file-upload :is-upload="false" :accept="['csv']" @change="handleChangeFile">
								</bt-file-upload>
								<csv-example />
							</template>
							<template v-if="form.import_type === 2">
								<n-input
									v-model:value="form.contacts"
									class="font-mono"
									type="textarea"
									:rows="8"
									:placeholder="contactsExample">
								</n-input>
								<div class="mt-6px text-desc">
									{{ $t('contacts.subscribers.import.pasteHint') }}
								</div>
							</template>
						</div>
					</div>
				</n-form-item>
				<option-switch
					v-model:value="form.overwrite"
					:label="$t('contacts.subscribers.import.overwriteLabel')"
					:text="$t('contacts.subscribers.import.overwriteDescription')">
				</option-switch>
			</bt-form>
		</div>
	</modal>
</template>

<script lang="ts" setup>
import { FormRules, UploadFileInfo } from 'naive-ui'
import { isEmpty } from 'lodash-es'
import { Message } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { importSubscribers } from '@/api/modules/contacts/subscribers'

import CsvExample from '../../components/CsvExample.vue'
import OptionSwitch from '@/views/market/components/OptionSwitch.vue'
import GroupSelect from './GroupMultipleSelect.vue'

const { t } = useI18n()

const formRef = useTemplateRef('formRef')

const form = reactive({
	group_ids: [] as number[],
	import_type: 1,
	contacts: '',
	file_data: '',
	file_type: '',
	overwrite: 0,
	default_active: 1,
	status: 1,
})

const rules: FormRules = {
	group_ids: {
		trigger: 'change',
		validator: () => {
			if (form.group_ids.length === 0) {
				return new Error(t('contacts.subscribers.import.validation.groupRequired'))
			}
			return true
		},
	},
	contacts: {
		validator: () => {
			if (form.import_type === 2 && isEmpty(form.contacts)) {
				return new Error(t('contacts.subscribers.import.validation.dataRequired'))
			}
			return true
		},
	},
}

const modeOptions = computed(() => [
	{ label: t('contacts.subscribers.import.subscriptionOptions.subscribe'), value: 1 },
	{ label: t('contacts.subscribers.import.subscriptionOptions.unsubscribe'), value: 0 },
])

const statusOptions = computed(() => [
	{ label: t('contacts.subscribers.import.statusOptions.confirmed'), value: 1 },
	{ label: t('contacts.subscribers.import.statusOptions.unconfirmed'), value: 0 },
])

const contactsExample = `anna@example.com
ben@example.com,"{""city"": ""Lyon""}"`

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

const validateForm = async () => {
	await formRef.value?.validate()
	if (form.import_type === 1 && isEmpty(form.file_data)) {
		Message.error(t('contacts.subscribers.import.validation.fileRequired'))
		return Promise.reject()
	}
}

const [Modal, modalApi] = useModal({
	onChangeState: isOpen => {
		if (isOpen) {
			const state = modalApi.getState<{ group_id: number }>()
			if (state?.group_id) {
				form.group_ids = [state.group_id]
			} else {
				form.group_ids = []
			}
		} else {
			form.import_type = 1
			form.contacts = ''
			form.file_data = ''
			form.file_type = ''
			form.group_ids = []
			form.overwrite = 0
			form.default_active = 1
			form.status = 1
		}
	},
	onConfirm: async () => {
		await validateForm()
		await importSubscribers(toRaw(form))
		const state = modalApi.getState<{ refresh: () => void }>()
		state?.refresh()
	},
})
</script>
