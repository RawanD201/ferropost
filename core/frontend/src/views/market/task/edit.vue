<template>
	<edit-page
		:title="t(isEdit ? 'market.task.edit.editTitle' : 'market.task.edit.addTitle')"
		@back="handleGoBack">
		<div class="columns">
			<bt-form ref="formRef" class="sheet" :model="form" :rules="rules">
				<message-part v-model:form="form" v-model:content="content" :recipients="recipients" />
				<recipients-part
					v-model:form="form"
					v-model:group-name="groupName"
					:recipients="recipients"
					:fixed="isEdit" />
				<delivery-part v-model:form="form" :recipients="recipients" />
				<options-part v-model:form="form" />
			</bt-form>
			<task-preview class="sheet" :form="form" :group-name="groupName" :content="content" />
		</div>

		<template #actions>
			<n-button type="primary" @click="handleSubmit">{{ submitText }}</n-button>
			<n-button quaternary @click="handleGoBack">{{ t('common.actions.cancel') }}</n-button>
		</template>
	</edit-page>
</template>

<script lang="ts" setup>
import { confirm } from '@/utils'
import { useTaskForm } from './useTaskForm'

import EditPage from '../components/EditPage.vue'
import MessagePart from './components/edit/MessagePart.vue'
import RecipientsPart from './components/edit/RecipientsPart.vue'
import DeliveryPart from './components/edit/DeliveryPart.vue'
import OptionsPart from './components/edit/OptionsPart.vue'
import TaskPreview from './components/edit/TaskPreview.vue'

const { t } = useI18n()

const router = useRouter()

const formRef = useTemplateRef('formRef')

const { form, isEdit, rules, recipients, save } = useTaskForm()

const groupName = ref('')

const content = ref('')

const submitText = computed(() => {
	if (isEdit) return t('common.actions.save')
	return t(form.value.later ? 'market.task.edit.submitLater' : 'market.task.edit.submitNow')
})

const leave = () => {
	router.push('/market/task')
}

const handleGoBack = () => {
	if (!isEdit && !form.value.subject && !form.value.group_id) {
		leave()
		return
	}
	confirm({
		title: t('market.task.edit.discard.title'),
		content: t('market.task.edit.discard.content'),
		confirmText: t('market.task.edit.discard.confirm'),
		confirmType: 'error',
		onConfirm: leave,
	})
}

const handleSubmit = async () => {
	try {
		await formRef.value?.validate()
		await save()
	} catch {
		// The form shows what is missing, a message what the server refused
		return
	}
	leave()
}
</script>

<style lang="scss" scoped>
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
</style>
