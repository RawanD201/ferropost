<template>
	<setting-row :title="t('settings.common.retention.title')">
		<template #help>
			<i18n-t scope="global" keypath="settings.common.retention.help">
				<template #command><code>docker compose up -d</code></template>
			</i18n-t>
		</template>
		<div class="flex gap-8px">
			<n-input-number
				v-model:value="days"
				class="w-140px"
				:min="1"
				:max="3650"
				:validator="Number.isInteger"
				:show-button="false"
				placeholder=""
				:input-props="{ 'aria-label': t('settings.common.retention.title') }">
				<template #suffix>{{ t('settings.common.retention.day') }}</template>
			</n-input-number>
			<n-button :type="changed ? 'primary' : 'default'" :disabled="!changed" @click="handleSave">
				{{ t('common.actions.save') }}
			</n-button>
		</div>
	</setting-row>
</template>

<script lang="ts" setup>
import { setSystemConfigKey } from '@/api/modules/settings/common'
import { useSettingsConfig } from '../hooks/useSettingsConfig'
import SettingRow from './SettingRow.vue'

const { t } = useI18n()

const { config, loadConfig } = useSettingsConfig()

const days = ref<number | null>(config.value.retention_days || null)

const changed = computed(() => !!days.value && days.value !== config.value.retention_days)

const handleSave = async () => {
	await setSystemConfigKey({ key: 'retention_days', value: `${days.value}` })
	loadConfig()
}
</script>
