<template>
	<n-button
		quaternary
		class="icon-btn"
		:aria-label="t('layout.account.title')"
		:title="t('layout.account.title')"
		@click="show = true">
		<i class="i-lucide-circle-user"></i>
	</n-button>

	<n-modal
		v-model:show="show"
		preset="card"
		:title="t('layout.account.title')"
		style="width: 680px"
		content-style="padding: 0">
		<setting-row :title="account?.username || ''" :help="roleName">
			<form class="flex flex-col gap-12px" @submit.prevent="handleSave">
				<n-input
					v-for="field in fields"
					:key="field.key"
					v-model:value="form[field.key]"
					type="password"
					show-password-on="click"
					:placeholder="field.label"
					:input-props="{ autocomplete: field.autocomplete, 'aria-label': field.label }">
				</n-input>
				<div v-if="hint" class="hint">{{ hint }}</div>
				<div>
					<n-button attr-type="submit" :type="canSave ? 'primary' : 'default'" :disabled="!canSave">
						{{ t('settings.common.security.changePassword') }}
					</n-button>
				</div>
			</form>
		</setting-row>
		<two-step-settings />
	</n-modal>
</template>

<script lang="ts" setup>
import { storeToRefs } from 'pinia'
import { useUserStore } from '@/store'
import { changeOwnPassword } from '@/api/modules/user'
import SettingRow from '@/views/settings/common/components/SettingRow.vue'
import TwoStepSettings from '@/views/settings/common/components/TwoStepSettings.vue'

const { t } = useI18n()

const router = useRouter()

const userStore = useUserStore()
const { account } = storeToRefs(userStore)

const show = ref(false)

const empty = { current: '', next: '', repeated: '' }

const form = reactive({ ...empty })

const fields = computed(
	() =>
		[
			{ key: 'current', label: t('layout.account.password'), autocomplete: 'current-password' },
			{ key: 'next', label: t('settings.common.security.newPassword'), autocomplete: 'new-password' },
			{ key: 'repeated', label: t('settings.common.security.confirmPassword'), autocomplete: 'new-password' },
		] as const
)

const roleName = computed(() =>
	account.value?.role ? t(`settings.users.roles.${account.value.role}`) : ''
)

const hint = computed(() => {
	if (form.next && form.next.length < 8) return t('settings.users.validation.password')
	if (form.repeated && form.repeated !== form.next) return t('settings.common.security.passwordMismatch')
	return ''
})

const canSave = computed(() => form.current !== '' && form.repeated !== '' && !hint.value)

// Nothing typed stays behind
watch(show, () => Object.assign(form, empty))

const handleSave = async () => {
	if (!canSave.value) return
	try {
		await changeOwnPassword({ password: form.current, new_password: form.next })
	} catch {
		// The request showed why; the form stays open for another try
		return
	}
	show.value = false
	userStore.resetLoginInfo()
	router.push('/login')
}
</script>
