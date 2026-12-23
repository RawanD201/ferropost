<template>
	<div class="h-180px">
		<bt-charts :options="chartOptions" />
	</div>
</template>

<script setup lang="ts">
import { useChartTheme } from '@/hooks/useChartTheme'
import { getAxisLabel, getRateAxisTop } from '../utils'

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
	const top = getRateAxisTop(chartData.map(([, rate]) => rate))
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
				formatter: (val: string) => getAxisLabel(dateType, val),
			},
		},
		yAxis: {
			...theme.valueAxis,
			axisLabel: { ...theme.valueAxis.axisLabel, formatter: '{value}%' },
			max: top,
			interval: top / 4,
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
