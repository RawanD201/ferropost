<template>
	<n-card :title="$t('overview.rate.openRate')">
		<line-chart
			:date-type="open.column_type"
			:chart-name="$t('overview.rate.openRate')"
			:chart-data="openRateData">
		</line-chart>
	</n-card>
	<n-card :title="$t('overview.rate.clickRate')">
		<line-chart
			:date-type="click.column_type"
			:chart-name="$t('overview.rate.clickRate')"
			:chart-data="clickRateData">
		</line-chart>
	</n-card>
	<n-card :title="$t('overview.rate.bounceRate')">
		<line-chart
			:date-type="bounce.column_type"
			:chart-name="$t('overview.rate.bounceRate')"
			:chart-data="bounceRateData">
		</line-chart>
	</n-card>
</template>

<script setup lang="ts">
import { PropType } from 'vue'
import { getChartTime } from '../utils'
import { MailOverview } from '../types'

import LineChart from './LineChart.vue'

const { open, click, bounce, start } = defineProps({
	// Start of the shown range in milliseconds
	start: {
		type: Number,
		required: true,
	},
	bounce: {
		type: Object as PropType<MailOverview['bounce_rate_chart']>,
		required: true,
	},
	click: {
		type: Object as PropType<MailOverview['click_rate_chart']>,
		required: true,
	},
	open: {
		type: Object as PropType<MailOverview['open_rate_chart']>,
		required: true,
	},
})

const openRateData = computed(() => {
	return open.data.map(item => {
		return [getChartTime(open.column_type, item.x, start), item.open_rate] as [string, number]
	})
})

const clickRateData = computed(() => {
	return click.data.map(item => {
		return [getChartTime(click.column_type, item.x, start), item.click_rate] as [string, number]
	})
})

const bounceRateData = computed(() => {
	return bounce.data.map(item => {
		return [getChartTime(bounce.column_type, item.x, start), item.bounce_rate] as [string, number]
	})
})
</script>
