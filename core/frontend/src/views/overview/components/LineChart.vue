<template>
	<div class="h-180px">
		<bt-charts :options="chartOptions" />
	</div>
</template>

<script setup lang="ts">
import { formatTime } from '@/utils'
import { useChartTheme } from '@/hooks/useChartTheme'

const { chartName, dateType, chartData } = defineProps({
	chartName: {
		type: String,
		required: true,
	},
	dateType: {
		type: String,
		required: true,
	},
	chartData: {
		type: Array as PropType<[string, number][]>,
		required: true,
	},
})

const chart = useChartTheme()

const chartOptions = computed(() => {
	const theme = chart.value
	return {
		textStyle: theme.textStyle,
		grid: { ...theme.grid, top: 12 },
		tooltip: {
			...theme.tooltip,
			axisPointer: { type: 'line' },
			valueFormatter: (val: number) => `${val}%`,
		},
		xAxis: {
			...theme.categoryAxis,
			axisLabel: {
				...theme.categoryAxis.axisLabel,
				formatter: (val: string) => formatTime(val, dateType === 'hourly' ? 'HH:mm' : 'yyyy-MM-dd'),
			},
		},
		yAxis: {
			...theme.valueAxis,
			axisLabel: { ...theme.valueAxis.axisLabel, formatter: '{value}%' },
			max: 100,
			interval: 25,
		},
		series: [
			{
				name: chartName,
				type: 'line',
				data: chartData,
				color: theme.series[0],
				lineStyle: { width: 2 },
				symbolSize: 8,
				showSymbol: chartData.length < 2,
				sampling: 'average',
			},
		],
	}
})
</script>
