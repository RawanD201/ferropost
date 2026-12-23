<template>
	<modal :title="title" :width="520" :confirm-text="t('common.actions.save')">
		<bt-form ref="formRef" class="pt-8px" :model="form" :rules="rules">
			<n-form-item :label="t('settings.users.username')" path="username">
				<n-input
					v-model:value="form.username"
					:disabled="isEdit"
					:maxlength="32"
					:input-props="{ autocapitalize: 'off', autocomplete: 'off', spellcheck: false }">
				</n-input>
			</n-form-item>
			<n-form-item
				:label="t(isEdit ? 'settings.users.newPassword' : 'settings.users.password')"
				path="password"
				:show-require-mark="!isEdit">
				<n-input
					v-model:value="form.password"
					type="password"
					show-password-on="click"
					:placeholder="t(isEdit ? 'settings.users.passwordKeep' : 'settings.users.passwordHint')"
					:input-props="{ autocomplete: 'new-password' }">
				</n-input>
			</n-form-item>
			<n-form-item :label="t('settings.users.role')" path="role">
				<n-radio-group v-model:value="form.role" class="w-full">
					<div class="flex flex-col gap-10px">
						<n-radio v-for="role in userRoles" :key="role" class="m-0!" :value="role">
							{{ t(`settings.users.roles.${role}`) }}
							<div class="text-desc">{{ t(`settings.users.roleHelp.${role}`) }}</div>
						</n-radio>
					</div>
				</n-radio-group>
			</n-form-item>
			<n-form-item v-if="isEdit" :label="t('settings.users.active')" :show-feedback="false">
				<n-switch v-model:value="form.active"></n-switch>
			</n-form-item>
		</bt-form>
	</modal>
</template>

<script lang="ts" setup>
import { FormRules } from 'naive-ui'
import { useModal } from '@/hooks/modal/useModal'
import { addUser, editUser } from '@/api/modules/settings/users'
import { userRoles, type User, type UserRole } from '../types/base'

const { t } = useI18n()

const formRef = useTemplateRef('formRef')

const id = ref(0)

const isEdit = computed(() => id.value > 0)

const title = computed(() => t(isEdit.value ? 'settings.users.edit' : 'settings.users.add'))

const form = reactive({
	username: '',
	password: '',
	role: 'marketing' as UserRole | '',
	active: true,
})

const rules: FormRules = {
	username: {
		trigger: 'blur',
		validator: () =>
			/^\w{4,32}$/.test(form.username.trim()) || new Error(t('settings.users.validation.username')),
	},
	password: {
		trigger: 'blur',
		validator: () =>
			(isEdit.value && !form.password) ||
			form.password.length >= 8 ||
			new Error(t('settings.users.validation.password')),
	},
	role: {
		trigger: 'change',
		validator: () => form.role !== '' || new Error(t('settings.users.validation.role')),
	},
}

const [Modal, modalApi] = useModal({
	onChangeState: isOpen => {
		if (!isOpen) return
		const { row } = modalApi.getState<{ row: User | null }>()
		id.value = row?.id ?? 0
		form.username = row?.username ?? ''
		form.password = ''
		form.role = row ? row.role : 'marketing'
		form.active = row?.active ?? true
	},
	onConfirm: async () => {
		await formRef.value?.validate()
		const { username, password, role, active } = form
		if (isEdit.value) {
			await editUser({ id: id.value, role, active, password })
		} else {
			await addUser({ username: username.trim(), password, role })
		}
		const state = modalApi.getState<{ refresh: () => void }>()
		state.refresh()
	},
})
</script>
