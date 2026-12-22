<template>
	<setting-row :title="t('settings.common.statistics.title')" :help="t('settings.common.statistics.help')">
		<div class="flex gap-8px">
			<n-select
				v-model:value="days"
				class="w-180px"
				:options="options"
				:input-props="{ 'aria-label': t('settings.common.statistics.title') }">
			</n-select>
			<n-button :type="changed ? 'primary' : 'default'" :disabled="!changed" @click="handleSave">
				{{ t('common.actions.save') }}
			</n-button>
		</div>
	</setting-row>
</template>

<script lang="ts" setup>
import { setStatisticsDays } from '@/api/modules/settings/common'
import { useSettingsConfig } from '../hooks/useSettingsConfig'
import SettingRow from './SettingRow.vue'

const { t } = useI18n()

const { config, loadConfig } = useSettingsConfig()

const days = ref(config.value.statistics_days)

const changed = computed(() => days.value !== config.value.statistics_days)

const label = (value: number) => {
	if (value === 0) return t('settings.common.statistics.forever')
	if (value === 365) return t('settings.common.statistics.year')
	if (value % 365 === 0) return t('settings.common.statistics.years', { n: value / 365 })
	return t('settings.common.statistics.days', { n: value })
}

// A value set through the API is offered too
const options = computed(() =>
	[...new Set([90, 180, 365, 730, 1825, config.value.statistics_days, 0])]
		.sort((a, b) => (a || Infinity) - (b || Infinity))
		.map(value => ({ label: label(value), value }))
)

const handleSave = async () => {
	await setStatisticsDays({ days: days.value })
	loadConfig()
}
</script>
