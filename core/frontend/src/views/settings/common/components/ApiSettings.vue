<template>
	<setting-row :title="t('settings.common.api.title')" :help="t('settings.common.api.description')">
		<div class="mb-6px">{{ t('settings.common.api.token') }}</div>
		<div v-if="api.api_token" class="flex gap-8px">
			<n-input
				class="font-mono"
				type="password"
				show-password-on="click"
				readonly
				:value="api.api_token"
				:input-props="{ autocomplete: 'off', 'aria-label': t('settings.common.api.token') }">
			</n-input>
			<n-button @click="copyText(api.api_token)">{{ t('common.actions.copy') }}</n-button>
		</div>
		<div v-else class="text-desc">{{ t('settings.common.api.noToken') }}</div>
		<template v-if="api.api_token">
			<div class="mt-6px" :class="expiry.color">{{ expiry.text }}</div>
			<div class="flex flex-wrap items-center gap-8px mt-12px">
				<span>{{ t('settings.common.api.validFor') }}</span>
				<n-select
					v-model:value="days"
					class="w-140px"
					:options="periods"
					:input-props="{ 'aria-label': t('settings.common.api.validFor') }">
				</n-select>
				<n-button @click="handleRenew">{{ t('settings.common.api.renew') }}</n-button>
			</div>
		</template>

		<label class="flex items-center gap-10px mt-20px">
			<n-switch :value="api.api_doc_enabled" @update:value="handleUpdateEnabled"></n-switch>
			{{ t('settings.common.api.enableApi') }}
		</label>
		<div v-if="api.api_doc_enabled" class="docs">
			<span class="text-desc">{{ t('settings.common.api.swaggerUrl') }}</span>
			<a :href="api.swagger_url" target="_blank" rel="noopener">{{ api.swagger_url }}</a>
			<span class="text-desc">{{ t('settings.common.api.apiDocUrl') }}</span>
			<a :href="api.api_doc_url" target="_blank" rel="noopener">{{ api.api_doc_url }}</a>
		</div>
	</setting-row>
</template>

<script lang="ts" setup>
import { confirm, formatTime } from '@/utils'
import { useCopy } from '@/hooks/useCopy'
import { regenerateApiToken, setApiDocEnabled } from '@/api/modules/settings/common'
import { useSettingsConfig } from '../hooks/useSettingsConfig'
import SettingRow from './SettingRow.vue'

const { t } = useI18n()

const { copyText } = useCopy()

const { config, loadConfig } = useSettingsConfig()

const api = computed(() => config.value.api_doc_swagger)

const days = ref(365)

const periods = computed(() => [
	{ label: t('settings.common.statistics.days', { n: 30 }), value: 30 },
	{ label: t('settings.common.statistics.days', { n: 90 }), value: 90 },
	{ label: t('settings.common.statistics.year'), value: 365 },
	{ label: t('settings.common.api.forever'), value: 0 },
])

const SOON = 14 * 86400

const expiry = computed(() => {
	const ends = api.value.api_token_expires
	if (!ends) return { color: 'text-warning', text: t('settings.common.api.never') }
	const date = formatTime(ends, 'yyyy-MM-dd')
	const left = ends - Date.now() / 1000
	if (left <= 0) return { color: 'text-error', text: t('settings.common.api.expired', { date }) }
	if (left < SOON) return { color: 'text-warning', text: t('settings.common.api.endsSoon', { date }) }
	return { color: 'text-desc', text: t('settings.common.api.expires', { date }) }
})

const handleRenew = () => {
	confirm({
		title: t('settings.common.api.renew'),
		content: t('settings.common.api.renewContent'),
		onConfirm: async () => {
			await regenerateApiToken({ days: days.value })
			loadConfig()
		},
	})
}

const handleUpdateEnabled = (enable: boolean) => {
	confirm({
		title: enable ? t('settings.common.api.confirm.enable') : t('settings.common.api.confirm.disable'),
		content: enable
			? t('settings.common.api.confirm.enableContent')
			: t('settings.common.api.confirm.disableContent'),
		onConfirm: async () => {
			await setApiDocEnabled({ api_doc_enabled: enable })
			loadConfig()
		},
	})
}
</script>

<style lang="scss" scoped>
.docs {
	display: grid;
	grid-template-columns: auto minmax(0, 1fr);
	gap: 6px 16px;
	margin-top: 12px;

	a {
		overflow-wrap: anywhere;
	}
}
</style>
