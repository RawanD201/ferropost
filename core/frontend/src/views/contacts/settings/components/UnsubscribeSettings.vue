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
				<p class="hint">{{ $t('contacts.settings.ownLanguage') }}</p>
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
import type { GroupInfo } from '../types/base'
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

const fillForm = (info: GroupInfo) => {
	form.group_id = info.id
	form.unsubscribe_subject = info.unsubscribe_subject
	form.unsubscribe_redirect_url = info.unsubscribe_redirect_url
	form.send_unsubscribe_email = info.send_unsubscribe_email
	form.unsubscribe_mail_html = info.unsubscribe_mail_html
	form.unsubscribe_mail_drag = info.unsubscribe_mail_drag
	sender.value = info.sender
}

const handleSave = async () => {
	await saveUnsubscribeSetting(toRaw(form))
	await getInfo()
	if (groupInfo.value) fillForm(groupInfo.value)
}

// Later answers do not fill the form: another tab's save must not undo edits here
watch(
	groupInfo,
	info => {
		if (info && info.id !== form.group_id) fillForm(info)
	},
	{ immediate: true }
)
</script>

<style lang="scss" scoped>
.hint {
	margin: 10px 0 0;
	color: var(--color-text-3);
}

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
