<template>
	<bt-form>
		<setting-section
			:title="$t('contacts.settings.unsubscribeSettings.redirectTitle')"
			:text="$t('contacts.settings.unsubscribeSettings.redirectText')">
			<n-form-item :label="$t('contacts.settings.unsubscribeSettings.redirectLink')">
				<n-input v-model:value="form.unsubscribe_redirect_url" placeholder="https://"></n-input>
			</n-form-item>
		</setting-section>
		<setting-section
			:title="$t('contacts.settings.unsubscribeSettings.emailPage')"
			:text="$t('contacts.settings.unsubscribeSettings.enabledDescription', { sender })">
			<option-switch
				v-model:value="form.send_unsubscribe_email"
				class="mb-16px pt-0!"
				:label="$t('contacts.settings.unsubscribeSettings.enable')">
			</option-switch>
			<template v-if="form.send_unsubscribe_email === 1">
				<n-form-item :label="$t('contacts.settings.unsubscribeSettings.subject')">
					<n-input v-model:value="form.unsubscribe_subject"></n-input>
				</n-form-item>
				<n-form-item :label="$t('contacts.settings.content')" :show-feedback="false">
					<editor v-model:value="form.unsubscribe_mail_html"></editor>
				</n-form-item>
			</template>
		</setting-section>
		<div class="save">
			<n-button type="primary" @click="handleSave">
				{{ $t('common.actions.save') }}
			</n-button>
		</div>
	</bt-form>
</template>

<script lang="ts" setup>
import { saveUnsubscribeSetting } from '@/api/modules/contacts/group'
import { useContext } from '../hooks/useContext'
import OptionSwitch from '@/views/market/components/OptionSwitch.vue'
import SettingSection from '../../components/SettingSection.vue'
import Editor from './Editor.vue'

const { groupInfo, getInfo } = useContext()

const sender = ref('--')

const form = reactive({
	group_id: 0,
	send_unsubscribe_email: 0,
	unsubscribe_subject: '',
	unsubscribe_redirect_url: '',
	unsubscribe_mail_html: '',
	unsubscribe_mail_drag: '',
})

const handleSave = async () => {
	await saveUnsubscribeSetting(toRaw(form))
	getInfo()
}

watchEffect(() => {
	if (groupInfo.value) {
		form.group_id = groupInfo.value.id
		form.unsubscribe_subject = groupInfo.value.unsubscribe_subject
		form.unsubscribe_redirect_url = groupInfo.value.unsubscribe_redirect_url
		form.send_unsubscribe_email = groupInfo.value.send_unsubscribe_email
		form.unsubscribe_mail_html = groupInfo.value.unsubscribe_mail_html
		form.unsubscribe_mail_drag = groupInfo.value.unsubscribe_mail_drag
		sender.value = groupInfo.value.sender
	}
})
</script>

<style lang="scss" scoped>
// The form is long: saving stays in reach
.save {
	position: sticky;
	bottom: 0;
	z-index: 5;
	margin: 0 -24px -24px;
	padding: 12px 24px;
	background: var(--color-bg-2);
	border-top: 1px solid var(--color-border-1);
}
</style>
