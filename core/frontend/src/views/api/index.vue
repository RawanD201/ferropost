<template>
	<div class="p-24px">
		<div class="page-head">
			<div class="bt-title mb-0!">{{ $t('api.title') }}</div>
			<bt-time-range
				v-model:value="tableParams.time_range"
				default-type="last7days"
				@change="handleRefreshData">
			</bt-time-range>
		</div>
		<api-overview ref="overviewRef" :time="tableParams.time_range"></api-overview>
		<bt-table-layout>
			<template #toolsLeft>
				<n-button type="primary" @click="handleAdd">
					{{ $t('api.createNew') }}
				</n-button>
				<bt-help :href="REPOSITORY_URL" :text="$t('common.actions.help')">
				</bt-help>
			</template>
			<template #toolsRight>
				<n-select
					v-model:value="tableParams.active"
					class="w-140px!"
					:options="activeOptions"
					@update:value="() => fetchTable(true)">
				</n-select>
				<bt-search
					v-model:value="tableParams.keyword"
					:width="220"
					:placeholder="$t('api.searchPlaceholder')"
					@search="() => fetchTable(true)">
				</bt-search>
				<n-button :aria-label="$t('api.refreshData')" :title="$t('api.refreshData')" @click="handleRefreshData">
					<i class="i-lucide-refresh-cw text-15px"></i>
				</n-button>
			</template>
			<template #table>
				<n-data-table v-bind="tableProps" :columns="columns" :scroll-x="1060">
					<template #empty>
						<bt-table-help
							:title="t(isFiltered ? 'api.empty.noMatch' : 'api.empty.title')"
							:text="isFiltered ? '' : t('api.empty.text')">
						</bt-table-help>
					</template>
				</n-data-table>
			</template>
			<template #pageRight>
				<bt-table-page v-bind="pageProps" @refresh="fetchTable"> </bt-table-page>
			</template>
			<template #modal>
				<form-modal></form-modal>
				<test-modal></test-modal>
			</template>
		</bt-table-layout>
	</div>
</template>

<script lang="tsx" setup>
import { REPOSITORY_URL } from '@/config/links'
import { DataTableColumns, NButton, NTag } from 'naive-ui'
import { confirm } from '@/utils'
import { useDataTable } from '@/hooks/useDataTable'
import { useModal } from '@/hooks/modal/useModal'
import { deleteApi, getApiList } from '@/api/modules/api'
import type { Api, ApiParams } from './types/base'

import BtRowActions from '@/components/base/bt-row-actions/index.vue'
import ApiOverview from './components/Overview.vue'
import ApiKey from './components/ApiKey.vue'
import ApiForm from './components/ApiForm.vue'
import ApiTest from './components/ApiTest.vue'

const { t } = useI18n()

const overviewRef = useTemplateRef('overviewRef')

const activeOptions = [
	{ label: t('api.statusOptions.all'), value: -1 },
	{ label: t('api.statusOptions.active'), value: 1 },
	{ label: t('api.statusOptions.inactive'), value: 0 },
]

const columns = ref<DataTableColumns<Api>>([
	{
		key: 'api_name',
		title: t('api.columns.apiName'),
		ellipsis: { tooltip: true },
		render: row => (
			<NButton type="primary" text onClick={() => handleEdit(row)}>
				{row.api_name}
			</NButton>
		),
	},
	{
		key: 'api_key',
		title: t('api.columns.apiKey'),
		width: 260,
		render: row => <ApiKey value={row.api_key}></ApiKey>,
	},
	{
		key: 'active',
		title: t('api.columns.status'),
		width: 100,
		render: row => (
			<NTag size="small" type={row.active ? 'success' : 'default'} bordered={false}>
				{row.active ? t('api.statusLabels.active') : t('api.statusLabels.inactive')}
			</NTag>
		),
	},
	{
		key: 'send_count',
		title: t('api.columns.sendCount'),
		align: 'right',
		width: 90,
	},
	{
		key: 'open_rate',
		title: t('api.columns.openRate'),
		align: 'right',
		width: 90,
		render: row => `${row.open_rate}%`,
	},
	{
		key: 'click_rate',
		title: t('api.columns.clickRate'),
		align: 'right',
		width: 90,
		render: row => `${row.click_rate}%`,
	},
	{
		key: 'bounce_rate',
		title: t('api.columns.bounceRate'),
		align: 'right',
		width: 90,
		render: row => `${row.bounce_rate}%`,
	},
	{
		title: t('common.columns.actions'),
		key: 'actions',
		align: 'right',
		fixed: 'right',
		width: 170,
		render: row => (
			<BtRowActions
				visible={3}
				actions={[
					{ key: 'test', label: t('common.actions.test'), onClick: () => handleTest(row) },
					{ key: 'edit', label: t('common.actions.edit'), onClick: () => handleEdit(row) },
					{
						key: 'delete',
						label: t('common.actions.delete'),
						danger: true,
						onClick: () => handleDelete(row),
					},
				]}
			/>
		),
	},
])

const { tableParams, tableProps, pageProps, fetchTable } = useDataTable<Api, ApiParams>({
	params: {
		page: 1,
		page_size: 10,
		keyword: '',
		active: -1,
		time_range: [0, 0],
	},
	immediate: false,
	fetchFn: getApiList,
	useParams: params => {
		return {
			page: params.page,
			page_size: params.page_size,
			keyword: params.keyword,
			active: params.active,
			start_time: Math.floor(params.time_range[0] / 1000),
			end_time: Math.floor(params.time_range[1] / 1000),
		}
	},
})

const isFiltered = computed(() => !!tableParams.value.keyword || tableParams.value.active !== -1)

const handleRefreshData = async () => {
	overviewRef.value?.getStats()
	fetchTable()
}

const [FormModal, formModalApi] = useModal({
	component: ApiForm,
	state: {
		isEdit: false,
		refresh: fetchTable,
	},
})

const handleAdd = () => {
	formModalApi.setState({
		row: null,
		isEdit: false,
	})
	formModalApi.open()
}

const handleEdit = (row: Api) => {
	formModalApi.setState({
		row,
		isEdit: true,
	})
	formModalApi.open()
}

const [TestModal, testModalApi] = useModal({
	component: ApiTest,
	state: {
		row: null,
	},
})

const handleTest = (row: Api) => {
	testModalApi.setState({ row })
	testModalApi.open()
}

const handleDelete = (row: Api) => {
	confirm({
		title: t('api.confirmDelete.title', { apiName: row.api_name }),
		content: t('api.confirmDelete.content'),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await deleteApi({ id: row.id })
			fetchTable()
		},
	})
}

onMounted(() => {
	fetchTable()
})
</script>

<style lang="scss" scoped>
.page-head {
	display: flex;
	align-items: center;
	flex-wrap: wrap;
	justify-content: space-between;
	gap: 12px;
	margin-bottom: 20px;
}
</style>
