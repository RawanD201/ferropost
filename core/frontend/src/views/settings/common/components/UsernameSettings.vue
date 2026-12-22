<template>
	<setting-row :title="t('settings.common.security.username')" :help="t('settings.common.security.usernameHelp')">
		<setting-text
			v-model:value="draft"
			:label="t('settings.common.security.username')"
			:hint="t('settings.common.security.usernameRule')"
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

const { draft, changed } = useDraft(() => config.value.admin_username)

const error = computed(() =>
	changed.value && !/^\w{4,32}$/.test(draft.value.trim()) ? t('settings.common.security.usernameRule') : ''
)

const handleSave = async () => {
	await setSystemConfigKey({ key: 'admin_username', value: draft.value.trim() })
	loadConfig()
}
</script>
