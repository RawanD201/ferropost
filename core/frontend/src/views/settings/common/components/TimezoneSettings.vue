<template>
	<setting-row :title="t('settings.common.system.timezone')" :help="t('settings.common.system.timezoneHelp')">
		<n-select v-model:value="zone" filterable placeholder="" :loading="loading" :options="options"></n-select>
		<div v-if="command" class="mt-12px">
			<p class="hint mb-6px">{{ t('settings.common.runOnServer') }}</p>
			<bt-code :code="command"></bt-code>
		</div>
	</setting-row>
</template>

<script lang="ts" setup>
import { SelectOption } from 'naive-ui'
import { isObject } from '@/utils'
import { getTimezoneList } from '@/api/modules/settings/common'
import { useSettingsConfig } from '../hooks/useSettingsConfig'
import SettingRow from './SettingRow.vue'

const { t } = useI18n()

const { config } = useSettingsConfig()

const zone = ref(config.value.manage_timezone.timezone || null)

const loading = ref(false)

const options = ref<SelectOption[]>([])

// The time zone only changes when the containers are made anew, on the server
const command = computed(() => {
	const { timezone, command } = config.value.manage_timezone
	if (!zone.value || zone.value === timezone) return ''
	return command.replace(/TIME ZONE/g, zone.value)
})

const getOptions = async () => {
	loading.value = true
	try {
		const res = await getTimezoneList()
		if (isObject<Record<string, string[]>>(res)) {
			options.value = Object.entries(res).flatMap(([region, places]) =>
				places.map(place => ({ label: `${region}/${place}`.replace(/_/g, ' '), value: `${region}/${place}` }))
			)
		}
	} finally {
		loading.value = false
	}
}

getOptions()
</script>
