<template>
	<n-card class="mb-20px" :title="title">
		<n-spin :show="loading">
			<div class="h-170px">
				<bt-charts :options="chartOptions" />
			</div>
		</n-spin>
	</n-card>
</template>

<script lang="ts" setup>
import { isArray, isObject } from '@/utils'
import { getSubscriberTrend } from '@/api/modules/contacts/subscribers'
import { useChartTheme } from '@/hooks/useChartTheme'
import { useLatestRequest } from '@/hooks/useLatestRequest'
import type { SubscriberParams, SubscriberTrend } from '../interface'

const { params } = defineProps({
	params: {
		type: Object as PropType<SubscriberParams>,
		default: () => ({
			page: 1,
			page_size: 10,
			group_id: 0,
			keyword: '',
			active: -1,
			last_active_status: -1,
			time_interval: 0,
			tags: [],
		}),
	},
})

const loading = ref(false)

const subscribe = ref<SubscriberTrend[]>([])

const { t } = useI18n()

const chart = useChartTheme()

// With an activity filter the server counts by last activity, otherwise by
// the day the contact was added
const title = computed(() =>
	params.last_active_status === -1
		? t('contacts.subscribers.trends.added')
		: t('contacts.subscribers.trends.active')
)

const chartOptions = computed(() => {
	const theme = chart.value
	return {
		textStyle: theme.textStyle,
		grid: { ...theme.grid, top: 12 },
		tooltip: { ...theme.tooltip, axisPointer: { type: 'shadow' } },
		xAxis: {
			...theme.categoryAxis,
			data: subscribe.value.map(item => item.date),
		},
		yAxis: { ...theme.valueAxis, minInterval: 1 },
		series: [
			{
				name: t('contacts.subscribers.trends.subscriber'),
				type: 'bar',
				data: subscribe.value.map(item => item.count),
				color: theme.series[0],
				barMaxWidth: 28,
				itemStyle: { borderRadius: [3, 3, 0, 0] },
			},
		],
	}
})

const startRequest = useLatestRequest()

const getData = async () => {
	const isLatest = startRequest()
	try {
		loading.value = true
		const res = await getSubscriberTrend({
			group_id: params.group_id,
			active: params.active,
			last_active_status: params.last_active_status,
			time_interval: params.time_interval,
			tags: params.tags.join(','),
		})
		if (!isLatest()) return
		if (
			isObject<{
				time_granularity: string
				daily_data: SubscriberTrend[]
				monthly_data: SubscriberTrend[]
			}>(res)
		) {
			if (res.time_granularity === 'monthly') {
				subscribe.value = isArray(res.monthly_data) ? res.monthly_data : []
			} else if (res.time_granularity === 'daily') {
				subscribe.value = isArray(res.daily_data) ? res.daily_data : []
			}
		}
	} finally {
		if (isLatest()) loading.value = false
	}
}

onMounted(() => {
	getData()
})

defineExpose({
	getData,
})
</script>
