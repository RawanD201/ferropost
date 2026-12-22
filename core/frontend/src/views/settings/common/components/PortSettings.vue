<template>
	<setting-row :title="t('settings.common.system.port')" :help="t('settings.common.system.portHelp')">
		<n-input-number
			v-model:value="port"
			class="w-140px"
			:min="1"
			:max="65535"
			:validator="Number.isInteger"
			:show-button="false"
			:input-props="{ 'aria-label': t('settings.common.system.port') }">
		</n-input-number>
		<div v-if="command" class="mt-12px">
			<p class="hint mb-6px">{{ t('settings.common.runOnServer') }}</p>
			<bt-code :code="command"></bt-code>
		</div>
	</setting-row>
</template>

<script lang="ts" setup>
import { useSettingsConfig } from '../hooks/useSettingsConfig'
import SettingRow from './SettingRow.vue'

const { t } = useI18n()

const { config } = useSettingsConfig()

const port = ref<number | null>(config.value.manage_ports.https || null)

// Published ports only change when the containers are made anew, on the server
const command = computed(() => {
	const { https, command_https } = config.value.manage_ports
	if (!port.value || port.value === https) return ''
	return command_https.replace(/PORT/g, `${port.value}`)
})
</script>
