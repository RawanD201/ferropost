<template>
	<div class="task-edit">
		<div class="task-edit-body">
			<page-head
				:title="isEdit ? $t('market.task.edit.editTitle') : $t('market.task.edit.addTitle')"
				@back="handleGoBack">
			</page-head>
			<div class="columns">
				<bt-form ref="formRef" class="sheet" :model="form" :rules="rules">
					<section class="group">
						<h2 class="group-title">{{ $t('market.task.edit.sections.message') }}</h2>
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
									{{
										$t('market.task.edit.moreSendersTip', { count: form.more_senders.length + 1 })
									}}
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
						<n-form-item
							:label="$t('market.task.edit.template')"
							path="template_id">
							<template-select
								v-model:value="form.template_id"
								v-model:content="templateContent"
								class="flex-1"
								@list-ready="findTemplateId">
							</template-select>
							<n-button text type="primary" class="ml-12px" @click="handleGoTemplate">
								{{ t('common.actions.create') }}
							</n-button>
						</n-form-item>
						<n-form-item :label="$t('market.task.edit.files')" :show-feedback="false">
							<task-files v-model:value="form.attachments" :recipients="recipientsCount" />
						</n-form-item>
					</section>

					<section class="group">
						<h2 class="group-title">{{ $t('market.task.edit.sections.recipients') }}</h2>
						<n-form-item :label="$t('market.task.edit.group')" path="group_id">
							<group-select
								v-model:value="form.group_id"
								v-model:label="groupName"
								:disabled="isEdit"
								:show-create="!isEdit"
								@update:value="handleUpdateGroup">
							</group-select>
						</n-form-item>
						<n-form-item :label="$t('market.task.edit.tags')" path="tag_ids">
							<n-select
								v-model:value="form.tag_logic"
								class="tag-logic"
								:options="logicOptions"
								:disabled="isEdit || !form.group_id">
							</n-select>
							<tag-select
								v-model:value="form.tag_ids"
								:group-id="form.group_id"
								:disabled="isEdit || !form.group_id">
							</tag-select>
						</n-form-item>
						<i18n-t tag="div" scope="global" keypath="market.task.edit.recipientsCount">
							<template #count>
								<b class="text-basic">{{ recipientsCount }}</b>
							</template>
						</i18n-t>
					</section>

					<section class="group">
						<h2 class="group-title">{{ $t('market.task.edit.sections.delivery') }}</h2>
						<n-form-item :label="t('market.task.edit.sendTime')" path="start_time">
							<n-radio-group v-model:value="sendTimeType" class="lh-32px" @update:value="handleUpdateSend">
								<n-radio :value="0">{{ t('market.task.edit.sendTimeNow') }}</n-radio>
								<n-radio :value="1">{{ t('market.task.edit.sendTimeLater') }}</n-radio>
							</n-radio-group>
							<n-date-picker
								v-if="sendTimeType === 1"
								v-model:value="form.start_time"
								class="ml-16px flex-1"
								type="datetime"
								:is-date-disabled="isPastDay">
							</n-date-picker>
						</n-form-item>
						<n-form-item :label="$t('market.task.edit.threads')">
							<n-radio-group v-model:value="threadsType" class="lh-32px" @update:value="handleUpdateThread">
								<n-radio :value="0">{{ $t('market.task.edit.threadsAuto') }}</n-radio>
								<n-radio :value="1">{{ $t('market.task.edit.threadsCustom') }}</n-radio>
							</n-radio-group>
							<n-input-number
								v-if="threadsType === 1"
								v-model:value="form.threads"
								class="ml-16px w-100px"
								:min="1"
								:max="100">
							</n-input-number>
						</n-form-item>
						<n-form-item :label="$t('market.task.edit.hourlyLimit')">
							<div>
								<div class="flex">
									<n-radio-group
										v-model:value="hourlyType"
										class="lh-32px"
										@update:value="handleUpdateHourly">
										<n-radio :value="0">{{ $t('market.task.edit.hourlyNone') }}</n-radio>
										<n-radio :value="1">{{ $t('market.task.edit.hourlyCustom') }}</n-radio>
									</n-radio-group>
									<n-input-number
										v-if="hourlyType === 1"
										v-model:value="form.emails_per_hour"
										class="ml-16px w-140px"
										:min="1"
										:max="1000000"
										:precision="0"
										:input-props="{ 'aria-label': $t('market.task.edit.hourlyLimit') }">
									</n-input-number>
								</div>
								<div v-if="hourlyDuration" class="text-desc">
									{{ $t('market.task.edit.hourlyDuration', { time: hourlyDuration }) }}
								</div>
							</div>
						</n-form-item>
						<n-form-item :label="$t('market.task.edit.remark')" :show-feedback="false">
							<n-input
								v-model:value="form.remark"
								:placeholder="$t('market.task.edit.remarkPlaceholder')">
							</n-input>
						</n-form-item>
					</section>

					<section class="group">
						<h2 class="group-title mb-4px!">{{ $t('market.task.edit.sections.options') }}</h2>
						<option-switch
							v-model:value="form.unsubscribe"
							:label="$t('market.task.edit.unsubscribeLink')"
							:text="$t('market.task.edit.unsubscribeTip')">
						</option-switch>
						<option-switch
							v-model:value="form.track_open"
							:label="$t('market.task.edit.trackOpen')"
							:text="$t('market.task.edit.trackOpenTip')">
						</option-switch>
						<option-switch
							v-model:value="form.track_click"
							:label="$t('market.task.edit.trackClick')"
							:text="$t('market.task.edit.trackClickTip')">
						</option-switch>
						<option-switch
							v-model:value="form.warmup"
							:label="$t('market.task.edit.ipWarmup')"
							:text="$t('market.task.edit.ipWarmupTip')">
						</option-switch>
					</section>
				</bt-form>

				<aside class="sheet preview">
					<dl class="envelope">
						<dt>{{ t('market.task.edit.from') }}</dt>
						<dd>
							<span v-if="form.full_name" class="mr-6px">{{ form.full_name }}</span>
							<span class="font-mono text-desc">{{ form.addresser || '--' }}</span>
						</dd>
						<dt>{{ t('market.task.edit.to') }}</dt>
						<dd>{{ groupName || '--' }}</dd>
						<dt>{{ t('market.task.edit.subject') }}</dt>
						<dd class="font-500">{{ form.subject || '--' }}</dd>
					</dl>
					<div class="preview-content">
						<bt-preview v-if="templateContent" :value="templateContent" />
						<div v-else class="preview-empty">{{ t('market.task.edit.preview.empty') }}</div>
					</div>
					<div class="preview-test">
						<n-input
							v-model:value="testEmail"
							:placeholder="$t('market.task.edit.testEmailPlaceholder')"
							:input-props="{ 'aria-label': $t('market.task.edit.testEmail') }"
							@keyup.enter="handleSendTest">
						</n-input>
						<n-button @click="handleSendTest">
							{{ $t('market.task.edit.sendTest') }}
						</n-button>
						<n-button @click="handleSpamCheck">
							{{ $t('market.task.edit.spamCheck') }}
						</n-button>
					</div>
				</aside>
			</div>
		</div>

		<spam-score-modal />

		<div class="action-buttons">
			<n-button type="primary" @click="handleSubmit">{{ submitText }}</n-button>
			<n-button quaternary @click="handleGoBack">{{ $t('common.actions.cancel') }}</n-button>
		</div>
	</div>
</template>

<script lang="ts" setup>
import { startOfDay } from 'date-fns'
import { FormRules } from 'naive-ui'
import { useGlobalStore } from '@/store'
import { confirm, formatDurationHighest, isObject, Message } from '@/utils'
import { getContactTagCount } from '@/api/modules/contacts/group'
import {
	addTask,
	checkSpamScore,
	getTaskDetails,
	sendTestEmail,
	updateTask,
} from '@/api/modules/market/task'
import { useModal } from '@/hooks/modal/useModal'
import { fileParams } from './files'
import { Task, TaskFile } from './interface'
import { Template } from '../template/interface'
import type { MailBox } from '@/views/mailbox/interface'

import PageHead from '../components/PageHead.vue'
import OptionSwitch from '../components/OptionSwitch.vue'
import FromSelect from './components/FromSelect.vue'
import GroupSelect from './components/GroupSelect.vue'
import TagSelect from './components/TagSelect.vue'
import TemplateSelect from './components/TemplateSelect.vue'
import MoreSenders from './components/MoreSenders.vue'
import TaskFiles from './components/TaskFiles.vue'
import SpamScore from './components/SpamScore.vue'

const { t } = useI18n()

const route = useRoute()
const router = useRouter()

const globalStore = useGlobalStore()

const formRef = useTemplateRef('formRef')

const isEdit = ref(false)

const taskId = ref(0)

const form = reactive({
	addresser: null as null | string,
	full_name: '',
	subject: '',
	group_id: null as null | number,
	template_id: null as null | number,
	is_record: 1,
	unsubscribe: 1,
	warmup: 0,
	threads: 0,
	emails_per_hour: 0 as number | null,
	start_time: null as number | null,
	remark: '',
	tag_ids: [] as number[],
	tag_logic: 'OR',
	track_click: 1,
	track_open: 1,
	reply_to: '',
	more_senders: [] as string[],
	attachments: [] as TaskFile[],
})

const logicOptions = ['OR', 'AND', 'NOT'].map(value => ({
	label: t(`market.task.edit.tagLogicOptions.${value}`),
	value,
}))

const rules: FormRules = {
	full_name: {
		trigger: ['blur', 'input'],
		validator: () => {
			if (form.full_name === '') {
				return new Error(t('market.task.edit.validation.displayNameRequired'))
			}
			return true
		},
	},
	reply_to: {
		trigger: 'blur',
		validator: () => {
			if (form.reply_to && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(form.reply_to.trim())) {
				return new Error(t('market.task.edit.validation.replyToInvalid'))
			}
			return true
		},
	},
	subject: {
		trigger: ['blur', 'input'],
		validator: () => {
			if (form.subject === '') {
				return new Error(t('market.task.edit.validation.subjectRequired'))
			}
			return true
		},
	},
	group_id: {
		trigger: 'change',
		validator: () => {
			if (!form.group_id) {
				return new Error(t('market.task.edit.validation.recipientsRequired'))
			}
			return true
		},
	},
	template_id: {
		trigger: 'change',
		validator: () => {
			if (form.template_id === null) {
				return new Error(t('market.task.edit.validation.templateRequired'))
			}
			return true
		},
	},
	start_time: {
		validator: () => {
			if (sendTimeType.value === 1 && form.start_time === null) {
				return new Error(t('market.task.edit.validation.sendTimeRequired'))
			}
			return true
		},
	},
}

const mailboxes = ref<MailBox[]>([])

const groupName = ref<string>('')

const recipientsCount = ref(0)

const threadsType = ref(0)

const hourlyType = ref(0)

const sendTimeType = ref(0)

const testEmail = ref('')

const templateContent = ref('')

const handleGoTemplate = () => {
	router.push('/template')
}

const handleUpdateThread = (val: number) => {
	if (val === 0) {
		form.threads = 0
	} else {
		form.threads = 5
	}
}

const handleUpdateHourly = (val: number) => {
	form.emails_per_hour = val === 0 ? 0 : 500
}

/** How long the whole group takes at the chosen limit */
const hourlyDuration = computed(() => {
	if (!form.emails_per_hour || !recipientsCount.value) return ''
	const seconds = (recipientsCount.value / form.emails_per_hour) * 3600
	return formatDurationHighest(seconds).toLowerCase()
})

const isPastDay = (time: number) => time < startOfDay(new Date()).getTime()

const handleUpdateSend = () => {
	if (sendTimeType.value === 0) {
		form.start_time = null
	}
}

/** What a mail carries besides its template */
const getExtras = () => ({
	reply_to: form.reply_to.trim(),
	attachments: fileParams(form.attachments),
})

/** Whether there is a mail to test yet */
const hasMail = () => {
	if (!form.subject) {
		Message.error(t('market.task.edit.validation.subjectRequired'))
		return false
	}
	if (!form.template_id) {
		Message.error(t('market.task.edit.validation.templateRequired'))
		return false
	}
	return true
}

const [SpamScoreModal, spamScoreModalApi] = useModal({ component: SpamScore })

const handleSpamCheck = async () => {
	if (!hasMail()) return
	const result = await checkSpamScore({
		addresser: form.addresser || '',
		subject: form.subject,
		template_id: form.template_id || 0,
		...getExtras(),
	})
	spamScoreModalApi.setState({ result })
	spamScoreModalApi.open()
}

const handleSendTest = async () => {
	if (!testEmail.value) {
		Message.error(t('market.task.edit.validation.testEmailRequired'))
		return
	}
	if (!hasMail()) return

	await sendTestEmail({
		addresser: form.addresser || '',
		subject: form.subject,
		recipient: testEmail.value,
		template_id: form.template_id || 0,
		...getExtras(),
	})
}

const leave = () => {
	router.push('/market/task')
}

const handleGoBack = () => {
	if (!isEdit.value && !form.subject && !form.group_id) {
		leave()
	} else {
		confirm({
			title: t('market.task.edit.discard.title'),
			content: t('market.task.edit.discard.content'),
			confirmText: t('market.task.edit.discard.confirm'),
			confirmType: 'error',
			onConfirm: leave,
		})
	}
}

let countRequest = 0

const getRecipientCount = async () => {
	if (!form.group_id) {
		recipientsCount.value = 0
		return
	}

	const request = ++countRequest
	const res = await getContactTagCount({
		group_id: form.group_id,
		tag_ids: form.tag_ids,
		tag_logic: form.tag_logic,
	})
	// Only the answer to the latest question counts
	if (request === countRequest && isObject<{ total: number }>(res)) {
		recipientsCount.value = res.total
	}
}

watch(() => [form.group_id, form.tag_ids, form.tag_logic], getRecipientCount)

// Tags belong to one group
const handleUpdateGroup = () => {
	form.tag_ids = []
}

const submitText = computed(() => {
	if (isEdit.value) return t('common.actions.save')
	return sendTimeType.value === 0
		? t('market.task.edit.submitNow')
		: t('market.task.edit.submitLater')
})

const getParams = () => {
	let startTime = form.start_time
	if (sendTimeType.value === 0 || startTime === null) {
		startTime = Date.now()
	}
	return {
		track_open: form.track_open,
		track_click: form.track_click,
		addresser: form.addresser || '',
		full_name: form.full_name,
		subject: form.subject,
		group_id: form.group_id || 0,
		template_id: form.template_id || 0,
		is_record: form.is_record,
		unsubscribe: form.unsubscribe,
		warmup: form.warmup,
		threads: form.threads,
		emails_per_hour: form.emails_per_hour || 0,
		start_time: Math.floor(startTime / 1000),
		remark: form.remark,
		tag_ids: form.tag_ids,
		tag_logic: form.tag_logic,
		more_senders: form.more_senders.filter(name => name !== form.addresser),
		...getExtras(),
	}
}

const handleSubmit = async () => {
	try {
		await formRef.value?.validate()
		if (!isEdit.value) {
			await addTask(getParams())
		} else {
			await updateTask({
				task_id: taskId.value,
				...getParams(),
			})
		}
	} catch {
		// The form shows what is missing, a message what the server refused
		return
	}
	leave()
}

/**
 * @description Find templateId from template list
 */
function findTemplateId(list: Template[]) {
	if (route.query.chat_id) {
		const findRes = list.find(item => item.chat_id == route.query.chat_id)
		if (findRes) {
			form.template_id = findRes.id
			form.subject = globalStore.temp_subject
			templateContent.value = findRes.html_content
		}
	}
}

const initForm = async () => {
	const { task_id: id, type } = route.query
	if (type === 'edit') {
		taskId.value = Number(id)
		isEdit.value = true
	} else {
		taskId.value = 0
		isEdit.value = false
	}

	if (!id) return
	const res = await getTaskDetails({ id: Number(id) })
	if (isObject<Task>(res)) {
		form.addresser = res.addresser
		form.full_name = res.full_name
		form.subject = res.subject
		form.group_id = res.group_id
		form.template_id = res.template_id
		form.is_record = res.is_record
		form.unsubscribe = res.unsubscribe
		form.threads = res.threads
		threadsType.value = res.threads === 0 ? 0 : 1
		form.emails_per_hour = res.emails_per_hour
		hourlyType.value = res.emails_per_hour === 0 ? 0 : 1
		form.remark = res.remark
		form.tag_logic = res.tag_logic || 'AND'
		form.warmup = res.warmup
		form.tag_ids = res.tag_ids || []
		form.track_open = res.track_open
		form.track_click = res.track_click
		form.reply_to = res.reply_to
		form.more_senders = res.more_senders
		form.attachments = res.attachments
		// Keep the planned time; a copy starts without one
		if (isEdit.value && res.start_time * 1000 > Date.now()) {
			sendTimeType.value = 1
			form.start_time = res.start_time * 1000
		}
	}
}

initForm()
</script>

<style lang="scss" scoped>
.task-edit {
	display: flex;
	flex-direction: column;
	height: 100%;
	overflow: hidden;
}

.task-edit-body {
	flex: 1;
	min-height: 0;
	padding: 24px;
	overflow: auto;

	@media (max-width: 760px) {
		padding: 16px;
	}
}

.columns {
	display: grid;
	grid-template-columns: minmax(0, 11fr) minmax(0, 10fr);
	align-items: start;
	gap: 16px;

	@media (max-width: 760px) {
		grid-template-columns: minmax(0, 1fr);
	}
}

.sheet {
	background: var(--color-bg-1);
	border: 1px solid var(--color-border-1);
	border-radius: 8px;
}

.group {
	padding: 20px;

	& + & {
		border-top: 1px solid var(--color-border-1);
	}
}

.group-title {
	margin: 0 0 14px;
	font-size: 14px;
	font-weight: 600;
	color: var(--color-text-1);
}

.tag-logic {
	flex: none;
	width: 150px;
	margin-right: 8px;
}

// Stays in view next to the long form
.preview {
	position: sticky;
	top: 0;
	display: flex;
	flex-direction: column;
	height: calc(100vh - var(--header-height) - 156px);
	min-height: 420px;

	@media (max-width: 760px) {
		position: static;
		height: 560px;
	}
}

.envelope {
	display: grid;
	grid-template-columns: auto minmax(0, 1fr);
	gap: 4px 16px;
	margin: 0;
	padding: 16px 20px;
	border-bottom: 1px solid var(--color-border-1);

	dt {
		color: var(--color-text-3);
	}

	dd {
		margin: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		color: var(--color-text-1);
	}
}

.preview-content {
	flex: 1;
	min-height: 0;
	overflow: hidden;
}

.preview-empty {
	display: flex;
	align-items: center;
	justify-content: center;
	height: 100%;
	padding: 24px;
	text-align: center;
	color: var(--color-text-3);
}

.preview-test {
	display: flex;
	gap: 8px;
	padding: 12px 20px;
	border-top: 1px solid var(--color-border-1);

	@media (max-width: 760px) {
		flex-wrap: wrap;
	}
}

.action-buttons {
	display: flex;
	gap: 8px;
	padding: 12px 24px;
	background: var(--color-bg-1);
	border-top: 1px solid var(--color-border-1);
}
</style>
