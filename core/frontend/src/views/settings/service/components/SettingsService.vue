<template>
	<bt-table-layout>
		<template #table>
			<n-data-table :loading="loading" :data="serviceList" :columns="columns" :row-key="row => row.Id">
				<template #empty>
					<bt-table-help
						:title="t('settings.service.empty.title')"
						:text="t('settings.service.empty.text')">
						<n-button class="mt-12px" @click="getList">{{ t('settings.common.tryAgain') }}</n-button>
					</bt-table-help>
				</template>
			</n-data-table>
		</template>
		<template #modal>
			<config-modal></config-modal>
		</template>
	</bt-table-layout>
</template>

<script lang="tsx" setup>
import { DataTableColumns, NTag } from 'naive-ui'
import { confirm, isArray } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { getServiceList, restartService } from '@/api/modules/settings'
import RowActions, { type RowAction } from '@/components/base/bt-row-actions/index.vue'
import type { DockerService } from '../types/common'

import ServiceConfig from './ServiceConfig.vue'

const { t } = useI18n()

const router = useRouter()

const loading = ref(false)

const serviceList = ref<DockerService[]>([])

const nameOf = (row: DockerService) => (row.Names[0] || '').trim()

// Only these have a configuration that can be edited here
const hasConfig = (name: string) => ['rspamd', 'postfix', 'dovecot'].some(item => name.includes(item))

const getActions = (row: DockerService) => {
	const name = nameOf(row)
	const actions: RowAction[] = [
		{ key: 'restart', label: t('common.actions.restart'), onClick: () => handleRestart(row) },
	]
	if (hasConfig(name)) {
		actions.unshift({
			key: 'config',
			label: t('common.actions.config'),
			onClick: () => handleShowConfig(row),
		})
	}
	if (name.includes('rspamd')) {
		actions.unshift({
			key: 'open',
			label: t('settings.service.openRspamd'),
			onClick: () => router.push('/settings/rspamd'),
		})
	}
	return actions
}

const columns: DataTableColumns<DockerService> = [
	{
		key: 'Names',
		title: t('settings.service.columns.name'),
		ellipsis: { tooltip: true },
		render: row => nameOf(row).replace(/^\//, ''),
	},
	{
		key: 'State',
		title: t('settings.service.columns.status'),
		width: 130,
		render: row => (
			<NTag size="small" bordered={false} type={row.State === 'running' ? 'success' : 'error'}>
				{row.State === 'running'
					? t('settings.service.status.running')
					: t('settings.service.status.stopped')}
			</NTag>
		),
	},
	{
		key: 'Status',
		title: t('settings.service.columns.details'),
		ellipsis: { tooltip: true },
	},
	{
		key: 'action',
		title: t('common.columns.actions'),
		align: 'right',
		width: 300,
		render: row => <RowActions actions={getActions(row)} visible={3} />,
	},
]

const handleRestart = (row: DockerService) => {
	confirm({
		title: t('settings.service.restart.title'),
		content: t('settings.service.restart.confirm', { name: nameOf(row) }),
		confirmText: t('common.actions.restart'),
		onConfirm: async () => {
			await restartService({ container_id: row.Id })
			getList()
		},
	})
}

const [ConfigModal, configModalApi] = useModal({
	component: ServiceConfig,
})

const handleShowConfig = (row: DockerService) => {
	configModalApi.setState({ row })
	configModalApi.open()
}

const getList = async () => {
	loading.value = true
	try {
		const res = await getServiceList()
		if (isArray<DockerService>(res)) {
			serviceList.value = res
		}
	} catch {
		// The request layer has shown the message
	} finally {
		loading.value = false
	}
}

getList()
</script>
