<template>
	<div class="p-24px">
		<div class="bt-title">{{ t('template.template') }}</div>
		<bt-table-layout>
			<template #toolsLeft>
				<n-button type="primary" @click="handleAdd">
					{{ t('market.template.actions.add') }}
				</n-button>
			</template>
			<template #toolsRight>
				<bt-search
					v-model:value="tableParams.keyword"
					:width="240"
					:placeholder="t('market.template.search.namePlaceholder')"
					@search="handleSearch">
				</bt-search>
			</template>
			<template #table>
				<n-data-table :loading="loading" :columns="columns" :data="tableList" :row-key="getRowKey">
					<template #empty>
						<bt-table-help v-if="searched" :title="t('market.template.empty.noMatch')" />
						<bt-table-help
							v-else
							:title="t('market.template.empty.title')"
							:text="t('market.template.empty.text')" />
					</template>
				</n-data-table>
			</template>
			<template #pageRight>
				<bt-table-page
					v-model:page="tableParams.page"
					v-model:page-size="tableParams.page_size"
					:item-count="tableTotal"
					@refresh="getTableData">
				</bt-table-page>
			</template>
			<template #modal>
				<form-modal />
				<preview-modal />
			</template>
		</bt-table-layout>
	</div>
	<create-tpl-modal ref="createTemplateModalRef" @confirm-type="handleConfirmTemplateType" />
</template>

<script lang="tsx" setup>
import { DataTableColumns, NButton, NInput, NTag } from 'naive-ui'
import { useModal } from '@/hooks/modal/useModal'
import { useTableData } from '@/hooks/useTableData'
import { confirm, formatTime } from '@/utils'
import {
	deleteTemplate,
	duplicateTemplate,
	getTemplateList,
	updateTemplate,
} from '@/api/modules/market/template'
import type { Template, TemplateParams } from './interface'

import BtRowActions from '@/components/base/bt-row-actions/index.vue'
import TemplateForm from './components/TemplateForm.vue'
import TemplatePreview from './components/TemplatePreview.vue'
import CreateTplModal from './components/CreateTplModal.vue'

const router = useRouter()

const { t } = useI18n()

const createTemplateModalRef = useTemplateRef('createTemplateModalRef')

const { tableParams, tableList, loading, tableTotal, getTableData } = useTableData<
	Template,
	TemplateParams
>({
	loading: true,
	immediate: true,
	params: {
		page: 1,
		page_size: 10,
		keyword: '',
	},
	fetchFn: getTemplateList,
})

const getRowKey = (row: Template) => row.id

// Whether the shown list is the result of a search
const searched = ref(false)

const handleSearch = async () => {
	await getTableData(true)
	searched.value = tableParams.value.keyword !== ''
}

// The template being renamed in the table
const renaming = reactive({ id: 0, name: '', saving: false })

const startRename = (row: Template) => {
	renaming.id = row.id
	renaming.name = row.temp_name
}

const cancelRename = () => {
	renaming.id = 0
}

const saveRename = async (row: Template) => {
	const name = renaming.name.trim()
	if (!name || renaming.saving) return
	if (name === row.temp_name) return cancelRename()
	renaming.saving = true
	try {
		await updateTemplate({
			id: row.id,
			temp_name: name,
			add_type: row.add_type,
			html_content: row.html_content,
			drag_data: row.drag_data,
		})
		row.temp_name = name
		cancelRename()
	} finally {
		renaming.saving = false
	}
}

const onRenameKeydown = (event: KeyboardEvent, row: Template) => {
	if (event.isComposing) return
	if (event.key === 'Enter') void saveRename(row)
	if (event.key === 'Escape') cancelRename()
}

const typeLabels: Record<number, string> = {
	0: t('market.template.types.html'),
	1: t('market.template.types.drag'),
	2: t('market.template.types.ai'),
}

const columns = ref<DataTableColumns<Template>>([
	{
		key: 'temp_name',
		title: t('market.template.columns.name'),
		minWidth: 240,
		render: row => {
			if (renaming.id === row.id) {
				return (
					<div class="name-edit">
						<NInput
							v-model:value={renaming.name}
							size="small"
							autofocus
							onKeydown={(event: KeyboardEvent) => onRenameKeydown(event, row)}
						/>
						<NButton
							text
							type="primary"
							loading={renaming.saving}
							disabled={!renaming.name.trim()}
							onClick={() => saveRename(row)}>
							{t('common.actions.save')}
						</NButton>
						<NButton text onClick={cancelRename}>
							{t('common.actions.cancel')}
						</NButton>
					</div>
				)
			}
			return (
				<div class="name">
					<NButton
						text
						type="primary"
						class="name-link"
						title={row.temp_name}
						onClick={() => handleEdit(row)}>
						{row.temp_name}
					</NButton>
					<NButton
						text
						class="name-rename"
						aria-label={t('market.template.actions.rename')}
						title={t('market.template.actions.rename')}
						onClick={() => startRename(row)}>
						<i class="i-lucide-pencil"></i>
					</NButton>
				</div>
			)
		},
	},
	{
		key: 'add_type',
		title: t('market.template.columns.type'),
		width: 180,
		render: row => (
			<NTag size="small" bordered={false}>
				{typeLabels[row.add_type]}
			</NTag>
		),
	},
	{
		key: 'create_time',
		title: t('market.template.columns.createdAt'),
		width: 200,
		render: row => <span class="whitespace-nowrap">{formatTime(row.create_time)}</span>,
	},
	{
		key: 'actions',
		title: t('common.columns.actions'),
		align: 'right',
		width: 180,
		render: row => (
			<BtRowActions
				actions={[
					{
						key: 'edit',
						label: t('common.actions.edit'),
						onClick: () => handleEdit(row),
					},
					{
						key: 'preview',
						label: t('common.actions.preview'),
						onClick: () => handlePreview(row.html_content),
					},
					{
						key: 'duplicate',
						label: t('market.template.actions.duplicate'),
						disabled: row.add_type === 2,
						onClick: () => handleDuplicate(row),
					},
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
	component: TemplateForm,
	state: {
		isEdit: false,
		refresh: getTableData,
		preview: (html: string) => {
			handlePreview(html)
		},
	},
})

const handleAdd = () => {
	createTemplateModalRef.value?.open()
}

const handleConfirmTemplateType = (type: string) => {
	createTemplateModalRef.value?.close()
	formModalApi.setState({ isEdit: false, type: type === 'Drag' ? 1 : 0, row: null })
	formModalApi.open()
}

const handleEdit = (row: Template) => {
	if (row.add_type === 2 && row.chat_id) {
		router.push({ name: 'ai-template', params: { chatId: row.chat_id } })
	} else {
		formModalApi.setState({ isEdit: true, row })
		formModalApi.open()
	}
}

const [PreviewModal, previewModalApi] = useModal({
	component: TemplatePreview,
})

const handlePreview = (html: string) => {
	previewModalApi.setState({ html })
	previewModalApi.open()
}

const handleDuplicate = async (row: Template) => {
	await duplicateTemplate({ id: row.id })
	getTableData()
}

const handleDelete = (row: Template) => {
	confirm({
		title: t('market.template.delete.title'),
		content: t('market.template.delete.confirm', { name: row.temp_name }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await deleteTemplate({ id: row.id })
			getTableData()
		},
	})
}
</script>

<style lang="scss" scoped>
:deep(.name),
:deep(.name-edit) {
	display: flex;
	align-items: center;
	gap: 8px;
}

:deep(.name-edit) {
	gap: 12px;

	.n-input {
		max-width: 320px;
	}
}

:deep(.name-link) {
	min-width: 0;

	.n-button__content {
		display: block;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
}

:deep(.name-rename) {
	flex: none;
	color: var(--color-text-3);
}
</style>
