<template>
	<div ref="chartRef" :style="{ width: '100%', height: chartHeight }"></div>
</template>

<script setup>
// Only the parts of echarts that are used
import * as echarts from 'echarts/core'
import { BarChart, LineChart } from 'echarts/charts'
import {
	TitleComponent,
	TooltipComponent,
	GridComponent,
	DatasetComponent,
	TransformComponent,
	LegendComponent,
} from 'echarts/components'
import { CanvasRenderer } from 'echarts/renderers'

echarts.use([
	TitleComponent,
	TooltipComponent,
	GridComponent,
	DatasetComponent,
	TransformComponent,
	LegendComponent,
	BarChart,
	LineChart,
	CanvasRenderer,
])

const props = defineProps({
	options: {
		type: Object,
		required: true,
	},
	height: {
		type: [String, Number],
		default: '100%',
	},
	theme: {
		type: String,
		default: 'default',
	},
	// Control whether to merge new and old configurations
	notMerge: {
		type: Boolean,
		default: false,
	},
	// Whether to not display the transition animation when updating
	lazyUpdate: {
		type: Boolean,
		default: false,
	},
})

const chartRef = ref(null)

const chartHeight = computed(() => {
	return typeof props.height === 'number' ? `${props.height}px` : props.height
})

let chartInstance = null
let resizeObserver = null

const initChart = () => {
	if (chartRef.value) {
		chartInstance = echarts.init(chartRef.value, props.theme, {
			renderer: 'canvas',
		})

		// Initial set options
		updateChart()

		// Use ResizeObserver instead of window event to improve performance
		resizeObserver = new ResizeObserver(() => {
			requestAnimationFrame(() => {
				chartInstance?.resize()
			})
		})

		resizeObserver.observe(chartRef.value)
	}
}

// Update chart method, separated from initialization
const updateChart = () => {
	if (!chartInstance || !props.options) return

	// Use notMerge and lazyUpdate to improve update performance
	chartInstance.setOption(props.options, {
		notMerge: props.notMerge,
		lazyUpdate: props.lazyUpdate,
	})
}

onMounted(async () => {
	// Canvas text keeps the font it was drawn with, so have the font first
	await document.fonts?.load('12px "IBM Plex Sans Variable"').catch(() => {})
	if (!chartInstance) initChart()
})

onUnmounted(() => {
	// Clean up all resources
	resizeObserver?.disconnect()
	if (chartInstance) {
		chartInstance.dispose()
		chartInstance = null
	}
})

// Use deep watch to optimize chart updates
watch(
	() => props.options,
	() => {
		updateChart()
	},
	{ deep: true }
)

// When the theme changes, reinitialize the chart
watch(
	() => props.theme,
	() => {
		if (chartInstance) {
			chartInstance.dispose()
			initChart()
		}
	}
)

// Export chart instance, so parent components can access more methods
defineExpose({
	getChartInstance: () => chartInstance,
	resize: () => chartInstance?.resize(),
})
</script>
