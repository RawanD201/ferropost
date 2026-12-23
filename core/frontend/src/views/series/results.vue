<template>
	<div class="p-24px">
		<page-head :title="series?.name || ''" @back="router.push('/series')">
			<template v-if="series">
				<n-button @click="router.push(`/series/edit?id=${id}`)">
					{{ t('common.actions.edit') }}
				</n-button>
				<n-button v-if="series.active" @click="pause(series)">
					{{ t('market.task.actions.pause') }}
				</n-button>
				<n-button v-else type="primary" @click="start(series)">
					{{ t('series.start.action') }}
				</n-button>
			</template>
		</page-head>

		<template v-if="series">
			<n-alert v-if="series.problem" class="mb-16px" type="error" :title="t('series.results.stopped')">
				{{ series.problem }}
			</n-alert>
			<dl class="facts">
				<div>
					<dt>{{ t('market.task.columns.status') }}</dt>
					<dd><series-state :series="series" /></dd>
				</div>
				<div>
					<dt>{{ t('series.columns.group') }}</dt>
					<dd>{{ groupText }}</dd>
				</div>
				<div>
					<dt>{{ t('series.columns.running') }}</dt>
					<dd>{{ series.running }}</dd>
				</div>
				<div>
					<dt>{{ t('series.columns.done') }}</dt>
					<dd>{{ series.done }}</dd>
				</div>
				<div>
					<dt :title="t('series.results.leftHint')">{{ t('series.columns.left') }}</dt>
					<dd>{{ series.left }}</dd>
				</div>
			</dl>

			<n-card class="mt-16px" :title="t('series.columns.mails')">
				<n-data-table :columns="columns" :data="series.steps" :scroll-x="960"></n-data-table>
			</n-card>

			<n-card class="mt-16px" :title="t('series.results.people')">
				<series-people :id="id" ref="peopleRef" :steps="series.steps" />
			</n-card>
		</template>

		<start-modal />
	</div>
</template>

<script lang="tsx" setup>
import { NButton, type DataTableColumns } from 'naive-ui'
import { getNumber, isObject } from '@/utils'
import { getSeries } from '@/api/modules/market/series'
import { asksMail, splitWait } from './steps'
import { useSeriesSwitch } from './useSeriesSwitch'
import type { SeriesDetails, SeriesStep } from './interface'

import PageHead from '@/views/market/components/PageHead.vue'
import SeriesPeople from './components/SeriesPeople.vue'
import SeriesState from './components/SeriesState.vue'

const { t } = useI18n()

const route = useRoute()

const router = useRouter()

const id = getNumber(route.params.id || '0')

const series = ref<SeriesDetails>()

const peopleRef = useTemplateRef('peopleRef')

const load = async () => {
	const res = await getSeries(id)
	if (isObject<SeriesDetails>(res)) series.value = res
}

const { StartModal, start, pause } = useSeriesSwitch(() => {
	load()
	peopleRef.value?.refresh()
})

const groupText = computed(() => {
	const { group_id, group_name = '', starts_on, tag_name } = series.value ?? {}
	if (!group_id) return t('series.groupDeleted')
	return starts_on === 'tagged' ? `${group_name} · ${tag_name || '--'}` : group_name
})

/** When it goes out, and to whom */
const describe = (step: SeriesStep) => {
	const { amount, unit } = splitWait(step.wait_minutes)
	const when = amount
		? t('series.results.after', { time: `${amount} ${t(`common.unit.${unit}`)}` })
		: t('series.results.atOnce')
	if (step.only_if === 'everyone') return when
	const only = t(`series.only.${step.only_if}`)
	return asksMail(step.only_if)
		? `${when} · ${only} (${t('series.results.mail', { number: step.about_step || '--' })})`
		: `${when} · ${only}`
}

const share = (count: number, sent: number) =>
	sent ? `${count} (${Math.round((count / sent) * 100)}%)` : `${count}`

const columns = computed<DataTableColumns<SeriesStep>>(() => [
	{ key: 'number', title: '', width: 44, render: (_, index) => index + 1 },
	{
		key: 'subject',
		title: t('market.task.columns.subject'),
		minWidth: 260,
		render: row => (
			<div>
				<div class="font-500 text-basic">{row.subject}</div>
				<div class="text-desc">{describe(row)}</div>
			</div>
		),
	},
	{ key: 'waiting', title: t('series.results.waiting'), align: 'right', width: 110 },
	{ key: 'sent', title: t('series.results.sent'), align: 'right', width: 100 },
	{
		key: 'opened',
		title: t('overview.opened'),
		align: 'right',
		width: 120,
		render: row => share(row.opened, row.sent),
	},
	{
		key: 'clicked',
		title: t('overview.clicked'),
		align: 'right',
		width: 120,
		render: row => share(row.clicked, row.sent),
	},
	{
		key: 'bounced',
		title: t('overview.bounced'),
		align: 'right',
		width: 120,
		render: row => share(row.bounced, row.sent),
	},
	{
		key: 'actions',
		title: '',
		align: 'right',
		width: 100,
		render: row => (
			<NButton
				text
				type="primary"
				onClick={() => router.push(`/market/task/analytics/${row.task_id}?series=${id}`)}>
				{t('market.task.actions.detail')}
			</NButton>
		),
	},
])

load()
</script>

<style lang="scss" scoped>
.facts {
	display: flex;
	flex-wrap: wrap;
	gap: 16px 40px;
	margin: 0;
	padding: 16px 20px;
	background: var(--color-bg-1);
	border: 1px solid var(--color-border-1);
	border-radius: 8px;

	dt {
		color: var(--color-text-3);
	}

	dd {
		margin: 4px 0 0;
		font-weight: 500;
		color: var(--color-text-1);
		overflow-wrap: anywhere;
	}
}
</style>
