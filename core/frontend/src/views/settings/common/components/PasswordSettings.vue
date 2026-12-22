<template>
	<setting-row :title="t('settings.common.security.password')" :help="t('settings.common.security.passwordHelp')">
		<form class="flex flex-col gap-12px" @submit.prevent="handleSave">
			<div>
				<n-input
					v-model:value="password"
					type="password"
					show-password-on="click"
					:placeholder="t('settings.common.security.newPassword')"
					:input-props="{ autocomplete: 'new-password', 'aria-label': t('settings.common.security.newPassword') }">
				</n-input>
				<password-strength-indicator v-if="password" :password="password" />
			</div>
			<n-form-item
				:show-label="false"
				:show-feedback="mismatch"
				:validation-status="mismatch ? 'error' : undefined"
				:feedback="t('settings.common.security.passwordMismatch')">
				<n-input
					v-model:value="repeated"
					type="password"
					show-password-on="click"
					:placeholder="t('settings.common.security.confirmPassword')"
					:input-props="{ autocomplete: 'new-password', 'aria-label': t('settings.common.security.confirmPassword') }">
				</n-input>
			</n-form-item>
			<div>
				<n-button attr-type="submit" :type="canSave ? 'primary' : 'default'" :disabled="!canSave">
					{{ t('settings.common.security.changePassword') }}
				</n-button>
			</div>
		</form>
	</setting-row>
</template>

<script lang="ts" setup>
import { setSystemConfigKey } from '@/api/modules/settings/common'
import PasswordStrengthIndicator from './PasswordStrengthIndicator.vue'
import SettingRow from './SettingRow.vue'

const { t } = useI18n()

const password = ref('')

const repeated = ref('')

const mismatch = computed(() => repeated.value !== '' && repeated.value !== password.value)

const canSave = computed(() => password.value !== '' && repeated.value === password.value)

const handleSave = async () => {
	if (!canSave.value) return
	await setSystemConfigKey({ key: 'admin_password', value: password.value })
	password.value = ''
	repeated.value = ''
}
</script>
