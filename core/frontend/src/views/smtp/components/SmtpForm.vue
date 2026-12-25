<template>
	<modal
		:title="title"
		:width="560"
		:confirm-text="isEdit ? $t('common.actions.save') : $t('smtp.add')">
		<bt-form ref="formRef" :model="form" :rules="rules" class="smtp-form">
			<n-form-item :label="$t('smtp.form.remark')" path="remark">
				<n-input v-model:value="form.remark" placeholder=""></n-input>
			</n-form-item>
			<n-form-item :label="$t('smtp.form.domain')" path="sender_domains">
				<div class="flex-1 min-w-0">
					<n-select
						v-model:value="form.sender_domains"
						multiple
						max-tag-count="responsive"
						:placeholder="$t('mailbox.domain.selectPlaceholder')"
						:options="domainOptions">
					</n-select>
					<p class="mt-6px text-12px text-desc">{{ $t('smtp.form.domainHelp') }}</p>
				</div>
			</n-form-item>
			<div class="grid grid-cols-[1fr_120px] gap-16px">
				<n-form-item :label="$t('smtp.form.server')" path="relay_host">
					<n-input
						v-model:value="form.relay_host"
						placeholder="smtp.example.com"
						:input-props="{ autocapitalize: 'off', spellcheck: false }">
					</n-input>
				</n-form-item>
				<n-form-item :label="$t('smtp.form.port')" path="relay_port">
					<n-input-number
						v-model:value="form.relay_port"
						class="flex-1"
						:show-button="false"
						:min="1"
						:max="65535">
					</n-input-number>
				</n-form-item>
			</div>
			<div class="grid grid-cols-2 gap-16px">
				<n-form-item :label="$t('smtp.form.username')" path="auth_user">
					<n-input
						v-model:value="form.auth_user"
						placeholder=""
						:input-props="{ autocomplete: 'off' }">
					</n-input>
				</n-form-item>
				<n-form-item :label="$t('smtp.form.password')" path="auth_password">
					<n-input
						v-model:value="form.auth_password"
						class="password-input"
						type="password"
						show-password-on="click"
						:placeholder="isEdit ? $t('mailbox.form.passwordKeep') : ''"
						:input-props="{ autocomplete: 'new-password' }">
					</n-input>
				</n-form-item>
			</div>
			<bt-more :title="$t('smtp.form.advancedFeatures')">
				<div class="grid grid-cols-2 gap-16px">
					<n-form-item :label="$t('smtp.form.authMethod')" path="auth_method">
						<n-select
							v-model:value="form.auth_method"
							:placeholder="$t('smtp.form.authAutomatic')"
							:options="authMethodOptions">
						</n-select>
					</n-form-item>
					<n-form-item :label="$t('smtp.form.heloName')" path="helo_name">
						<n-input v-model:value="form.helo_name" placeholder="mail.example.com"></n-input>
					</n-form-item>
				</div>
				<n-form-item :show-label="false" path="skip_tls_verify">
					<n-checkbox
						v-model:checked="form.skip_tls_verify"
						:checked-value="1"
						:unchecked-value="0">
						{{ $t('smtp.form.skipTlsVerify') }}
					</n-checkbox>
				</n-form-item>
			</bt-more>
		</bt-form>
		<template #footer-left>
			<n-button @click="onTest">{{ $t('smtp.form.testConnection') }}</n-button>
		</template>
	</modal>
</template>

<script lang="ts" setup>
import { FormRules, SelectOption } from 'naive-ui'
import { getNumber, isArray } from '@/utils'
import { addSmtp, editSmtp, getUnbindDomains, testSmtp } from '@/api/modules/smtp'
import { useModal } from '@/hooks/modal/useModal'
import type { SmtpService } from '../types/base'

const { t } = useI18n()

const isEdit = ref(false)

const title = computed(() => {
	return isEdit.value ? t('smtp.form.editTitle') : t('smtp.form.addTitle')
})

const id = ref(0)

const formRef = useTemplateRef('formRef')

const form = reactive({
	rtype: 'custom',
	smtp_name: '',
	sender_domains: [] as string[],
	relay_host: '',
	relay_port: 587,
	auth_user: '',
	auth_password: '',
	remark: '',
	active: 1,
	auth_method: null as string | null,
	skip_tls_verify: 0,
	helo_name: '',
})

const rules: FormRules = {
	smtp_name: {
		required: true,
		message: t('smtp.form.validation.nameRequired'),
		trigger: ['blur', 'input'],
	},
	relay_host: {
		required: true,
		message: t('smtp.form.validation.serverRequired'),
		trigger: ['blur', 'input'],
	},
	relay_port: {
		required: true,
		trigger: ['blur', 'input'],
		validator: (rule, value) => {
			if (!value) {
				return new Error(t('smtp.form.validation.portRequired'))
			}
			return true
		},
	},
}

const domainOptions = ref<SelectOption[]>([])

const authMethodOptions: SelectOption[] = [
	{ label: 'LOGIN', value: 'LOGIN' },
	{ label: 'PLAIN', value: 'PLAIN' },
	{ label: 'CRAM-MD5', value: 'CRAM-MD5' },
	{ label: 'NONE', value: 'NONE' },
]

const getDomainList = async () => {
	const res = await getUnbindDomains()
	if (isArray<{ domain: string; is_bound: boolean }>(res)) {
		domainOptions.value = res.map(item => {
			return {
				label: `${item.domain}${!form.sender_domains.includes(item.domain) && item.is_bound ? ` ${t('smtp.form.bind')}` : ''}`,
				value: item.domain,
				disabled: !form.sender_domains.includes(item.domain) && item.is_bound,
			}
		})
	}
}

const typeMap = {
	gmail: {
		smtp_name: 'Gmail',
		relay_host: 'smtp.gmail.com',
		relay_port: 587,
		username: '',
		password: '',
		remark: 'Gmail',
	},
	mailgun: {
		smtp_name: 'Mailgun',
		relay_host: 'smtp.mailgun.org',
		relay_port: 587,
		username: '',
		password: '',
		remark: 'Mailgun',
	},
	aws: {
		smtp_name: 'AWS SES',
		relay_host: 'email-smtp.us-east-1.amazonaws.com',
		relay_port: 587,
		username: '',
		password: '',
		remark: 'AWS SES',
	},
	sendgrid: {
		smtp_name: 'SendGrid',
		relay_host: 'smtp.sendgrid.net',
		relay_port: 587,
		username: 'apikey',
		password: '',
		remark: 'SendGrid',
	},
	brevo: {
		smtp_name: 'Brevo',
		relay_host: 'smtp-relay.brevo.com',
		relay_port: 587,
		username: '',
		password: '',
		remark: 'Brevo',
	},
	resend: {
		smtp_name: 'Resend',
		relay_host: 'smtp.resend.com',
		relay_port: 587,
		username: 'resend',
		password: '',
		remark: 'Resend',
	},
	postmark: {
		smtp_name: 'Postmark',
		relay_host: 'smtp.postmarkapp.com',
		relay_port: 587,
		username: '',
		password: '',
		remark: 'Postmark',
	},
	custom: {
		smtp_name: 'Custom SMTP Relay',
		relay_host: '',
		relay_port: 587,
		username: '',
		password: '',
		remark: 'Custom SMTP Relay',
	},
}

const generateForm = () => {
	const data = typeMap[form.rtype as keyof typeof typeMap]
	if (data) {
		form.smtp_name = data.smtp_name
		form.relay_host = data.relay_host
		form.relay_port = data.relay_port
		form.auth_user = data.username
		form.auth_password = data.password
		form.remark = data.remark
	}
}

const resetForm = () => {
	id.value = 0

	form.smtp_name = ''
	form.sender_domains = []
	form.relay_host = ''
	form.relay_port = 587
	form.auth_user = ''
	form.auth_password = ''
	form.remark = ''
	form.active = 1
	form.skip_tls_verify = 0
	form.auth_method = null
	form.helo_name = ''
}

const onTest = async () => {
	await formRef.value?.validate()
	await testSmtp({
		sender_domains: form.sender_domains,
		relay_host: form.relay_host,
		relay_port: form.relay_port,
		auth_user: form.auth_user,
		auth_password: form.auth_password,
		skip_tls_verify: form.skip_tls_verify,
	})
}

const getParams = () => {
	return {
		rtype: form.rtype,
		smtp_name: form.smtp_name,
		sender_domains: form.sender_domains,
		relay_host: form.relay_host,
		relay_port: form.relay_port,
		auth_user: form.auth_user,
		auth_password: form.auth_password,
		remark: form.remark,
		active: form.active,
		skip_tls_verify: form.skip_tls_verify,
		auth_method: form.auth_method || '',
		helo_name: form.helo_name,
	}
}

const [Modal, modalApi] = useModal({
	onChangeState: isOpen => {
		if (isOpen) {
			getDomainList()

			const state = modalApi.getState<{ isEdit: boolean; type: string; row: SmtpService | null }>()
			form.rtype = state.type
			isEdit.value = state.isEdit
			generateForm()

			if (state.row) {
				const { row } = state
				id.value = row.id
				form.rtype = row.rtype
				form.smtp_name = row.smtp_name
				form.sender_domains = [...row.sender_domains]
				form.relay_host = row.relay_host
				form.relay_port = getNumber(row.relay_port)
				form.auth_user = row.auth_user
				form.auth_password = row.auth_password
				form.remark = row.remark
				form.active = row.active
				form.skip_tls_verify = row.skip_tls_verify
				// NONE belongs to a relay without login; a login added later needs a method
				form.auth_method = row.auth_method === 'NONE' ? null : row.auth_method || null
				form.helo_name = row.helo_name
			}
		} else {
			resetForm()
		}
	},
	onConfirm: async () => {
		await formRef.value?.validate()
		const params = getParams()
		if (isEdit.value) {
			await editSmtp({ ...params, id: id.value })
		} else {
			await addSmtp(params)
		}
		const state = modalApi.getState<{ refresh: Function }>()
		state.refresh()
	},
})
</script>

<style lang="scss" scoped>
.smtp-form {
	padding-top: 12px;
}
</style>
