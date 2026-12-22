<template>
	<setting-row :title="t('settings.common.alerts.mail')" :help="t('settings.common.alerts.mailHelp')">
		<div class="flex items-center justify-between gap-16px">
			<label class="flex items-center gap-10px">
				<n-switch
					:value="config.blacklist_config.alert_enabled"
					:loading="saving"
					@update:value="handleUpdate">
				</n-switch>
				{{ t('settings.common.alerts.mailSwitch') }}
			</label>
			<n-button @click="modalApi.open()">{{ t('settings.common.alerts.configure') }}</n-button>
		</div>
		<alert-modal />
	</setting-row>
</template>

<script lang="ts" setup>
import { useModal } from '@/hooks/modal/useModal'
import { setBlacklistAlert } from '@/api/modules/settings/common'
import { useSettingsConfig } from '../hooks/useSettingsConfig'
import AlertMailForm from './AlertMailForm.vue'
import SettingRow from './SettingRow.vue'

const { t } = useI18n()

const { config, loadConfig } = useSettingsConfig()

const saving = ref(false)

const handleUpdate = async (enabled: boolean) => {
	saving.value = true
	try {
		await setBlacklistAlert({ enabled })
		loadConfig()
	} finally {
		saving.value = false
	}
}

const [AlertModal, modalApi] = useModal({
	component: AlertMailForm,
})
</script>
