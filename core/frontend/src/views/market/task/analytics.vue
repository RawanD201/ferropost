<template>
	<div class="p-24px">
		<page-head :title="subject || $t('market.task.actions.analytics')" @back="handleBack">
			<bt-time-range v-model:value="dateRange" default-type="last7days" @change="fetchOverviewData">
			</bt-time-range>
		</page-head>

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
		</div>

		<!-- Data Details Area -->
		<div class="detail-row">
			<n-card :title="$t('overview.sendStats')">
				<send-today-stats :data="sendMail" :start="chartStart" @show-fail="handleShowFail" />
			</n-card>
			<n-card :title="$t('overview.mailProviders')">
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

		<n-card class="mt-16px" :title="$t('market.task.recipients.title')">
			<task-recipients :task-id="id" />
		</n-card>

		<fail-modal />
	</div>
</template>

<script lang="ts" setup>
import { getDayTimeRange, getNumber, isArray, isObject } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { useLatestRequest } from '@/hooks/useLatestRequest'
import { getTaskDetails, getTaskOverview } from '@/api/modules/market/task'
import type { MailOverview, MailProvider, RateData } from '@/views/overview/types'

import PageHead from '../components/PageHead.vue'
import TaskRecipients from './components/TaskRecipients.vue'
import TaskStatus from './components/TaskStatus.vue'
import MetricCard from '@/views/overview/components/MetricCard.vue'
import ProviderTable from '@/views/overview/components/ProviderTable.vue'
import SendTodayStats from '@/views/overview/components/SendTodayStats.vue'
import RateChartPanel from '@/views/overview/components/RateChartPanel.vue'

const route = useRoute()

const router = useRouter()

const { t } = useI18n()

const id = computed(() => {
	return getNumber(route.params.id || '0')
})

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
}

async function fetchOverviewData() {
	const isLatest = startRequest()
	const [start, end] = dateRange.value
	const res = await getTaskOverview({
		task_id: id.value,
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

const subject = ref('')

const getDetails = async () => {
	const res = await getTaskDetails({ id: id.value })
	if (isObject<{ subject: string }>(res)) {
		subject.value = res.subject
	}
}

const handleBack = () => {
	// The mail of a series goes back to it
	const series = getNumber(route.query.series || '0')
	router.push(series ? `/series/${series}` : '/market/task')
}

const [FailModal, failModalApi] = useModal({
	component: TaskStatus,
})

const handleShowFail = () => {
	failModalApi.setState({ row: { id: id.value, subject: subject.value } })
	failModalApi.open()
}

getDetails()
</script>

<style lang="scss" scoped>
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
