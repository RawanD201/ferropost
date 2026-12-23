<template>
	<bt-table-layout>
		<template #toolsLeft>
			<n-button type="primary" @click="openForm(null)">{{ t('settings.users.add') }}</n-button>
		</template>
		<template #table>
			<n-data-table :loading="loading" :columns="columns" :data="users" :scroll-x="820"></n-data-table>
		</template>
		<template #modal>
			<form-modal />
		</template>
	</bt-table-layout>
</template>

<script lang="tsx" setup>
import { DataTableColumns, NTag } from 'naive-ui'
import { storeToRefs } from 'pinia'
import { useUserStore } from '@/store'
import { confirm, formatTime, isArray } from '@/utils'
import { useModal } from '@/hooks/modal/useModal'
import { deleteUser, getUsers, turnOffTwoStep } from '@/api/modules/settings/users'
import RowActions from '@/components/base/bt-row-actions/index.vue'
import UserForm from './components/UserForm.vue'
import type { User } from './types/base'

const { t } = useI18n()

const { account } = storeToRefs(useUserStore())

const loading = ref(false)

const users = ref<User[]>([])

const load = async () => {
	loading.value = true
	try {
		const res = await getUsers()
		if (isArray<User>(res)) users.value = res
	} finally {
		loading.value = false
	}
}

const isOwn = (row: User) => row.username === account.value?.username

/** Why a user cannot be changed here */
const getNote = (row: User) => {
	if (row.main) return t('settings.users.main')
	return isOwn(row) ? t('settings.users.you') : ''
}

const getActions = (row: User) => [
	{ key: 'edit', label: t('common.actions.edit'), onClick: () => openForm(row) },
	{
		key: 'delete',
		label: t('common.actions.delete'),
		danger: true,
		onClick: () => handleDelete(row),
	},
	...(row.two_step
		? [{ key: 'twoStep', label: t('settings.users.twoStepOff.action'), onClick: () => handleTwoStep(row) }]
		: []),
]

const columns = computed<DataTableColumns<User>>(() => [
	{
		key: 'username',
		title: t('settings.users.username'),
		minWidth: 180,
		render: row => (
			<div>
				{row.username}
				{getNote(row) && <div class="text-desc">{getNote(row)}</div>}
			</div>
		),
	},
	{
		key: 'role',
		title: t('settings.users.role'),
		width: 160,
		render: row => (row.role ? t(`settings.users.roles.${row.role}`) : t('settings.users.otherRole')),
	},
	{
		key: 'two_step',
		title: t('settings.users.twoStep'),
		width: 140,
		render: row => t(row.two_step ? 'settings.users.on' : 'settings.users.off'),
	},
	{
		key: 'last_login',
		title: t('settings.users.lastLogin'),
		width: 170,
		render: row =>
			row.last_login ? formatTime(row.last_login, 'yyyy-MM-dd HH:mm') : t('settings.users.never'),
	},
	{
		key: 'active',
		title: t('settings.users.status'),
		width: 120,
		render: row => (
			<NTag size="small" bordered={false} type={row.active ? 'success' : 'default'}>
				{t(row.active ? 'settings.users.on' : 'settings.users.off')}
			</NTag>
		),
	},
	{
		key: 'actions',
		title: t('common.columns.actions'),
		align: 'right',
		width: 180,
		render: row => (row.main || isOwn(row) ? '' : <RowActions actions={getActions(row)} />),
	},
])

const [FormModal, formModalApi] = useModal({
	component: UserForm,
})

const openForm = (row: User | null) => {
	formModalApi.setState({ row, refresh: load })
	formModalApi.open()
}

const handleDelete = (row: User) => {
	confirm({
		title: t('settings.users.delete.title'),
		content: t('settings.users.delete.content', { name: row.username }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await deleteUser({ id: row.id })
			load()
		},
	})
}

const handleTwoStep = (row: User) => {
	confirm({
		title: t('settings.users.twoStepOff.title'),
		content: t('settings.users.twoStepOff.content', { name: row.username }),
		onConfirm: async () => {
			await turnOffTwoStep({ id: row.id })
			load()
		},
	})
}

load()
</script>
