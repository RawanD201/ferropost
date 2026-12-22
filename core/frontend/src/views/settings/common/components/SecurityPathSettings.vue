<template>
	<setting-row :title="t('settings.common.security.path')" :help="t('settings.common.security.pathHelp')">
		<setting-text
			v-model:value="draft"
			:label="t('settings.common.security.path')"
			:placeholder="t('settings.common.security.pathPlaceholder')"
			:hint="t('settings.common.security.pathRule')"
			:error="error"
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

const { draft, changed } = useDraft(() => config.value.safe_path)

const error = computed(() =>
	changed.value && !/^\/?[\w-]{1,64}\/?$/.test(draft.value.trim()) ? t('settings.common.security.pathRule') : ''
)

const handleSave = async () => {
	await setSystemConfigKey({ key: 'safe_path', value: draft.value.trim() })
	loadConfig()
}
</script>
