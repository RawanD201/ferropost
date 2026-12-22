<template>
	<div class="send-today-stats">
		<div class="stats-header">
			<div class="stat-item">
				<div class="stat-label">{{ $t('overview.send.successRate') }}</div>
				<div class="stat-value">{{ successRate }}%</div>
			</div>
			<div class="stat-item">
				<div class="stat-label">{{ $t('overview.send.success') }}</div>
				<div class="stat-value">{{ successCount }}</div>
			</div>
			<div class="stat-item">
				<div class="stat-label">{{ $t('overview.send.fail') }}</div>
				<div class="stat-value">
					<n-button text type="error" class="text-20px! font-500" @click="handleShowFail">
						{{ failCount }}
					</n-button>
				</div>
			</div>
		</div>
		<div class="flex-1 min-h-240px">
			<bar-chart :date-type="data.column_type" :chart-data="barChartData" />
		</div>
	</div>
</template>

<script setup lang="ts">
import { PropType } from 'vue'
import { formatTime } from '@/utils'
import type { SendMail } from '../types'

import BarChart from './BarChart.vue'

const { data } = defineProps({
	data: {
		type: Object as PropType<SendMail>,
		required: true,
	},
})

const emit = defineEmits<{
	showFail: []
}>()

const { t } = useI18n()

const successRate = computed(() => {
	return data.dashboard.delivery_rate
})

const successCount = computed(() => {
	return data.dashboard.delivered
})

const failCount = computed(() => {
	return data.dashboard.failed
})

const handleShowFail = () => {
	emit('showFail')
}

const getChartTime = (type: string, x: number) => {
	let date = new Date()
	let format = ''
	if (type === 'hourly') {
		date.setMinutes(0)
		date.setSeconds(0)
		date.setHours(x)
		format = 'yyyy-MM-dd HH:mm'
	} else if (type === 'daily') {
		date = new Date(x * 1000)
		format = 'yyyy-MM-dd'
	}
	return formatTime(date, format)
}

const barChartData = computed(() => {
	const failList: [string, number, string][] = []
	const successList: [string, number, string][] = []

	data.data.forEach(item => {
		failList.push([getChartTime(data.column_type, item.x), item.failed, data.column_type])
		successList.push([getChartTime(data.column_type, item.x), item.delivered, data.column_type])
	})

	return {
		fail: {
			label: t('overview.send.sendFail'),
			value: failList,
		},
		success: {
			label: t('overview.send.sendSuccess'),
			value: successList,
		},
	}
})
</script>

<style lang="scss" scoped>
.send-today-stats {
	display: flex;
	flex-direction: column;
	height: 100%;
}

.stats-header {
	display: flex;
	gap: 40px;
	margin-bottom: 20px;

	.stat-label {
		margin-bottom: 2px;
		color: var(--color-text-2);
	}

	.stat-value {
		font-size: 20px;
		line-height: 28px;
		font-weight: 500;
	}
}
</style>
