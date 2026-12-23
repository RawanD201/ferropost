<template>
	<bt-table-layout>
		<template #toolsLeft>
			<n-button type="primary" @click="openForm(null)">{{ t('settings.webhooks.add') }}</n-button>
		</template>
		<template #toolsRight>
			<n-button @click="load">{{ t('common.actions.refresh') }}</n-button>
		</template>
		<template #table>
			<n-data-table :loading="loading" :columns="columns" :data="webhooks" :scroll-x="860">
				<template #empty>
					<bt-table-help
						:title="t('settings.webhooks.empty.title')"
						:text="t('settings.webhooks.empty.text')">
					</bt-table-help>
				</template>
			</n-data-table>
		</template>
		<template #modal>
			<form-modal />
		</template>
	</bt-table-layout>
</template>

<script lang="tsx" setup>
import { DataTableColumns, NTag } from 'naive-ui'
import { confirm, formatTime, isObject } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { deleteWebhook, getWebhooks, testWebhook } from '@/api/modules/settings/webhooks'
import RowActions from '@/components/base/bt-row-actions/index.vue'
import WebhookForm from './components/WebhookForm.vue'
import type { Webhook, WebhookList } from './types/base'

const { t } = useI18n()

const loading = ref(false)

const webhooks = ref<Webhook[]>([])

/** The events a webhook can ask for */
const events = ref<string[]>([])

const load = async () => {
	loading.value = true
	try {
		const res = await getWebhooks()
		if (isObject<WebhookList>(res)) {
			webhooks.value = res.list
			events.value = res.events
		}
	} finally {
		loading.value = false
	}
}

const getState = (row: Webhook) => {
	if (!row.active) return { type: 'default', key: 'off' } as const
	if (row.failures) return { type: 'error', key: 'failing' } as const
	if (row.last_success) return { type: 'success', key: 'ok' } as const
	return { type: 'default', key: 'unused' } as const
}

/** The reason of a failure, or when the address last accepted events */
const getDetail = (row: Webhook) => {
	const parts: string[] = []
	if (row.failures) parts.push(row.last_error)
	else if (row.last_success) {
		const time = formatTime(row.last_success, 'yyyy-MM-dd HH:mm')
		parts.push(t('settings.webhooks.lastSuccess', { time }))
	}
	if (row.waiting) parts.push(t('settings.webhooks.waiting', { count: row.waiting }))
	return parts.join(' · ')
}

const columns = computed<DataTableColumns<Webhook>>(() => [
	{
		key: 'name',
		title: t('settings.webhooks.name'),
		width: 160,
		ellipsis: { tooltip: true },
	},
	{
		key: 'url',
		title: t('settings.webhooks.url'),
		minWidth: 220,
		ellipsis: { tooltip: true },
	},
	{
		key: 'status',
		title: t('settings.webhooks.status'),
		width: 300,
		render: row => {
			const state = getState(row)
			return (
				<div>
					<NTag size="small" bordered={false} type={state.type}>
						{t(`settings.webhooks.states.${state.key}`)}
					</NTag>
					<div class="text-desc">{getDetail(row)}</div>
				</div>
			)
		},
	},
	{
		key: 'actions',
		title: t('common.columns.actions'),
		align: 'right',
		width: 180,
		render: row => (
			<RowActions
				actions={[
					{ key: 'test', label: t('common.actions.test'), onClick: () => testWebhook({ id: row.id }) },
					{ key: 'edit', label: t('common.actions.edit'), onClick: () => openForm(row) },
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

const [FormModal, formModalApi] = useModal({
	component: WebhookForm,
})

const openForm = (row: Webhook | null) => {
	formModalApi.setState({ row, events: events.value, refresh: load })
	formModalApi.open()
}

const handleDelete = (row: Webhook) => {
	confirm({
		title: t('settings.webhooks.delete.title'),
		content: t('settings.webhooks.delete.content', { name: row.name }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await deleteWebhook({ id: row.id })
			load()
		},
	})
}

load()
</script>
