<template>
	<modal :title="t('domain.form.addTitle')" :width="600" :confirm-text="t('domain.addDomain')">
		<bt-form ref="formRef" class="domain-form" :model="form" :rules="rules">
			<n-form-item path="domain" :label="t('domain.form.domain')">
				<n-input
					v-model:value="form.domain"
					placeholder="example.com"
					:input-props="{ autocapitalize: 'off', spellcheck: false }"
					@update:value="syncToUrls">
				</n-input>
			</n-form-item>
			<n-form-item path="hostname" :label="t('domain.form.hostname')">
				<div class="flex-1">
					<n-input
						v-model:value="form.hostname"
						:placeholder="`mail.${form.domain.trim() || 'example.com'}`"
						:input-props="{ autocapitalize: 'off', spellcheck: false }">
					</n-input>
					<p class="help">{{ t('domain.form.tips.dnsSetup') }}</p>
				</div>
			</n-form-item>
			<div class="grid grid-cols-2 gap-16px">
				<n-form-item :label="t('domain.form.quota')">
					<quota-input v-model:value="form.quota"></quota-input>
				</n-form-item>
				<n-form-item :label="t('domain.form.mailboxCount')">
					<n-input-number
						v-model:value="form.mailboxes"
						class="flex-1"
						:min="1"
						:show-button="false">
					</n-input-number>
				</n-form-item>
			</div>

			<bt-more :title="t('domain.form.more')">
				<n-form-item :show-label="false">
					<div class="flex-1">
						<n-checkbox v-model:checked="form.sendOnly">
							{{ t('domain.form.sendOnly') }}
						</n-checkbox>
						<p class="help">{{ t('domain.form.sendOnlyHelp') }}</p>
					</div>
				</n-form-item>
				<n-form-item :label="t('domain.form.globalCatch')">
					<n-input
						v-model:value="form.email"
						:placeholder="t('domain.form.globalCatchPlaceholder')">
					</n-input>
				</n-form-item>
				<n-form-item :label="t('domain.form.dedicatedIp')">
					<div class="flex-1">
						<div class="flex gap-12px">
							<n-input v-model:value="form.outbound_ip" :placeholder="t('domain.form.notSet')">
							</n-input>
							<n-button @click="onTestConnection">
								{{ t('domain.form.testConnection') }}
							</n-button>
						</div>
						<p class="help">{{ t('domain.form.dedicatedIpHelp') }}</p>
					</div>
				</n-form-item>
			</bt-more>

			<bt-more :title="t('domain.form.createBrandInfo')">
				<p class="mb-12px text-default leading-20px">{{ t('domain.form.modelDescription') }}</p>
				<n-alert v-if="!aiConfigurationStatus" class="mb-16px" type="warning" :show-icon="false">
					<div class="flex items-center justify-between gap-16px">
						<span>{{ t('domain.form.modelNotice') }}</span>
						<n-button size="small" @click="goIntegrate">
							{{ t('domain.form.integrateImmediately') }}
						</n-button>
					</div>
				</n-alert>
				<template v-else>
					<n-form-item :show-feedback="false" :show-label="false" class="mb-12px">
						<n-checkbox v-model:checked="initAi">
							{{ t('domain.form.createBrandFrom') }}
						</n-checkbox>
					</n-form-item>
					<n-form-item :show-label="false">
						<n-input
							v-model:value="urls[0]"
							:aria-label="t('domain.form.specifyDomain')"
							:placeholder="t('domain.form.urlsPlacement')"
							:disabled="!initAi">
						</n-input>
					</n-form-item>
				</template>
			</bt-more>
		</bt-form>
	</modal>

	<WaitAndCheckDomainStatus ref="waitAndCheckDomainStatusRef" />
</template>

<script lang="ts" setup>
import { FormRules } from 'naive-ui'
import { useGlobalStore } from '@/store'
import { Message } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import {
	createDomain,
	initAiConfiguration,
	checkAiConfiguration,
	testConnection,
} from '@/api/modules/domain'
import { toBytes } from '../quota'

import QuotaInput from './QuotaInput.vue'
import WaitAndCheckDomainStatus from './WaitAndCheckDomainStatus.vue'

const { t } = useI18n()

const router = useRouter()

const waitAndCheckDomainStatusRef = ref<InstanceType<typeof WaitAndCheckDomainStatus>>()

const globalStore = useGlobalStore()

const aiConfigurationStatus = ref(false)

const formRef = useTemplateRef('formRef')

const initAi = ref(false)

const urls = ref(['https://'])

const defaults = () => ({
	domain: '',
	hostname: '',
	quota: toBytes(5, 'GB'),
	mailboxes: 50,
	outbound_ip: '',
	email: '',
	sendOnly: false,
})

const form = reactive(defaults())

const rules: FormRules = {
	domain: {
		required: true,
		trigger: ['blur', 'input'],
		validator: () => {
			if (form.domain.trim() === '') {
				return new Error(t('domain.form.validation.domainRequired'))
			}
			return true
		},
	},
}

/** The website follows the domain, keeping http:// when it was typed */
const syncToUrls = (domain: string) => {
	const protocol = urls.value[0].startsWith('http://') ? 'http://' : 'https://'
	urls.value[0] = protocol + domain
}

const onTestConnection = async () => {
	if (form.domain === '') {
		Message.error(t('domain.form.validation.domainInputRequired'))
		return
	}
	if (form.outbound_ip === '') {
		Message.error(t('domain.form.validation.dedicatedIpRequired'))
		return
	}
	await testConnection({
		domain: form.domain,
		outbound_ip: form.outbound_ip,
	})
}

const [Modal, modalApi] = useModal({
	onChangeState: async isOpen => {
		if (!isOpen) return
		Object.assign(form, defaults())
		urls.value = ['https://']
		initAi.value = false
		const res = (await checkAiConfiguration()) as { is_configured?: boolean } | undefined
		aiConfigurationStatus.value = !!res?.is_configured
	},
	onConfirm: async () => {
		await formRef.value?.validate()
		await createDomain({
			domain: form.domain,
			quota: form.quota,
			mailboxes: form.mailboxes,
			email: form.email,
			urls: urls.value,
			hasbrandinfo: Number(initAi.value),
			outbound_ip: form.outbound_ip,
			hostname: form.hostname,
			receives_mail: Number(!form.sendOnly),
		})
		modalApi.getState<{ refresh: () => void }>().refresh()

		globalStore.domainSource = ''
		if (!initAi.value) return
		// The domain exists now, so the dialog closes even if this fails
		try {
			await initAiConfiguration({ domain: form.domain, urls: urls.value })
			waitAndCheckDomainStatusRef.value?.open(form.domain)
		} catch (error) {
			console.warn(error)
		}
	},
})

const goIntegrate = () => {
	router.push({ name: 'AiModel' })
}
</script>

<style lang="scss" scoped>
.domain-form {
	padding-top: 12px;
}

.help {
	margin: 6px 0 0;
	font-size: 12px;
	line-height: 18px;
	color: var(--color-text-3);
}
</style>
