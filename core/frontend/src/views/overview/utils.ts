import { format } from 'date-fns'

/**
 * @description Name of a chart point on the time axis
 * @param type Width of the points: hourly, daily or monthly
 * @param x Hour of the day for hourly points, otherwise Unix seconds
 * @param start Start of the shown range in milliseconds: it has the day of hourly points
 */
export const getChartTime = (type: string, x: number, start: number): string => {
	if (type === 'hourly') {
		return format(new Date(start).setHours(x, 0, 0, 0), 'yyyy-MM-dd HH:mm')
	}
	return format(x * 1000, type === 'monthly' ? 'yyyy-MM' : 'yyyy-MM-dd')
}

/**
 * @description Short axis label of a point named by getChartTime
 */
export const getAxisLabel = (type: string, name: string): string => {
	return type === 'hourly' ? name.slice(-5) : name
}

/** Top of a percentage axis: small rates fill the chart instead of hugging its floor */
export const getRateAxisTop = (rates: number[]): number => {
	const highest = Math.max(0, ...rates)
	return [4, 8, 20, 40].find(top => highest <= top) ?? 100
}
