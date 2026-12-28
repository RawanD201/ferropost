<template>
	<form-section :title="$t('market.task.edit.sections.message')">
		<n-form-item :label="$t('market.task.edit.from')">
			<from-select
				v-model:value="form.addresser"
				v-model:name="form.full_name"
				v-model:mailboxes="mailboxes">
			</from-select>
		</n-form-item>
		<n-form-item :label="$t('market.task.edit.displayName')" path="full_name">
			<n-input
				v-model:value="form.full_name"
				:placeholder="$t('market.task.edit.displayNamePlaceholder')">
			</n-input>
		</n-form-item>
		<n-form-item :label="$t('market.task.edit.moreSenders')">
			<div class="w-full">
				<more-senders
					v-model:value="form.more_senders"
					:sender="form.addresser"
					:mailboxes="mailboxes">
				</more-senders>
				<div v-if="form.more_senders.length" class="text-desc mt-4px">
					{{ $t('market.task.edit.moreSendersTip', { count: form.more_senders.length + 1 }) }}
				</div>
			</div>
		</n-form-item>
		<n-form-item :label="$t('market.task.edit.replyTo')" path="reply_to">
			<n-input
				v-model:value="form.reply_to"
				:placeholder="$t('market.task.edit.replyToPlaceholder')">
			</n-input>
		</n-form-item>
		<n-form-item :label="$t('market.task.edit.subject')" path="subject">
			<n-input
				v-model:value="form.subject"
				:placeholder="$t('market.task.edit.subjectPlaceholder')">
			</n-input>
		</n-form-item>
		<n-form-item :label="$t('market.task.edit.template')" path="template_id">
			<template-select
				v-model:value="form.template_id"
				v-model:content="content"
				class="flex-1"
				@list-ready="takeFromChat">
			</template-select>
			<n-button text type="primary" class="ml-12px" @click="router.push('/template')">
				{{ $t('common.actions.create') }}
			</n-button>
		</n-form-item>
		<n-form-item :label="$t('market.task.edit.files')" :show-feedback="false">
			<task-files v-model:value="form.attachments" :recipients="recipients" />
		</n-form-item>
	</form-section>
</template>

<script lang="ts" setup>
import { useGlobalStore } from '@/store'
import type { MailBox } from '@/views/mailbox/interface'
import type { Template } from '@/views/market/template/interface'
import type { TaskForm } from '../../taskForm'

import FormSection from '@/views/market/components/FormSection.vue'
import FromSelect from '../FromSelect.vue'
import MoreSenders from '../MoreSenders.vue'
import TaskFiles from '../TaskFiles.vue'
import TemplateSelect from '../TemplateSelect.vue'

const form = defineModel<TaskForm>('form', { required: true })

/** The HTML of the chosen template */
const content = defineModel<string>('content', { required: true })

defineProps<{ recipients: number }>()

const route = useRoute()

const router = useRouter()

const globalStore = useGlobalStore()

const mailboxes = ref<MailBox[]>([])

/** Coming from a chat with AskAI: the template and the subject made there */
const takeFromChat = (templates: Template[]) => {
	const { chat_id } = route.query
	const made = chat_id && templates.find(template => template.chat_id === chat_id)
	if (!made) return
	form.value.template_id = made.id
	form.value.subject = globalStore.temp_subject
	content.value = made.html_content
}
</script>
