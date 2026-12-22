<template>
	<modal
		:title="t('settings.common.alerts.dialog.title')"
		:width="520"
		:confirm-text="t('common.actions.save')">
		<bt-form class="pt-8px">
			<div class="grid grid-cols-2 gap-x-16px">
				<n-form-item :label="t('settings.common.alerts.dialog.name')">
					<n-input v-model:value="form.name" placeholder="Ferropost"></n-input>
				</n-form-item>
				<n-form-item :label="t('settings.common.alerts.dialog.senderEmail')">
					<n-input v-model:value="form.sender_email" placeholder="alerts@example.com"></n-input>
				</n-form-item>
				<n-form-item :label="t('settings.common.alerts.dialog.smtpServer')">
					<n-input v-model:value="form.smtp_server" placeholder="smtp.example.com"></n-input>
				</n-form-item>
				<n-form-item :label="t('settings.common.alerts.dialog.port')">
					<n-input-number
						v-model:value="form.smtp_port"
						class="w-full"
						:min="1"
						:max="65535"
						:show-button="false">
					</n-input-number>
				</n-form-item>
			</div>
			<n-form-item :label="t('settings.common.alerts.dialog.smtpPassword')">
				<n-input
					v-model:value="form.smtp_password"
					type="password"
					show-password-on="click"
					:placeholder="hasSaved ? t('settings.common.alerts.dialog.passwordKeep') : ''"
					:input-props="{ autocomplete: 'new-password' }">
				</n-input>
			</n-form-item>
			<n-form-item :label="t('settings.common.alerts.dialog.recipients')" :show-feedback="false">
				<n-input
					v-model:value="form.recipient_list"
					type="textarea"
					:rows="3"
					:placeholder="t('settings.common.alerts.dialog.recipientsPlaceholder')">
				</n-input>
			</n-form-item>
			<p class="mt-8px text-desc">{{ t('settings.common.alerts.dialog.test') }}</p>
		</bt-form>
	</modal>
</template>

<script lang="ts" setup>
import { useModal } from '@/hooks/modal/useModal'
import { setBlacklistAlertSettings } from '@/api/modules/settings/common'
import { useSettingsConfig } from '../hooks/useSettingsConfig'

const { t } = useI18n()

const { config, loadConfig } = useSettingsConfig()

const saved = computed(() => config.value.blacklist_config.alert_settings)

const hasSaved = computed(() => !!saved.value.smtp_server)

const form = reactive({
	name: '',
	sender_email: '',
	smtp_password: '',
	smtp_server: '',
	smtp_port: 465,
	recipient_list: '',
})

const [Modal] = useModal({
	onChangeState: isOpen => {
		if (!isOpen) return
		form.name = saved.value.name
		form.sender_email = saved.value.sender_email
		form.smtp_password = ''
		form.smtp_server = saved.value.smtp_server
		form.smtp_port = saved.value.smtp_port || 465
		form.recipient_list = (saved.value.recipient_list || []).join('\n')
	},
	onConfirm: async () => {
		await setBlacklistAlertSettings({
			...form,
			recipient_list: form.recipient_list
				.split('\n')
				.map(address => address.trim())
				.filter(Boolean),
		})
		loadConfig()
	},
})
</script>
