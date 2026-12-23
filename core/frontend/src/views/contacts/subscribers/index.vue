<template>
	<div>
		<div class="filters">
			<group-select
				v-model:value="tableParams.group_id"
				class="w-180px!"
				@update:value="handleUpdateGroup">
			</group-select>
			<n-select
				v-model:value="tableParams.active"
				class="w-160px!"
				:options="activeOptions"
				@update:value="() => resetTableAndTrend()">
			</n-select>
			<tag-select
				v-model:value="tableParams.tags"
				class="w-200px!"
				:disabled="tableParams.group_id === 0"
				:title="tableParams.group_id === 0 ? t('contacts.subscribers.filters.tagsHint') : undefined"
				:group-id="tableParams.group_id"
				@update:value="() => resetTableAndTrend()">
			</tag-select>
			<active-select
				v-model:value="tableParams.last_active_status"
				v-model:time="tableParams.time_interval"
				@change="() => resetTableAndTrend()">
			</active-select>
		</div>
		<subscriber-trends ref="trendRef" :params="tableParams"> </subscriber-trends>
		<bt-table-layout>
			<template #toolsLeft>
				<n-button type="primary" @click="handleAdd">
					{{ t('contacts.subscribers.import.title') }}
				</n-button>
				<n-button v-if="tableParams.group_id" @click="handleSettings">
					{{ t('contacts.settings.title') }}
				</n-button>
			</template>
			<template #pageLeft>
				<bt-table-batch v-bind="batchProps" :options="batchOptions" @select="handleBatchSelect">
				</bt-table-batch>
				<n-button v-if="isFiltered(shown) && tableTotal > 0" class="ml-8px" @click="handleDeleteFound">
					{{ t('contacts.subscribers.deleteFound.action', { count: tableTotal }) }}
				</n-button>
			</template>
			<template #toolsRight>
				<bt-search
					v-model:value="tableParams.keyword"
					:width="240"
					:placeholder="t('contacts.subscribers.search.emailPlaceholder')"
					@search="resetTable">
				</bt-search>
			</template>
			<template #table>
				<n-data-table v-bind="tableProps" :columns="columns" :scroll-x="1000">
					<template #empty>
						<bt-table-help
							:title="t(`contacts.subscribers.empty.${isFiltered(shown) ? 'noMatch' : 'title'}`)"
							:text="isFiltered(shown) ? '' : t('contacts.subscribers.empty.text')">
						</bt-table-help>
					</template>
				</n-data-table>
			</template>
			<template #pageRight>
				<bt-table-page v-bind="pageProps" @refresh="fetchTable"> </bt-table-page>
			</template>
			<template #modal>
				<import-modal />
				<edit-modal />
				<set-tag-modal />
			</template>
		</bt-table-layout>
	</div>
</template>

<script lang="tsx" setup>
import { useBrowserLocation, useTimeAgo } from '@vueuse/core'
import { DataTableColumns, NTag } from 'naive-ui'
import { confirm } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { useDataTable } from '@/hooks/useDataTable'
import {
	deleteSubscriberNdp,
	deleteSubscribersFiltered,
	getSubscriberListNdp,
} from '@/api/modules/contacts/subscribers'
import type { Subscriber, SubscriberParams } from './interface'

import BtRowActions from '@/components/base/bt-row-actions/index.vue'
import GroupSelect from './components/GroupSelect.vue'
import TagSelect from './components/TagSelect.vue'
import ActiveSelect from './components/ActiveSelect.vue'
import SubscriberTrends from './components/SubscriberTrends.vue'
import SubscriberImport from './components/SubscriberImport.vue'
import SubscriberEdit from './components/SubscriberEdit.vue'
import BatchSetTag from './components/BatchSetTag.vue'

const { t } = useI18n()

const location = useBrowserLocation()

const router = useRouter()

const trendRef = useTemplateRef('trendRef')

const activeOptions = computed(() => [
	{
		label: t('contacts.subscribers.filters.anyStatus'),
		value: -1,
	},
	{
		label: t('contacts.subscribers.status.subscribed'),
		value: 1,
	},
	{
		label: t('contacts.subscribers.status.unsubscribed'),
		value: 0,
	},
])

type ListParams = Omit<SubscriberParams, 'tags'> & { tags: string }

// The filter of the rows on screen: the search box may already say something else
const shown = ref<ListParams | null>(null)
let lastRequest = 0

const { tableParams, tableTotal, tableProps, batchProps, pageProps, fetchTable, resetTable } = useDataTable<
	Subscriber,
	SubscriberParams
>({
	params: {
		page: 1,
		page_size: 10,
		group_id: location.value.state.group_id || 0,
		keyword: '',
		active: -1,
		last_active_status: -1,
		time_interval: 0,
		tags: location.value.state.tag_id ? [location.value.state.tag_id] : [],
	},
	useParams: params => {
		return { ...params, tags: params.tags.join(',') }
	},
	fetchFn: async (params: ListParams) => {
		const request = ++lastRequest
		const res = await getSubscriberListNdp(params)
		// A late answer to an older search is not shown either
		if (request === lastRequest) shown.value = params
		return res
	},
})

// Table columns
const columns = computed<DataTableColumns<Subscriber>>(() => [
	{
		type: 'selection',
		width: 40,
	},
	{
		key: 'email',
		title: t('contacts.subscribers.columns.email'),
		ellipsis: {
			tooltip: true,
		},
	},
	{
		key: 'status',
		title: t('contacts.subscribers.columns.status'),
		width: 150,
		render: row => {
			if (row.active === 0) {
				return (
					<NTag size="small" type="default" bordered={false}>
						{t('contacts.subscribers.status.unsubscribed')}
					</NTag>
				)
			}
			if (row.active === 1 && row.status === 0) {
				return (
					<NTag size="small" type="warning" bordered={false}>
						{t('contacts.subscribers.status.unconfirmed')}
					</NTag>
				)
			}
			return (
				<NTag size="small" type="success" bordered={false}>
					{t('contacts.subscribers.status.subscribed')}
				</NTag>
			)
		},
	},
	{
		key: 'last_active_at',
		title: t('contacts.subscribers.columns.lastActiveAt'),
		width: 150,
		render: row => {
			if (row.last_active_at) {
				const timeAgo = useTimeAgo(new Date(row.last_active_at * 1000))
				return timeAgo.value
			}
			return '--'
		},
	},
	{
		key: 'groups',
		title: t('contacts.subscribers.joinGroup'),
		width: 160,
		ellipsis: { tooltip: true },
		render: row => row.group_name || '--',
	},
	{
		key: 'tags',
		title: t('contacts.subscribers.tags'),
		width: 200,
		ellipsis: {
			tooltip: true,
		},
		render: row => {
			if (!row.tags || row.tags.length === 0) {
				return '--'
			}
			return (
				<>
					{row.tags.map(item => (
						<NTag key={item.id} class="mr-6px" size="small" bordered={false}>
							{item.name}
						</NTag>
					))}
				</>
			)
		},
	},
	{
		title: t('common.columns.actions'),
		key: 'actions',
		align: 'right',
		fixed: 'right',
		width: 150,
		render: row => (
			<BtRowActions
				actions={[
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

const isFiltered = (params: SubscriberParams | ListParams | null) => {
	if (!params) return false
	const { keyword, group_id, active, tags, last_active_status } = params
	return !!keyword || !!group_id || active !== -1 || tags.length > 0 || last_active_status !== -1
}

const resetTableAndTrend = () => {
	resetTable()
	trendRef.value?.getData()
}

const refreshTableAndTrend = () => {
	fetchTable()
	trendRef.value?.getData()
}

const handleUpdateGroup = () => {
	tableParams.value.tags = []
	resetTableAndTrend()
}

const [ImportModal, importModalApi] = useModal({
	component: SubscriberImport,
	state: {
		refresh: refreshTableAndTrend,
	},
})

// Handle add subscriber
const handleAdd = () => {
	importModalApi.setState({ group_id: tableParams.value.group_id })
	importModalApi.open()
}

const handleSettings = () => {
	router.push(`/contacts/settings/${tableParams.value.group_id}`)
}

const [EditModal, editModalApi] = useModal({
	component: SubscriberEdit,
	state: {
		refresh: fetchTable,
	},
})

// Handle edit
const handleEdit = (row: Subscriber) => {
	editModalApi.setState({ row })
	editModalApi.open()
}

// Handle delete
const handleDelete = (row: Subscriber) => {
	confirm({
		title: t('contacts.subscribers.delete.title'),
		content: t('contacts.subscribers.delete.confirm', { email: row.email }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await deleteSubscriberNdp({ ids: [row.id] })
			refreshTableAndTrend()
		},
	})
}

const batchOptions = computed(() => [
	{
		label: t('common.actions.delete'),
		value: 'delete',
	},
	{
		label: t('contacts.subscribers.actions.setTag'),
		value: 'tag',
		disabled: tableParams.value.group_id === 0,
	},
])

const handleBatchSelect = (key: string, keys: number[]) => {
	switch (key) {
		case 'delete':
			handleBatchDelete(keys)
			break
		case 'tag':
			handleBatchSetTag(keys)
			break
	}
}

const handleBatchDelete = (keys: number[]) => {
	confirm({
		title: t('contacts.subscribers.batchDelete.title'),
		content: t('contacts.subscribers.batchDelete.confirm', { count: keys.length }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await deleteSubscriberNdp({ ids: keys })
			refreshTableAndTrend()
		},
	})
}

const handleDeleteFound = () => {
	if (!shown.value) return
	const { group_id, keyword, active, last_active_status, time_interval, tags } = shown.value
	const expected = tableTotal.value
	confirm({
		title: t('contacts.subscribers.deleteFound.title'),
		content: t('contacts.subscribers.deleteFound.confirm', { count: expected }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			try {
				await deleteSubscribersFiltered({
					group_id,
					keyword,
					active,
					last_active_status,
					time_interval,
					tags,
					expected,
				})
			} finally {
				refreshTableAndTrend()
			}
		},
	})
}

const [SetTagModal, setTagModalApi] = useModal({
	component: BatchSetTag,
	state: {
		refresh: fetchTable,
	},
})

const handleBatchSetTag = (keys: number[]) => {
	setTagModalApi.setState({
		ids: keys,
		groupId: tableParams.value.group_id,
	})
	setTagModalApi.open()
}
</script>

<style lang="scss" scoped>
.filters {
	display: flex;
	flex-wrap: wrap;
	gap: 8px;
	margin-bottom: 16px;
}
</style>
