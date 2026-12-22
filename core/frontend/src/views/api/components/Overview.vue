<template>
	<n-spin :show="loading">
		<div class="metrics">
			<metric-card :title="$t('api.overview.totalSend')" :value="overview.total_send"></metric-card>
			<metric-card
				:title="$t('api.overview.avgOpenRate')"
				:value="overview.avg_open_rate"
				unit="%">
			</metric-card>
			<metric-card
				:title="$t('api.overview.avgClickRate')"
				:value="overview.avg_click_rate"
				unit="%">
			</metric-card>
			<metric-card
				:title="$t('api.overview.avgBounceRate')"
				:value="overview.avg_bounce_rate"
				unit="%">
			</metric-card>
		</div>
	</n-spin>
</template>

<script lang="ts" setup>
import { PropType } from 'vue'
import { getOverviewStats } from '@/api/modules/api'
import { OverviewStats } from '../types/base'
import { isObject } from '@/utils'

import MetricCard from '@/views/overview/components/MetricCard.vue'

const { time } = defineProps({
	time: {
		type: Object as PropType<[number, number]>,
		default: () => [0, 0],
	},
})

const overview = ref<OverviewStats>({
	total_send: 0,
	avg_delivery_rate: 0,
	avg_open_rate: 0,
	avg_click_rate: 0,
	avg_bounce_rate: 0,
	avg_unsub_rate: 0,
	total_unsubscribe: 0,
})

const loading = ref(false)

const getStats = async () => {
	try {
		loading.value = true
		const res = await getOverviewStats({
			start_time: Math.floor(time[0] / 1000),
			end_time: Math.floor(time[1] / 1000),
		})
		if (isObject<OverviewStats>(res)) {
			overview.value = res
		}
	} finally {
		loading.value = false
	}
}

defineExpose({
	getStats,
})

onMounted(() => {
	getStats()
})
</script>

<style lang="scss" scoped>
.metrics {
	display: grid;
	grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
	margin-bottom: 20px;
	background: var(--color-bg-1);
	border: 1px solid var(--color-border-1);
	border-radius: 8px;
	overflow: hidden;
}
</style>
