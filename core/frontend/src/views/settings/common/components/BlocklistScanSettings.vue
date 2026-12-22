<template>
	<setting-row :title="t('settings.common.alerts.scan')" :help="t('settings.common.alerts.scanHelp')">
		<label class="flex items-center gap-10px">
			<n-switch :value="config.blacklist_config.auto_scan_enabled" @update:value="handleUpdate"></n-switch>
			{{ t('settings.common.alerts.scanSwitch') }}
		</label>
	</setting-row>
</template>

<script lang="ts" setup>
import { confirm } from '@/utils'
import { setBlacklistAutoScan } from '@/api/modules/settings/common'
import { useSettingsConfig } from '../hooks/useSettingsConfig'
import SettingRow from './SettingRow.vue'

const { t } = useI18n()

const { config, loadConfig } = useSettingsConfig()

const handleUpdate = (enabled: boolean) => {
	confirm({
		title: enabled ? t('settings.common.alerts.enableTitle') : t('settings.common.alerts.disableTitle'),
		content: enabled ? t('settings.common.alerts.enableContent') : t('settings.common.alerts.disableContent'),
		onConfirm: async () => {
			await setBlacklistAutoScan({ enabled })
			loadConfig()
		},
	})
}
</script>
