<template>
	<div class="server-log">
		<div class="flex items-center justify-between gap-16px">
			<p class="text-desc">{{ $t('logs.error.description') }}</p>
			<n-button :loading="loading" @click="getLogs">{{ $t('common.actions.refresh') }}</n-button>
		</div>
		<n-spin class="viewer" content-class="h-full" :show="loading">
			<bt-logs :code="content" scroll-to-bottom></bt-logs>
		</n-spin>
	</div>
</template>

<script lang="ts" setup>
import { isString } from '@/utils'
import { getErrorLogs } from './controller'

const content = ref('')

const loading = ref(false)

const getLogs = async () => {
	loading.value = true
	try {
		const res = await getErrorLogs()
		content.value = isString(res) ? res : ''
	} catch {
		// The request layer has shown the message
	} finally {
		loading.value = false
	}
}

getLogs()
</script>

<style lang="scss" scoped>
.server-log {
	display: flex;
	flex-direction: column;
	gap: 12px;
	// The window without the header, page title, tabs and page padding
	height: calc(100vh - var(--header-height) - 142px);
	min-height: 320px;
}

.viewer {
	flex: 1;
	min-height: 0;
}
</style>
