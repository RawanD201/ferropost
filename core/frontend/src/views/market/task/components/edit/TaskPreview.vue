<template>
	<aside class="preview">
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
		<div class="content">
			<bt-preview v-if="content" :value="content" />
			<div v-else class="empty">{{ t('market.task.edit.preview.empty') }}</div>
		</div>
		<div class="tests">
			<n-input
				v-model:value="testEmail"
				:placeholder="t('market.task.edit.testEmailPlaceholder')"
				:input-props="{ 'aria-label': t('market.task.edit.testEmail') }"
				@keyup.enter="handleSendTest">
			</n-input>
			<n-button @click="handleSendTest">
				{{ t('market.task.edit.sendTest') }}
			</n-button>
			<n-button @click="handleSpamCheck">
				{{ t('market.task.edit.spamCheck') }}
			</n-button>
		</div>
		<spam-score-modal />
	</aside>
</template>

<script lang="ts" setup>
import { Message } from '@/utils'
import { checkSpamScore, sendTestEmail } from '@/api/modules/market/task'
import { useModal } from '@/hooks/modal/useModal'
import { mailParams, type TaskForm } from '../../taskForm'

import SpamScore from '../SpamScore.vue'

const props = defineProps<{
	form: TaskForm
	groupName: string
	/** The HTML of the chosen template */
	content: string
}>()

const { t } = useI18n()

const testEmail = ref('')

/** Whether there is a mail to test yet */
const hasMail = () => {
	if (!props.form.subject) {
		Message.error(t('market.task.edit.validation.subjectRequired'))
		return false
	}
	if (!props.form.template_id) {
		Message.error(t('market.task.edit.validation.templateRequired'))
		return false
	}
	return true
}

const [SpamScoreModal, spamScoreModalApi] = useModal({ component: SpamScore })

const handleSpamCheck = async () => {
	if (!hasMail()) return
	const result = await checkSpamScore(mailParams(props.form))
	spamScoreModalApi.setState({ result })
	spamScoreModalApi.open()
}

const handleSendTest = async () => {
	if (!testEmail.value) {
		Message.error(t('market.task.edit.validation.testEmailRequired'))
		return
	}
	if (!hasMail()) return
	await sendTestEmail({ ...mailParams(props.form), recipient: testEmail.value })
}
</script>

<style lang="scss" scoped>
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

.content {
	flex: 1;
	min-height: 0;
	overflow: hidden;
}

.empty {
	display: flex;
	align-items: center;
	justify-content: center;
	height: 100%;
	padding: 24px;
	text-align: center;
	color: var(--color-text-3);
}

.tests {
	display: flex;
	gap: 8px;
	padding: 12px 20px;
	border-top: 1px solid var(--color-border-1);

	@media (max-width: 760px) {
		flex-wrap: wrap;
	}
}
</style>
