<template>
	<form-section :title="$t('market.task.edit.sections.options')" close>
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
	</form-section>
</template>

<script lang="ts" setup>
import type { TaskForm } from '../../taskForm'

import FormSection from '@/views/market/components/FormSection.vue'
import OptionSwitch from '@/views/market/components/OptionSwitch.vue'

const form = defineModel<TaskForm>('form', { required: true })
</script>
