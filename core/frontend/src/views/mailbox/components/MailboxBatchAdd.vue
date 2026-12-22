<template>
	<bt-modal
		v-model:show="show"
		:title="$t('mailbox.form.batchAddTitle')"
		:width="520"
		:confirm-text="t('mailbox.actions.batchAdd')"
		@confirm="onConfirm">
		<bt-form ref="formRef" class="pt-8px" :model="form" :rules="rules">
			<n-form-item :label="$t('mailbox.form.domain')" path="domain">
				<domain-select v-model:value="form.domain" class="flex-1" :is-all="false" :disabled="false">
				</domain-select>
			</n-form-item>
			<n-form-item :label="$t('mailbox.form.prefix')" path="prefix">
				<div class="flex-1">
					<n-input v-model:value="form.prefix" placeholder="user"></n-input>
					<p class="mt-6px text-12px text-desc">{{ $t('mailbox.form.prefixHelp') }}</p>
				</div>
			</n-form-item>
			<n-form-item :label="$t('mailbox.form.count')" path="count">
				<n-input-number v-model:value="form.count" class="flex-1" :min="1" :show-button="false">
				</n-input-number>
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
		</bt-form>
	</bt-modal>
</template>

<script lang="ts" setup>
import { FormRules } from 'naive-ui'
import { createBatchMailbox } from '@/api/modules/mailbox'
import type { CreatedMailbox } from '../interface'
import { toBytes } from '@/views/domain/quota'

import QuotaInput from '@/views/domain/components/QuotaInput.vue'
import DomainSelect from './DomainSelect.vue'

const emit = defineEmits<{
	refresh: []
	created: [rows: CreatedMailbox[]]
}>()

const { t } = useI18n()

const show = ref(false)

const formRef = useTemplateRef('formRef')

const form = reactive({
	domain: null as string | null,
	prefix: '',
	count: 10,
	quota: toBytes(5, 'GB'),
	quota_active: 1,
})

const rules: FormRules = {
	domain: {
		trigger: 'change',
		required: true,
		validator: () => {
			if (!form.domain) {
				return new Error(t('mailbox.validation.domainRequired'))
			}
			return true
		},
	},
	prefix: {
		trigger: 'blur',
		required: true,
		validator: () => {
			if (form.prefix.trim().length < 1) {
				return new Error(t('mailbox.validation.prefixRequired'))
			}
			return true
		},
	},
	count: {
		trigger: 'blur',
		required: true,
		validator: () => {
			if (form.count < 1) {
				return new Error(t('mailbox.validation.countRequired'))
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
}

const onConfirm = async () => {
	await formRef.value?.validate()
	const res = await createBatchMailbox(getParams())
	emit('refresh')
	emit('created', res as unknown as CreatedMailbox[])
}

const getParams = () => {
	return {
		domain: form.domain || '',
		quota: form.quota,
		prefix: form.prefix,
		count: form.count,
		quota_active: form.quota_active,
	}
}

const open = () => {
	resetForm()
	show.value = true
}

const resetForm = () => {
	form.domain = null
	form.prefix = ''
	form.count = 10
	form.quota = toBytes(5, 'GB')
	form.quota_active = 1
}

defineExpose({
	open,
})
</script>
