<template>
	<modal
		:title="title"
		:width="520"
		:confirm-text="isEdit ? t('common.actions.save') : t('mailbox.actions.add')">
		<bt-form ref="formRef" class="pt-12px" :model="form" :rules="rules">
			<n-form-item :label="t('mailbox.form.emailAddress')" path="domain">
				<n-input-group>
					<n-input
						v-model:value="form.local_part"
						class="flex-1"
						placeholder="name"
						:disabled="isEdit"
						:input-props="{ autocapitalize: 'off', spellcheck: false }"
						@update:value="onUpdateLocalPart">
					</n-input>
					<n-input-group-label>@</n-input-group-label>
					<domain-select
						v-model:value="form.domain"
						class="flex-1"
						:is-all="false"
						:disabled="isEdit">
					</domain-select>
				</n-input-group>
			</n-form-item>
			<n-form-item :label="t('mailbox.form.displayName')" path="full_name">
				<n-input v-model:value="form.full_name" placeholder=""></n-input>
			</n-form-item>
			<n-form-item :label="t('mailbox.form.password')" path="password" :show-require-mark="!isEdit">
				<n-input
					v-model:value="form.password"
					:placeholder="
						t(isEdit ? 'mailbox.form.passwordKeep' : 'mailbox.form.passwordPlaceholder')
					">
				</n-input>
			</n-form-item>
			<n-form-item :label="t('mailbox.form.quota')" path="quota">
				<div class="flex-1">
					<n-checkbox v-model:checked="form.quota_active" :checked-value="1" :unchecked-value="0">
						{{ t('mailbox.form.limitStorage') }}
					</n-checkbox>
					<quota-input v-if="form.quota_active" v-model:value="form.quota" class="mt-8px">
					</quota-input>
				</div>
			</n-form-item>
			<n-form-item :label="t('mailbox.form.userType')" path="userType">
				<n-select v-model:value="form.isAdmin" :options="userTypeOptions" />
			</n-form-item>
			<n-form-item :label="t('mailbox.form.status')" :show-feedback="false">
				<n-switch v-model:value="form.active" :checked-value="1" :unchecked-value="0" />
			</n-form-item>
		</bt-form>
	</modal>
</template>

<script lang="ts" setup>
import { FormRules } from 'naive-ui'
import { getRandomPassword } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { createMailbox, updateMailbox } from '@/api/modules/mailbox'
import { toBytes } from '@/views/domain/quota'
import type { MailBox } from '../interface'

import QuotaInput from '@/views/domain/components/QuotaInput.vue'
import DomainSelect from './DomainSelect.vue'

const { t } = useI18n()

const isEdit = ref(false)

const title = computed(() =>
	isEdit.value ? t('mailbox.form.editTitle') : t('mailbox.form.addTitle')
)

const formRef = useTemplateRef('formRef')

const form = reactive({
	quota: toBytes(5, 'GB'),
	isAdmin: 0,
	quota_active: 1,
	full_name: '',
	local_part: '',
	domain: null as string | null,
	password: getRandomPassword(),
	active: 1,
})

const userTypeOptions = [
	{ label: t('mailbox.userType.general'), value: 0 },
	{ label: t('mailbox.userType.admin'), value: 1 },
]

const rules: FormRules = {
	full_name: {
		required: true,
		trigger: 'blur',
		validator: () => {
			if (form.full_name.trim() === '') {
				return new Error(t('mailbox.validation.nameRequired'))
			}
			return true
		},
	},
	domain: {
		trigger: 'blur',
		required: true,
		validator: () => {
			if (form.local_part.trim() === '' || !form.domain) {
				return new Error(t('mailbox.validation.emailRequired'))
			}
			return true
		},
	},
	quota: {
		trigger: 'change',
		validator: () => {
			if (form.quota_active && !form.quota) {
				return new Error(t('mailbox.validation.quotaRequired'))
			}
			return true
		},
	},
	password: {
		trigger: 'blur',
		required: true,
		validator: () => {
			// Editing without a password keeps the current one
			if (isEdit.value && !form.password) return true
			if (form.password.trim().length < 8) {
				return new Error(t('mailbox.validation.passwordLength'))
			}
			if (!/^(?=.*\d)(?=.*[a-z])(?=.*[A-Z]).*$/.test(form.password)) {
				return new Error(t('mailbox.validation.passwordFormat'))
			}
			return true
		},
	},
}

// The name follows the address until someone types their own
let lastLocalPart = ''

const onUpdateLocalPart = (val: string) => {
	if (form.full_name === lastLocalPart) form.full_name = val
	lastLocalPart = val
}

const getParams = () => {
	return {
		full_name: form.full_name,
		local_part: form.local_part,
		domain: form.domain || '',
		password: form.password,
		quota: form.quota,
		isAdmin: form.isAdmin,
		active: form.active,
		quota_active: form.quota_active,
	}
}

const [Modal, modalApi] = useModal({
	onChangeState: isOpen => {
		if (isOpen) {
			const state = modalApi.getState<{ isEdit: boolean; row: MailBox | null }>()
			const { row } = state
			isEdit.value = state.isEdit
			if (row) {
				// Imported and system mailboxes can be without a name
				form.full_name = row.full_name || row.local_part
				form.local_part = row.local_part
				form.domain = row.domain
				form.isAdmin = row.is_admin
				form.active = row.active
				form.password = ''
				form.quota_active = row.quota_active
				form.quota = row.quota
			}
		} else {
			form.full_name = ''
			form.local_part = ''
			form.domain = null
			form.password = getRandomPassword() // Generate a random password by default
			form.quota = toBytes(5, 'GB')
			lastLocalPart = ''
			form.isAdmin = 0
			form.active = 1
			form.quota_active = 1
		}
	},
	onConfirm: async () => {
		await formRef.value?.validate()
		const params = getParams()
		if (isEdit.value) {
			await updateMailbox(params)
		} else {
			await createMailbox(params)
		}
		const state = modalApi.getState<{
			refresh: Function
			created: Function
		}>()
		state.refresh()
		if (!isEdit.value) {
			const username = `${params.local_part}@${params.domain}`
			state.created([{ username, password: params.password }])
		}
	},
})
</script>
