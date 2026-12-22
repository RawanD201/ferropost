<template>
	<modal :title="title" :width="860" :confirm-text="t('common.actions.save')">
		<p class="mb-12px text-desc">{{ t('settings.service.tips') }}</p>
		<n-spin :show="loading">
			<div class="editor">
				<bt-editor v-model:value="content" language="ini" @save="handleSave"></bt-editor>
			</div>
		</n-spin>
	</modal>
</template>

<script lang="ts" setup>
import { isObject } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { useLatestRequest } from '@/hooks/useLatestRequest'
import { getServiceConfig, saveServiceConfig } from '@/api/modules/settings'
import type { DockerService } from '../types/common'

const { t } = useI18n()

const name = ref('')

const content = ref('')

const loading = ref(false)

const title = computed(() => {
	return t('settings.service.editTitle', { name: name.value })
})

// Whether the editor has the service's current text; nothing is saved before
const loaded = ref(false)

const startRequest = useLatestRequest()

const getConfig = async () => {
	const isLatest = startRequest()
	loaded.value = false
	loading.value = true
	try {
		const res = await getServiceConfig({ service_type: name.value })
		if (isLatest() && isObject<{ content: string }>(res)) {
			content.value = res.content
			loaded.value = true
		}
	} catch {
		// Without the current text nothing may be saved over it
		if (isLatest()) modalApi.close()
	} finally {
		if (isLatest()) loading.value = false
	}
}

const saveConfig = async () => {
	if (!loaded.value) return false
	await saveServiceConfig({
		service_type: name.value,
		content: content.value,
	})
}

// Ctrl+S in the editor
const handleSave = () => {
	saveConfig().catch(() => {})
}

const [Modal, modalApi] = useModal({
	onChangeState: async isOpen => {
		if (isOpen) {
			const { row } = modalApi.getState<{ row: DockerService }>()
			name.value = row.Names[0].trim()
			getConfig()
		} else {
			// An answer still on its way belongs to a closed editor
			startRequest()
			loaded.value = false
			loading.value = false
			name.value = ''
			content.value = ''
		}
	},
	onConfirm: saveConfig,
})
</script>

<style lang="scss" scoped>
.editor {
	height: min(560px, calc(100vh - 260px));
}
</style>
