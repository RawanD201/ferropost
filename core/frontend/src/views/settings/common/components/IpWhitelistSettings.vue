<template>
	<setting-row :title="t('settings.common.ipWhitelist.title')">
		<template #help>
			<i18n-t keypath="settings.common.ipWhitelist.description" scope="global">
				<template #command><code class="command">ferropost.sh cancel-ip-limit</code></template>
			</i18n-t>
		</template>

		<label class="flex items-center gap-10px mb-16px">
			<n-switch :value="config.ip_whitelist_enable" @update:value="handleUpdateEnable"></n-switch>
			{{ t('settings.common.ipWhitelist.switch') }}
		</label>

		<div class="flex gap-8px">
			<n-input
				v-model:value="ip"
				:placeholder="t('settings.common.ipWhitelist.placeholder')"
				@keyup.enter="handleAdd">
			</n-input>
			<n-button :disabled="!ip.trim()" @click="handleAdd">
				{{ t('settings.common.ipWhitelist.add') }}
			</n-button>
		</div>

		<template v-if="list.length > 0">
			<ul class="list">
				<li v-for="item in list" :key="item.id" class="item">
					<span class="font-mono">{{ item.ip }}</span>
					<n-button
						size="tiny"
						quaternary
						:aria-label="t('settings.common.ipWhitelist.confirm.deleteTitle')"
						:title="t('settings.common.ipWhitelist.confirm.deleteTitle')"
						@click="handleDelete(item)">
						<i class="i-lucide-x text-14px"></i>
					</n-button>
				</li>
			</ul>
			<n-button text type="error" @click="handleClear">
				{{ t('settings.common.ipWhitelist.clear') }}
			</n-button>
		</template>
		<p v-else class="hint">{{ t('settings.common.ipWhitelist.empty') }}</p>
	</setting-row>
</template>

<script lang="ts" setup>
import { confirm } from '@/utils'
import {
	addIpWhitelist,
	clearIpWhitelist,
	deleteIpWhitelist,
	setSystemConfigKey,
} from '@/api/modules/settings/common'
import { useSettingsConfig } from '../hooks/useSettingsConfig'
import SettingRow from './SettingRow.vue'

const { t } = useI18n()

const { config, loadConfig } = useSettingsConfig()

const list = computed(() => config.value.ip_whitelist || [])

const ip = ref('')

const handleAdd = async () => {
	const value = ip.value.trim()
	if (!value) return
	await addIpWhitelist({ ip: value })
	ip.value = ''
	loadConfig()
}

// Without its last address the server turns the allowlist off, so load all again
const handleDelete = (item: { id: number; ip: string }) => {
	confirm({
		title: t('settings.common.ipWhitelist.confirm.deleteTitle'),
		content: t('settings.common.ipWhitelist.confirm.deleteContent', { ip: item.ip }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await deleteIpWhitelist({ id: item.id })
			loadConfig()
		},
	})
}

const handleUpdateEnable = (enable: boolean) => {
	confirm({
		title: enable
			? t('settings.common.ipWhitelist.confirm.enableTitle')
			: t('settings.common.ipWhitelist.confirm.disableTitle'),
		content: enable
			? t('settings.common.ipWhitelist.confirm.enableContent')
			: t('settings.common.ipWhitelist.confirm.disableContent'),
		onConfirm: async () => {
			await setSystemConfigKey({ key: 'ip_whitelist_enable', value: `${enable}` })
			loadConfig()
		},
	})
}

const handleClear = () => {
	confirm({
		title: t('settings.common.ipWhitelist.confirm.clearTitle'),
		content: t('settings.common.ipWhitelist.confirm.clearContent'),
		confirmText: t('settings.common.ipWhitelist.clear'),
		confirmType: 'error',
		onConfirm: async () => {
			await clearIpWhitelist()
			loadConfig()
		},
	})
}
</script>

<style lang="scss" scoped>
.command {
	color: var(--color-text-2);
}

.list {
	max-height: 260px;
	margin: 12px 0;
	overflow: auto;
	border: 1px solid var(--color-border-1);
	border-radius: var(--radius);
	list-style: none;
}

.item {
	display: flex;
	align-items: center;
	justify-content: space-between;
	padding: 6px 6px 6px 12px;

	& + & {
		border-top: 1px solid var(--color-border-1);
	}
}
</style>
