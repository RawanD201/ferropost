<template>
	<setting-row :title="t('settings.common.proxy.title')" :help="t('settings.common.proxy.description')">
		<setting-text
			v-model:value="draft"
			:label="t('settings.common.proxy.title')"
			:placeholder="t('settings.common.proxy.placeholder')"
			:hint="t('settings.common.proxy.formatTip', { url: proxy || config.reverse_proxy_domain.current_url })"
			:changed="changed"
			@save="handleSave">
			<template v-if="proxy" #actions>
				<n-button @click="handleReset">{{ t('settings.common.proxy.reset') }}</n-button>
			</template>
		</setting-text>
	</setting-row>
</template>

<script lang="ts" setup>
import { confirm } from '@/utils'
import { clearReverseProxyDomain, setReverseProxyDomain } from '@/api/modules/settings/common'
import { useDraft } from '../hooks/useDraft'
import { useSettingsConfig } from '../hooks/useSettingsConfig'
import SettingRow from './SettingRow.vue'
import SettingText from './SettingText.vue'

const { t } = useI18n()

const { config, loadConfig } = useSettingsConfig()

const proxy = computed(() => config.value.reverse_proxy_domain.reverse_proxy)

const { draft, changed } = useDraft(() => proxy.value)

const handleSave = async () => {
	await setReverseProxyDomain({ domain: draft.value.trim() })
	loadConfig()
}

const handleReset = () => {
	confirm({
		title: t('settings.common.proxy.resetConfirm.title'),
		content: t('settings.common.proxy.resetConfirm.content'),
		confirmText: t('settings.common.proxy.reset'),
		onConfirm: async () => {
			await clearReverseProxyDomain()
			loadConfig()
		},
	})
}
</script>
