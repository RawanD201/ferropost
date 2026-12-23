<template>
	<div class="overview">
		<filter-bar
			v-model:domain="domain"
			v-model:date-range="dateRange"
			:title="t('layout.menu.overview')"
			@update:domain="handleDataUpdate"
			@update:date-range="handleDataUpdate">
		</filter-bar>

		<!-- Main Metric Cards -->
		<div class="metrics-cards">
			<metric-card
				v-for="(item, key) in rateData"
				:key="key"
				:title="item.label"
				:value="item.value"
				:count="item.count"
				:unit="item.unit">
			</metric-card>
			<metric-card
				clickable
				:title="$t('overview.delayedQueue')"
				:value="delayedQueue"
				:warning="delayedQueue > 0"
				@click="onClickDelayedQueue">
			</metric-card>
		</div>

		<!-- Data Details Area -->
		<div class="detail-row">
			<n-card class="send-today-card" :title="$t('overview.sendStats')">
				<send-today-stats :data="sendMail" :start="chartStart" @show-fail="handleShowFail" />
			</n-card>
			<n-card class="provider-table-card" :title="$t('overview.mailProviders')">
				<provider-table v-model:value="providers" />
			</n-card>
		</div>

		<!-- Bottom Rate Charts Area -->
		<div class="rate-charts-card">
			<rate-chart-panel
				:bounce="bounceRate"
				:click="clickRate"
				:open="openRate"
				:start="chartStart" />
		</div>

		<fail-modal />
	</div>
</template>

<script lang="ts" setup>
import { useDebounceFn } from '@vueuse/core'
import { getDayTimeRange, isArray, isObject } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { useLatestRequest } from '@/hooks/useLatestRequest'
import { getOverviewInfo } from '@/api/modules/overview'
import type { MailOverview, MailProvider, RateData } from './types'

import FilterBar from './components/FilterBar.vue'
import MetricCard from './components/MetricCard.vue'
import ProviderTable from './components/ProviderTable.vue'
import SendTodayStats from './components/SendTodayStats.vue'
import RateChartPanel from './components/RateChartPanel.vue'
import SendFailDetails from './components/SendFailDetails.vue'

const { t } = useI18n()

const domain = ref('')

const dateRange = ref(getDayTimeRange())

// Start of the range the charts show
const chartStart = ref(dateRange.value[0])

const startRequest = useLatestRequest()

const providers = ref<MailProvider[]>([])

const rateData = reactive<RateData>({
	delivery_rate: { label: t('overview.delivered'), value: 0, unit: '%' },
	open_rate: { label: t('overview.opened'), value: 0, unit: '%' },
	click_rate: { label: t('overview.clicked'), value: 0, unit: '%' },
	bounce_rate: { label: t('overview.bounced'), value: 0, unit: '%' },
})

const delayedQueue = ref(0)

const sendMail = ref<MailOverview['send_mail_chart']>({
	column_type: 'hourly',
	dashboard: {
		delivered: 0,
		delivery_rate: 0,
		failed: 0,
		failure_rate: 0,
		sends: 0,
	},
	data: [],
})

const bounceRate = ref<MailOverview['bounce_rate_chart']>({
	column_type: 'hourly',
	data: [],
})

const clickRate = ref<MailOverview['click_rate_chart']>({
	column_type: 'hourly',
	data: [],
})

const openRate = ref<MailOverview['open_rate_chart']>({
	column_type: 'hourly',
	data: [],
})

const router = useRouter()

const onClickDelayedQueue = () => {
	router.push('/settings/send-queue')
}

const [FailModal, failModalApi] = useModal({
	component: SendFailDetails,
})

const handleShowFail = () => {
	failModalApi.setState({
		domain: domain.value,
		startTime: dateRange.value[0],
		endTime: dateRange.value[1],
	})
	failModalApi.open()
}

// Function to handle data update
const handleDataUpdate = useDebounceFn(fetchOverviewData, 300)

// Function to update rate data
const updateRateData = (dashboard: MailOverview['dashboard']) => {
	Object.entries(dashboard).forEach(([key, value]) => {
		if (key in rateData) {
			rateData[key].value = value
		}
	})
	rateData.delivery_rate.count = dashboard.delivered
	rateData.open_rate.count = dashboard.opened
	rateData.click_rate.count = dashboard.clicked
	rateData.bounce_rate.count = dashboard.bounced
	delayedQueue.value = dashboard.delayed_queue
}

// Function to fetch overview data
async function fetchOverviewData() {
	const isLatest = startRequest()
	const [start, end] = dateRange.value
	const res = await getOverviewInfo({
		domain: domain.value,
		start_time: Math.floor(start / 1000),
		end_time: Math.floor(end / 1000),
	})

	if (!isLatest()) return
	if (isObject<MailOverview>(res)) {
		chartStart.value = start
		updateRateData(res.dashboard)

		providers.value = isArray(res.mail_providers) ? res.mail_providers : []
		sendMail.value = res.send_mail_chart
		bounceRate.value = res.bounce_rate_chart
		clickRate.value = res.click_rate_chart
		openRate.value = res.open_rate_chart
	}
}

onMounted(() => {
	fetchOverviewData()
})
</script>

<style lang="scss" scoped>
.overview {
	padding: 24px;

	@media (max-width: 760px) {
		padding: 16px;
	}
}

// One ruled strip instead of loose cards
.metrics-cards {
	display: grid;
	grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
	margin-bottom: 16px;
	background: var(--color-bg-1);
	border: 1px solid var(--color-border-1);
	border-radius: 8px;
	overflow: hidden;
}

.detail-row {
	display: grid;
	grid-template-columns: minmax(0, 3fr) minmax(0, 2fr);
	gap: 16px;
	margin-bottom: 16px;

	@media (max-width: 860px) {
		grid-template-columns: minmax(0, 1fr);
	}
}

.rate-charts-card {
	display: grid;
	grid-template-columns: repeat(auto-fit, minmax(min(100%, 260px), 1fr));
	gap: 16px;
}
</style>
