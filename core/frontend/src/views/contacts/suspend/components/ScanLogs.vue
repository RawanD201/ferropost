<template>
	<modal :title="$t('contacts.suspend.scanLogs.title')" width="820" :footer="false">
		<div class="pt-12px mb-8px">
			<n-button @click="getLogs(true)">
				{{ $t('common.actions.refresh') }}
			</n-button>
		</div>
		<n-spin :show="loading">
			<bt-logs height="480px" :code="content"></bt-logs>
		</n-spin>
	</modal>
</template>

<script lang="ts" setup>
import { isString } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { getScanLogs } from '@/api/modules/contacts/suspend'

const { t } = useI18n()

const loading = ref(false)

const content = ref(t('contacts.suspend.scanLogs.none'))

let timer: number | null = null

const isAutoRefreshing = ref(false)

const retryCount = ref(0)

const MAX_RETRIES = 3

const getLogs = async (showLoading = false) => {
	try {
		if (showLoading) {
			loading.value = true
		}
		const res = await getScanLogs()
		if (isString(res) && res) {
			content.value = res

			// Start counting failures again
			retryCount.value = 0

			// The scan writes this line last
			if (content.value.includes('Check finished') || content.value.includes('扫描完成')) {
				stopAutoRefresh()
			} else if (isAutoRefreshing.value) {
				// The scan is still running
				scheduleNextUpdate()
			}
		} else {
			handleError()
		}
	} finally {
		if (showLoading) {
			loading.value = false
		}
	}
}

const handleError = () => {
	// No scan has run, or the log cannot be read: give up after a few tries
	retryCount.value++

	if (retryCount.value >= MAX_RETRIES) {
		stopAutoRefresh()
	} else if (isAutoRefreshing.value) {
		scheduleNextUpdate()
	}
}

// Read the log again in a second
const scheduleNextUpdate = () => {
	if (isAutoRefreshing.value) {
		// Drop the previous timer
		if (timer !== null) {
			clearTimeout(timer)
		}

		timer = window.setTimeout(() => {
			getLogs(false)
		}, 1000)
	}
}

// Stop reading
const stopAutoRefresh = () => {
	if (timer !== null) {
		clearTimeout(timer)
		timer = null
	}
	isAutoRefreshing.value = false
}

onUnmounted(stopAutoRefresh)

const [Modal] = useModal({
	onChangeState: isOpen => {
		if (isOpen) {
			retryCount.value = 0
			isAutoRefreshing.value = true
			getLogs(true)
		} else {
			content.value = t('contacts.suspend.scanLogs.none')
			stopAutoRefresh()
		}
	},
})
</script>
