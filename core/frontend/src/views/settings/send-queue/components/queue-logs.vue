<template>
	<bt-modal
		v-model:show="show"
		:title="$t('overview.sendQueue.queueLogs.title', { id: queueId })"
		:width="860"
		:footer="false">
		<n-spin :show="loading">
			<bt-logs height="min(520px, calc(100vh - 240px))" :code="content"></bt-logs>
		</n-spin>
	</bt-modal>
</template>

<script lang="ts" setup>
import { getSendQueueInfo } from '@/api/modules/overview'
import { isString } from '@/utils'

const show = ref(false)

const loading = ref(false)

const queueId = ref('')

const content = ref('')

const open = async (id: string) => {
	queueId.value = id
	show.value = true
	loading.value = true
	content.value = ''
	try {
		const res = await getSendQueueInfo({ queue_id: id })
		if (isString(res)) {
			content.value = res
		}
	} catch {
		// The request layer has shown the message
	} finally {
		loading.value = false
	}
}

defineExpose({
	open,
})
</script>
