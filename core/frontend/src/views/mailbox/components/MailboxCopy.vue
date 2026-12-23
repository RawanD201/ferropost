<template>
	<modal
		:title="t('mailbox.copy.title')"
		:width="560"
		:footer="!running"
		:confirm-text="t('mailbox.copy.start')">
		<p class="help">{{ t('mailbox.copy.help', { mailbox }) }}</p>
		<div v-if="last" class="status" role="status">
			<div class="flex items-start gap-8px">
				<i :class="view.icon" class="mt-2px flex-shrink-0"></i>
				<div class="flex-1 min-w-0">
					<div class="font-500">{{ view.text }}</div>
					<div class="text-desc break-anywhere">{{ last.login }} · {{ last.host }}</div>
				</div>
				<n-button v-if="running" size="small" @click="handleStop">
					{{ t('mailbox.copy.stop') }}
				</n-button>
			</div>
			<n-progress
				v-if="last.state === 'running' && last.total > 0"
				class="mt-12px"
				type="line"
				:show-indicator="false"
				:percentage="percent">
			</n-progress>
			<p v-if="last.detail" class="note break-anywhere">
				{{ t('mailbox.copy.detail', { text: last.detail }) }}
			</p>
			<p v-if="last.skipped" class="note">
				{{ t('mailbox.copy.skipped', { count: last.skipped }) }}
			</p>
			<p v-if="running" class="note">{{ t('mailbox.copy.background') }}</p>
		</div>
		<bt-form v-if="!running" ref="formRef" :model="form" :rules="rules">
			<div class="grid grid-cols-[1fr_120px] gap-16px">
				<n-form-item :label="t('smtp.form.server')" path="host">
					<n-input
						v-model:value="form.host"
						placeholder="imap.example.com"
						:input-props="{ autocapitalize: 'off', spellcheck: false }">
					</n-input>
				</n-form-item>
				<n-form-item :label="t('smtp.form.port')" path="port">
					<n-input-number
						v-model:value="form.port"
						class="flex-1"
						:show-button="false"
						:min="1"
						:max="65535">
					</n-input-number>
				</n-form-item>
			</div>
			<n-form-item :label="t('mailbox.copy.security')" path="security">
				<n-select
					v-model:value="form.security"
					:options="securityOptions"
					@update:value="onUpdateSecurity">
				</n-select>
			</n-form-item>
			<div class="grid grid-cols-2 gap-16px lt-sm:grid-cols-1 lt-sm:gap-0">
				<n-form-item :label="t('mailbox.copy.username')" path="username">
					<n-input
						v-model:value="form.username"
						:placeholder="mailbox"
						:input-props="{ autocomplete: 'off', autocapitalize: 'off', spellcheck: false }">
					</n-input>
				</n-form-item>
				<n-form-item :label="t('mailbox.copy.password')" path="password">
					<n-input
						v-model:value="form.password"
						type="password"
						show-password-on="click"
						placeholder=""
						:input-props="{ autocomplete: 'new-password' }">
					</n-input>
				</n-form-item>
			</div>
			<p class="mb-16px text-12px text-desc">{{ t('mailbox.copy.passwordHelp') }}</p>
			<n-form-item :show-label="false" :show-feedback="false" path="any_certificate">
				<n-checkbox v-model:checked="form.any_certificate">
					{{ t('smtp.form.skipTlsVerify') }}
				</n-checkbox>
			</n-form-item>
		</bt-form>
	</modal>
</template>

<script lang="ts" setup>
import { FormRules } from 'naive-ui'
import { getByteUnit, isObject } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { copyMail, getMailCopy, stopMailCopy } from '@/api/modules/mailbox'
import { isRunning, usualPort } from '../copy'
import type { CopySecurity, MailCopy } from '../interface'

const { t } = useI18n()

const mailbox = ref('')

const last = ref<MailCopy | null>(null)

const running = computed(() => isRunning(last.value))

const percent = computed(() => {
	const { copied = 0, skipped = 0, total = 0 } = last.value ?? {}
	return total > 0 ? Math.min(100, Math.floor(((copied + skipped) / total) * 100)) : 0
})

const problems: Record<string, string> = {
	unreachable: 'mailbox.copy.problem.unreachable',
	certificate: 'mailbox.copy.problem.certificate',
	login: 'mailbox.copy.problem.login',
	full: 'mailbox.copy.problem.full',
	other: 'mailbox.copy.problem.other',
}

const view = computed(() => {
	const { state, problem = '', copied = 0, total = 0, bytes = 0 } = last.value ?? {}
	switch (state) {
		case 'waiting':
			return { icon: 'i-lucide-clock text-info', text: t('mailbox.copy.state.waiting') }
		case 'running':
			return {
				icon: 'i-lucide-loader-circle animate-spin',
				text: total
					? t('mailbox.copy.state.running', { copied, total })
					: t('mailbox.copy.state.looking'),
			}
		case 'done':
			return {
				icon: 'i-lucide-circle-check text-success',
				text: copied
					? t('mailbox.copy.state.done', { count: copied })
					: t('mailbox.copy.state.nothing'),
			}
		case 'failed':
			return {
				icon: 'i-lucide-circle-alert text-error',
				text: t(problems[problem] ?? problems.other, { size: getByteUnit(bytes) }),
			}
		default:
			return {
				icon: 'i-lucide-circle-pause text-warning',
				text: t('mailbox.copy.state.stopped', { copied, total }),
			}
	}
})

const formRef = useTemplateRef('formRef')

const form = reactive({
	host: '',
	port: 993 as number | null,
	security: 'tls' as CopySecurity,
	username: '',
	password: '',
	any_certificate: false,
})

const securityOptions = [
	{ label: 'SSL/TLS', value: 'tls' },
	{ label: 'STARTTLS', value: 'starttls' },
]

// The port follows, unless someone chose their own
const onUpdateSecurity = (security: CopySecurity) => {
	const other = security === 'tls' ? 'starttls' : 'tls'
	if (!form.port || form.port === usualPort(other)) form.port = usualPort(security)
}

const needed = (key: 'host' | 'port' | 'password', message: string) => ({
	required: true,
	trigger: 'blur',
	validator: () => (form[key] ? true : new Error(t(message))),
})

const rules: FormRules = {
	host: needed('host', 'smtp.form.validation.serverRequired'),
	port: needed('port', 'smtp.form.validation.portRequired'),
	password: needed('password', 'login.validation.passwordRequired'),
}

let timer: number | undefined

const load = async () => {
	window.clearTimeout(timer)
	const address = mailbox.value
	try {
		const res = await getMailCopy(address)
		if (address !== mailbox.value) return
		last.value = isObject<MailCopy>(res) ? res : null
	} finally {
		// Also after a lost connection: the copy goes on without this page
		if (address && address === mailbox.value && running.value) {
			timer = window.setTimeout(load, 2000)
		}
	}
}

const handleStop = async () => {
	await stopMailCopy(mailbox.value)
	await load()
}

const leave = () => {
	window.clearTimeout(timer)
	mailbox.value = ''
	last.value = null
	form.password = ''
}

const [Modal, modalApi] = useModal({
	onChangeState: async isOpen => {
		if (!isOpen) {
			leave()
			return
		}
		mailbox.value = modalApi.getState<{ mailbox: string }>().mailbox
		Object.assign(form, {
			host: '',
			port: 993,
			security: 'tls',
			username: '',
			password: '',
			any_certificate: false,
		})
		await load()
		if (last.value) {
			form.host = last.value.host
			form.port = last.value.port
			form.security = last.value.security
			form.username = last.value.login
		}
	},
	onConfirm: async () => {
		await formRef.value?.validate()
		await copyMail({
			...form,
			mailbox: mailbox.value,
			host: form.host.trim(),
			username: form.username.trim() || mailbox.value,
		})
		form.password = ''
		await load()
		return false
	},
})

onBeforeUnmount(leave)
</script>

<style lang="scss" scoped>
.help {
	padding: 4px 0 16px;
	line-height: 20px;
	color: var(--color-text-2);
}

.status {
	margin-bottom: 20px;
	padding: 12px 16px;
	border: 1px solid var(--color-border-1);
	border-radius: 6px;
	line-height: 20px;
}

.note {
	margin-top: 8px;
	color: var(--color-text-2);
}

.break-anywhere {
	overflow-wrap: anywhere;
}
</style>
