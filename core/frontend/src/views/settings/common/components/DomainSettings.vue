<template>
	<setting-row :title="t('settings.common.network.domain')" :help="t('settings.common.network.domainHelp')">
		<setting-text
			v-model:value="draft"
			:label="t('settings.common.network.domain')"
			:placeholder="t('settings.common.network.domainPlaceholder')"
			:changed="changed"
			@save="handleSave">
		</setting-text>
	</setting-row>
</template>

<script lang="ts" setup>
import { setSystemConfigKey } from '@/api/modules/settings/common'
import { useDraft } from '../hooks/useDraft'
import { useSettingsConfig } from '../hooks/useSettingsConfig'
import SettingRow from './SettingRow.vue'
import SettingText from './SettingText.vue'

const { t } = useI18n()

const { config, loadConfig } = useSettingsConfig()

const { draft, changed } = useDraft(() => config.value.ferropost_hostname)

const handleSave = async () => {
	await setSystemConfigKey({ key: 'ferropost_hostname', value: draft.value.trim() })
	loadConfig()
}
</script>
