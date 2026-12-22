<template>
	<bt-charts :options="chartOptions" />
</template>

<script setup lang="ts">
import { formatTime } from '@/utils'
import { useChartTheme } from '@/hooks/useChartTheme'

const chart = useChartTheme()

const { dateType, chartData } = defineProps({
	dateType: {
		type: String,
		required: true,
	},
	chartData: {
		type: Object as PropType<{
			fail: {
				label: string
				value: [string, number, string][]
			}
			success: {
				label: string
				value: [string, number, string][]
			}
		}>,
		required: true,
	},
})

const chartOptions = computed(() => {
	const { success, fail } = chartData
	const theme = chart.value
	const bar = { type: 'bar', stack: 'total', barMaxWidth: 18 }
	// A thin line in the card's colour keeps the stacked parts apart
	const gap = { borderColor: theme.surface, borderWidth: 1 }
	return {
		textStyle: theme.textStyle,
		grid: { ...theme.grid, top: 40 },
		legend: {
			top: 0,
			left: 0,
			itemGap: 20,
			icon: 'roundRect',
			itemWidth: 10,
			itemHeight: 10,
			textStyle: { color: theme.textStyle.color },
			data: [success.label, fail.label],
		},
		tooltip: { ...theme.tooltip, axisPointer: { type: 'shadow' } },
		xAxis: {
			...theme.categoryAxis,
			axisLabel: {
				...theme.categoryAxis.axisLabel,
				formatter: (val: string) => formatTime(val, dateType === 'hourly' ? 'HH:mm' : 'yyyy-MM-dd'),
			},
		},
		yAxis: { ...theme.valueAxis, minInterval: 1 },
		series: [
			{
				...bar,
				name: success.label,
				data: success.value,
				itemStyle: { ...gap, color: theme.series[0] },
			},
			{
				...bar,
				name: fail.label,
				data: fail.value,
				itemStyle: { ...gap, color: theme.series[1], borderRadius: [4, 4, 0, 0] },
			},
		],
	}
})
</script>
