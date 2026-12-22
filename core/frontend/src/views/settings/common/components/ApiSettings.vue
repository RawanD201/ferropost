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
import { confirm } from '@/utils'
import { useCopy } from '@/hooks/useCopy'
import { setApiDocEnabled } from '@/api/modules/settings/common'
import { useSettingsConfig } from '../hooks/useSettingsConfig'
import SettingRow from './SettingRow.vue'

const { t } = useI18n()

const { copyText } = useCopy()

const { config, loadConfig } = useSettingsConfig()

const api = computed(() => config.value.api_doc_swagger)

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
