<template>
	<form-section :title="$t('market.task.edit.sections.recipients')">
		<n-form-item :label="$t('market.task.edit.group')" path="group_id">
			<group-select
				v-model:value="form.group_id"
				v-model:label="groupName"
				:disabled="fixed"
				:show-create="!fixed"
				@update:value="forgetTags">
			</group-select>
		</n-form-item>
		<n-form-item :label="$t('market.task.edit.tags')" path="tag_ids">
			<n-select
				v-model:value="form.tag_logic"
				class="tag-logic"
				:options="logicOptions"
				:disabled="fixed || !form.group_id">
			</n-select>
			<tag-select
				v-model:value="form.tag_ids"
				:group-id="form.group_id"
				:disabled="fixed || !form.group_id">
			</tag-select>
		</n-form-item>
		<i18n-t tag="div" scope="global" keypath="market.task.edit.recipientsCount">
			<template #count>
				<b class="text-basic">{{ recipients }}</b>
			</template>
		</i18n-t>
	</form-section>
</template>

<script lang="ts" setup>
import type { TaskForm } from '../../taskForm'

import FormSection from '@/views/market/components/FormSection.vue'
import GroupSelect from '../GroupSelect.vue'
import TagSelect from '../TagSelect.vue'

const form = defineModel<TaskForm>('form', { required: true })

const groupName = defineModel<string>('groupName', { required: true })

defineProps<{
	recipients: number
	/** The recipients of a planned campaign cannot be changed */
	fixed: boolean
}>()

const { t } = useI18n()

const logicOptions = ['OR', 'AND', 'NOT'].map(value => ({
	label: t(`market.task.edit.tagLogicOptions.${value}`),
	value,
}))

// Tags belong to one group
const forgetTags = () => {
	form.value.tag_ids = []
}
</script>

<style lang="scss" scoped>
.tag-logic {
	flex: none;
	width: 150px;
	margin-right: 8px;
}
</style>
