<template>
	<setting-row :title="t('settings.common.network.ssl')" :help="t('settings.common.network.sslHelp')">
		<div class="status" :class="{ valid: config.ssl.status }">
			<i :class="config.ssl.status ? 'i-lucide-circle-check' : 'i-lucide-circle-alert'"></i>
			{{ status }}
		</div>
		<div class="flex gap-8px mt-12px">
			<n-button @click="handleRequest">{{ t('settings.common.network.requestCert') }}</n-button>
			<n-button quaternary :aria-expanded="showOwn" @click="showOwn = !showOwn">
				{{ t('settings.common.network.ownCert') }}
				<i class="ml-4px" :class="showOwn ? 'i-lucide-chevron-up' : 'i-lucide-chevron-down'"></i>
			</n-button>
		</div>

		<n-collapse-transition :show="showOwn">
			<div class="pt-16px">
				<label class="block mb-6px" for="ssl-cert">{{ t('settings.common.network.sslCert') }}</label>
				<n-input
					v-model:value="cert"
					class="font-mono"
					type="textarea"
					:rows="6"
					:input-props="{ id: 'ssl-cert', spellcheck: false }"
					placeholder="-----BEGIN CERTIFICATE-----">
				</n-input>
				<label class="block mt-16px mb-6px" for="ssl-key">{{ t('settings.common.network.sslKey') }}</label>
				<n-input
					v-model:value="key"
					class="font-mono"
					type="textarea"
					:rows="6"
					:input-props="{ id: 'ssl-key', spellcheck: false }"
					placeholder="-----BEGIN PRIVATE KEY-----">
				</n-input>
				<p class="hint">{{ t('settings.common.network.keyHelp') }}</p>
				<n-button
					class="mt-12px"
					:type="canSave ? 'primary' : 'default'"
					:disabled="!canSave"
					@click="handleSave">
					{{ t('settings.common.network.saveCert') }}
				</n-button>
			</div>
		</n-collapse-transition>
	</setting-row>
</template>

<script lang="tsx" setup>
import { differenceInDays } from 'date-fns'
import { confirm, formatTime } from '@/utils'
import { applyCert, setSslConfig } from '@/api/modules/settings/common'
import { useSettingsConfig } from '../hooks/useSettingsConfig'
import SettingRow from './SettingRow.vue'

const { t } = useI18n()

const { config, loadConfig } = useSettingsConfig()

const status = computed(() => {
	const { notAfter, status } = config.value.ssl
	if (!notAfter) return t('settings.common.network.certMissing')
	const expires = new Date(notAfter)
	const time = formatTime(expires, 'yyyy-MM-dd')
	if (status) {
		return t('settings.common.network.certValid', { time, days: differenceInDays(expires, new Date()) })
	}
	return expires.getTime() < Date.now()
		? t('settings.common.network.certExpired', { time })
		: t('settings.common.network.certMissing')
})

const showOwn = ref(false)

const cert = ref('')

// The server never sends the key, so it has to be pasted with every change
const key = ref('')

watch(
	() => config.value.ssl.certPem,
	pem => {
		cert.value = pem
	},
	{ immediate: true }
)

const canSave = computed(() => cert.value.trim() !== '' && key.value.trim() !== '')

const handleSave = async () => {
	await setSslConfig({ certPem: cert.value, privateKey: key.value })
	key.value = ''
	showOwn.value = false
	loadConfig()
}

const handleRequest = () => {
	const record = [
		{ label: t('settings.common.network.recordType'), value: 'A' },
		{ label: t('settings.common.network.recordHost'), value: config.value.ferropost_hostname },
		{ label: t('settings.common.network.recordValue'), value: config.value.server_ip },
	]
	confirm({
		title: t('settings.common.network.requestTitle'),
		width: 460,
		confirmText: t('settings.common.network.request'),
		content: () => (
			<div>
				<div class="mb-12px">{t('settings.common.network.requestText')}</div>
				{record.map(item => (
					<div class="flex py-4px">
						<span class="w-80px text-desc">{item.label}</span>
						<span class="font-mono break-all">{item.value || '--'}</span>
					</div>
				))}
			</div>
		),
		onConfirm: async () => {
			await applyCert()
			loadConfig()
		},
	})
}
</script>

<style lang="scss" scoped>
.status {
	display: flex;
	align-items: center;
	gap: 8px;
	color: var(--color-text-1);

	i {
		flex-shrink: 0;
		font-size: 16px;
		color: var(--color-warning-1);
	}

	&.valid i {
		color: var(--color-success-1);
	}
}
</style>
