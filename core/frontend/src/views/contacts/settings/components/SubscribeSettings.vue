<template>
	<bt-form>
		<setting-section :title="$t('contacts.settings.subscribeSettings.signUp.title')" :text="$t('contacts.settings.subscribeSettings.signUp.text')">
			<n-form-item :label="$t('contacts.settings.subscribeSettings.listType.label')">
				<n-radio-group v-model:value="form.double_optin">
					<div v-for="item in listTypeOptions" :key="item.value" class="py-5px">
						<n-radio :value="item.value">{{ item.label }}</n-radio>
					</div>
				</n-radio-group>
			</n-form-item>
			<option-switch
				v-model:value="form.public_form"
				class="pt-0!"
				:label="$t('contacts.settings.subscribeSettings.publicForm.label')"
				:text="$t('contacts.settings.subscribeSettings.publicForm.description')">
			</option-switch>
		</setting-section>

		<setting-section
			v-if="form.double_optin === 1"
			:title="$t('contacts.settings.subscribeSettings.confirmEmail.emailContent')"
			:text="$t('contacts.settings.subscribeSettings.confirmEmail.text')">
			<n-form-item :label="$t('contacts.settings.emailSubject')">
				<n-input v-model:value="form.confirm_subject"></n-input>
			</n-form-item>
			<n-form-item :label="$t('contacts.settings.content')" :show-feedback="false">
				<editor v-model:value="form.confirm_mail_html"></editor>
			</n-form-item>
			<p class="hint">{{ $t('contacts.settings.ownLanguage') }}</p>
			<p class="hint">
				{{ $t('contacts.settings.subscribeSettings.confirmEmail.linkTip') }}
				<code>{{ `\{\{ ConfirmURL . \}\}` }}</code>
			</p>
		</setting-section>

		<setting-section
			:title="$t('contacts.settings.subscribeSettings.welcomeEmail.emailContent')"
			:text="$t('contacts.settings.subscribeSettings.welcomeEmail.enabledDescription', { sender })">
			<option-switch
				v-model:value="form.send_welcome_email"
				class="mb-16px pt-0!"
				:label="$t('contacts.settings.subscribeSettings.welcomeEmail.enable')">
			</option-switch>
			<template v-if="form.send_welcome_email === 1">
				<n-form-item :label="$t('contacts.settings.emailSubject')">
					<n-input v-model:value="form.welcome_subject"></n-input>
				</n-form-item>
				<n-form-item :label="$t('contacts.settings.content')" :show-feedback="false">
					<editor v-model:value="form.welcome_mail_html"></editor>
				</n-form-item>
				<p class="hint">{{ $t('contacts.settings.ownLanguage') }}</p>
				<p class="hint">
					{{ $t('contacts.settings.subscribeSettings.welcomeEmail.templateVariablesTip') }}
					<code>{{ `\{\{ .Subscriber.Email \}\}` }}</code>
					<code>{{ `\{\{ .Subscriber.name \}\}` }}</code>
				</p>
			</template>
		</setting-section>

		<setting-section :title="$t('contacts.settings.subscribeSettings.redirects.title')" :text="$t('contacts.settings.subscribeSettings.redirects.text')">
			<n-form-item v-if="form.double_optin === 1" :label="$t('contacts.settings.subscribeSettings.confirmEmail.redirectLink')">
				<n-input v-model:value="form.confirm_url" placeholder="https://"></n-input>
			</n-form-item>
			<n-form-item :label="$t('contacts.settings.subscribeSettings.welcomeEmail.redirectLink')">
				<n-input v-model:value="form.success_url" placeholder="https://"></n-input>
			</n-form-item>
			<n-form-item :label="$t('contacts.settings.subscribeSettings.alreadySubscribed.redirectLink')" :show-feedback="false">
				<n-input v-model:value="form.already_url" placeholder="https://"></n-input>
			</n-form-item>
		</setting-section>
		<div class="save">
			<n-button type="primary" @click="handleSave">
				{{ $t('common.actions.save') }}
			</n-button>
		</div>
	</bt-form>
</template>

<script lang="ts" setup>
import { saveSubscribeSetting } from '@/api/modules/contacts/group'
import { useContext } from '../hooks/useContext'
import type { GroupInfo } from '../types/base'

import OptionSwitch from '@/views/market/components/OptionSwitch.vue'
import SettingSection from '../../components/SettingSection.vue'
import Editor from './Editor.vue'

const { t } = useI18n()

const sender = ref('--')

const form = reactive({
	group_id: 0,
	double_optin: 1,
	public_form: 0,
	send_welcome_email: 1,
	welcome_subject: '',
	thank_you_subject: '',
	welcome_mail_html: '',
	welcome_mail_drag: '',
	success_url: '',
	confirm_subject: '',
	confirm_mail_html: '',
	confirm_mail_drag: '',
	confirm_url: '',
	already_url: '',
})

const listTypeOptions = [
	{ label: t('contacts.settings.subscribeSettings.listType.options.doubleOptin'), value: 1 },
	{ label: t('contacts.settings.subscribeSettings.listType.options.singleOptin'), value: 0 },
]

const { groupInfo, getInfo } = useContext()

const fillForm = (info: GroupInfo) => {
	form.group_id = info.id
	form.double_optin = info.double_optin
	form.public_form = info.public_form
	form.welcome_subject = info.welcome_subject
	form.send_welcome_email = info.send_welcome_email
	form.welcome_mail_html = info.welcome_mail_html
	form.welcome_mail_drag = info.welcome_mail_drag
	form.success_url = info.success_url
	form.confirm_subject = info.confirm_subject
	form.confirm_mail_html = info.confirm_mail_html
	form.confirm_mail_drag = info.confirm_mail_drag
	form.confirm_url = info.confirm_url
	form.already_url = info.already_url
	sender.value = info.sender
}

const handleSave = async () => {
	await saveSubscribeSetting(toRaw(form))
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

.hint {
	margin: 10px 0 0;
	color: var(--color-text-3);

	code {
		margin-left: 4px;
		font-family: var(--font-mono);
		font-size: 12px;
		color: var(--color-text-1);
	}
}
</style>
