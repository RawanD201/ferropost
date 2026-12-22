import { useThemeStore } from '@/store'

/**
 * Colours and shared parts of all charts, taken from the CSS variables so that
 * they follow the light and dark theme.
 */
export const useChartTheme = () => {
	const themeStore = useThemeStore()

	return computed(() => {
		// Read again after every theme change
		void themeStore.themeOverrides
		const style = getComputedStyle(document.documentElement)
		const v = (name: string) => style.getPropertyValue(name).trim()
		const text = v('--color-text-3')
		const line = v('--color-border-1')

		return {
			series: [v('--color-chart-1'), v('--color-chart-2'), v('--color-chart-3')],
			surface: v('--color-bg-1'),
			textStyle: { fontFamily: v('--font-sans'), color: v('--color-text-2') },
			grid: { top: 28, left: 4, right: 8, bottom: 4, containLabel: true },
			tooltip: {
				trigger: 'axis',
				backgroundColor: v('--color-bg-1'),
				borderColor: line,
				padding: [8, 12],
				textStyle: { color: v('--color-text-1'), fontSize: 12 },
			},
			categoryAxis: {
				type: 'category',
				axisLine: { lineStyle: { color: v('--color-border-2') } },
				axisTick: { show: false },
				axisLabel: { color: text, hideOverlap: true },
			},
			valueAxis: {
				type: 'value',
				axisLabel: { color: text },
				nameTextStyle: { color: text },
				splitLine: { lineStyle: { color: line, width: 1 } },
			},
		}
	})
}
