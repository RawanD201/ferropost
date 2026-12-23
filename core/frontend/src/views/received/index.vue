<template>
	<div class="p-24px">
		<div class="bt-title">{{ t('layout.menu.received') }}</div>
		<bt-table-layout>
			<template #toolsLeft>
				<n-button @click="() => fetchTable()">{{ t('common.actions.refresh') }}</n-button>
				<span v-if="searched" class="text-desc">{{ t('received.searched', { count: searched }) }}</span>
			</template>
			<template #toolsRight>
				<n-select
					v-model:value="tableParams.mailbox"
					class="w-240px!"
					filterable
					clearable
					:options="mailboxes"
					:placeholder="t('received.allMailboxes')"
					@update:value="() => resetTable()">
				</n-select>
				<n-select
					v-model:value="tableParams.folder"
					class="w-150px!"
					:options="folders"
					@update:value="() => resetTable()">
				</n-select>
				<bt-search
					v-model:value="tableParams.keyword"
					:width="240"
					:placeholder="t('received.search')"
					@search="() => resetTable()">
				</bt-search>
			</template>
			<template #table>
				<n-data-table v-bind="tableProps" :columns="columns" :scroll-x="900" :row-props="rowProps">
					<template #empty>
						<bt-table-help
							v-if="!tableProps.loading"
							:title="t('received.empty.title')"
							:text="t('received.empty.text')">
						</bt-table-help>
						<div v-else class="h-120px"></div>
					</template>
				</n-data-table>
			</template>
			<template #pageRight>
				<bt-table-page v-bind="pageProps" @refresh="fetchTable"> </bt-table-page>
			</template>
			<template #modal>
				<mail-view ref="viewRef"></mail-view>
			</template>
		</bt-table-layout>
	</div>
</template>

<script lang="tsx" setup>
import { DataTableColumns, NTag, SelectOption } from 'naive-ui'
import { formatTime, getByteUnit, isArray, isObject } from '@/utils'
import { useDataTable } from '@/hooks/useDataTable'
import { getAllMailboxes, getReceivedList } from '@/api/modules/received'
import MailView from './components/MailView.vue'
import type { ReceivedList, ReceivedMail, ReceivedParams } from './interface'

const { t } = useI18n()

const viewRef = useTemplateRef('viewRef')

const searched = ref(0)

const { tableParams, tableProps, pageProps, fetchTable, resetTable } = useDataTable<
	ReceivedMail,
	ReceivedParams
>({
	loading: true,
	immediate: true,
	params: { page: 1, page_size: 20, mailbox: null, folder: '', keyword: '' },
	rowKey: row => `${row.mailbox}/${row.folder}/${row.id}`,
	fetchFn: async (params: ReceivedParams) => {
		const res: unknown = await getReceivedList(params)
		searched.value = isObject<ReceivedList>(res) ? res.searched || 0 : 0
		return res
	},
})

const mailboxes = ref<SelectOption[]>([])

const folders = computed(() => [
	{ label: t('received.folders.all'), value: '' },
	{ label: t('received.folders.inbox'), value: 'inbox' },
	{ label: t('received.folders.junk'), value: 'junk' },
])

const rowProps = (row: ReceivedMail) => ({
	class: row.unread ? 'cursor-pointer unread' : 'cursor-pointer',
	onClick: () => viewRef.value?.open(row),
})

const columns = computed<DataTableColumns<ReceivedMail>>(() => [
	{
		key: 'from',
		title: t('received.from'),
		width: 240,
		ellipsis: { tooltip: true },
	},
	{
		key: 'subject',
		title: t('received.subject'),
		minWidth: 260,
		render: row => (
			<div class="flex items-center gap-8px min-w-0">
				{row.folder === 'junk' && (
					<NTag size="small" bordered={false} type="warning">
						{t('received.folders.junk')}
					</NTag>
				)}
				<button type="button" class="subject">
					{row.subject || t('received.noSubject')}
				</button>
			</div>
		),
	},
	{
		key: 'mailbox',
		title: t('received.mailbox'),
		width: 220,
		ellipsis: { tooltip: true },
	},
	{
		key: 'size',
		title: t('received.size'),
		align: 'right',
		width: 110,
		render: row => getByteUnit(row.size),
	},
	{
		key: 'time',
		title: t('received.time'),
		width: 160,
		render: row => formatTime(row.time, 'yyyy-MM-dd HH:mm'),
	},
])

const loadMailboxes = async () => {
	const res = await getAllMailboxes()
	if (isArray<string>(res)) mailboxes.value = res.map(value => ({ label: value, value }))
}

loadMailboxes()
</script>

<style lang="scss" scoped>
:deep(.unread td) {
	font-weight: 600;
	color: var(--color-text-1);
}

// A button, so the keyboard opens a message too
:deep(.subject) {
	min-width: 0;
	padding: 0;
	overflow: hidden;
	border: none;
	background: none;
	color: inherit;
	font: inherit;
	text-align: left;
	text-overflow: ellipsis;
	white-space: nowrap;
	cursor: pointer;
}
</style>
