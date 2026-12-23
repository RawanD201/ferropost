<template>
	<setting-row :title="t('settings.common.cleanup.title')" :help="t('settings.common.cleanup.help')">
		<form class="fields" @submit.prevent="handleSave">
			<label v-for="folder in folders" :key="folder" class="folder">
				<span>{{ t(`settings.common.cleanup.${folder}`) }}</span>
				<n-select
					v-model:value="draft[folder]"
					class="w-180px"
					:options="options(folder)"
					:input-props="{ 'aria-label': t(`settings.common.cleanup.${folder}`) }">
				</n-select>
			</label>
			<div>
				<n-button attr-type="submit" :type="changed ? 'primary' : 'default'" :disabled="!changed">
					{{ t('common.actions.save') }}
				</n-button>
			</div>
		</form>
	</setting-row>
</template>

<script lang="ts" setup>
import { confirm } from '@/utils'
import { setMailCleanup } from '@/api/modules/settings/common'
import { useSettingsConfig } from '../hooks/useSettingsConfig'
import SettingRow from './SettingRow.vue'

const { t } = useI18n()

const { config, loadConfig } = useSettingsConfig()

const folders = ['trash_days', 'junk_days'] as const

type Folder = (typeof folders)[number]

const draft = reactive({ ...config.value.mail_cleanup })

const saved = (folder: Folder) => config.value.mail_cleanup[folder]

const changed = computed(() => folders.some(folder => draft[folder] !== saved(folder)))

// A value set through the API is offered too
const options = (folder: Folder) =>
	[...new Set([7, 14, 30, 60, 90, 365, saved(folder), 0])]
		.sort((a, b) => (a || Infinity) - (b || Infinity))
		.map(value => ({
			label: value
				? t('settings.common.cleanup.days', { n: value })
				: t('settings.common.cleanup.never'),
			value,
		}))

const save = async () => {
	await setMailCleanup({ ...draft })
	loadConfig()
}

/** Whether mail that stays today is deleted after saving */
const deletesMore = () =>
	folders.some(folder => draft[folder] > 0 && (!saved(folder) || draft[folder] < saved(folder)))

const handleSave = () => {
	if (!changed.value) return
	if (!deletesMore()) return save()
	confirm({
		title: t('settings.common.cleanup.confirmTitle'),
		content: t('settings.common.cleanup.confirm'),
		confirmText: t('common.actions.save'),
		confirmType: 'error',
		onConfirm: save,
	})
}
</script>

<style lang="scss" scoped>
.fields {
	display: flex;
	flex-direction: column;
	gap: 12px;
}

.folder {
	display: flex;
	align-items: center;
	justify-content: space-between;
	gap: 16px;
	max-width: 360px;
}
</style>
