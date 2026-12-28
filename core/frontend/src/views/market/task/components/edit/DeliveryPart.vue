<template>
	<form-section :title="$t('market.task.edit.sections.delivery')">
		<n-form-item :label="$t('market.task.edit.sendTime')" path="start_time">
			<n-radio-group v-model:value="form.later" class="lh-32px" @update:value="handleLater">
				<n-radio :value="false">{{ $t('market.task.edit.sendTimeNow') }}</n-radio>
				<n-radio :value="true">{{ $t('market.task.edit.sendTimeLater') }}</n-radio>
			</n-radio-group>
			<n-date-picker
				v-if="form.later"
				v-model:value="form.start_time"
				class="ml-16px flex-1"
				type="datetime"
				:is-date-disabled="isPastDay">
			</n-date-picker>
		</n-form-item>
		<n-form-item :label="$t('market.task.edit.threads')">
			<n-radio-group v-model:value="ownThreads" class="lh-32px">
				<n-radio :value="false">{{ $t('market.task.edit.threadsAuto') }}</n-radio>
				<n-radio :value="true">{{ $t('market.task.edit.threadsCustom') }}</n-radio>
			</n-radio-group>
			<n-input-number
				v-if="ownThreads"
				v-model:value="form.threads"
				class="ml-16px w-100px"
				:min="1"
				:max="100">
			</n-input-number>
		</n-form-item>
		<n-form-item :label="$t('market.task.edit.hourlyLimit')">
			<div>
				<div class="flex">
					<n-radio-group v-model:value="limited" class="lh-32px">
						<n-radio :value="false">{{ $t('market.task.edit.hourlyNone') }}</n-radio>
						<n-radio :value="true">{{ $t('market.task.edit.hourlyCustom') }}</n-radio>
					</n-radio-group>
					<n-input-number
						v-if="limited"
						v-model:value="form.emails_per_hour"
						class="ml-16px w-140px"
						:min="1"
						:max="1000000"
						:precision="0"
						:input-props="{ 'aria-label': $t('market.task.edit.hourlyLimit') }">
					</n-input-number>
				</div>
				<div v-if="duration" class="text-desc">
					{{ $t('market.task.edit.hourlyDuration', { time: duration }) }}
				</div>
			</div>
		</n-form-item>
		<n-form-item :label="$t('market.task.edit.remark')" :show-feedback="false">
			<n-input
				v-model:value="form.remark"
				:placeholder="$t('market.task.edit.remarkPlaceholder')">
			</n-input>
		</n-form-item>
	</form-section>
</template>

<script lang="ts" setup>
import { startOfDay } from 'date-fns'
import { formatDurationHighest } from '@/utils'
import type { TaskForm } from '../../taskForm'

import FormSection from '@/views/market/components/FormSection.vue'

const form = defineModel<TaskForm>('form', { required: true })

const props = defineProps<{ recipients: number }>()

const isPastDay = (time: number) => time < startOfDay(new Date()).getTime()

const handleLater = (later: boolean) => {
	if (!later) form.value.start_time = null
}

/** A number of one's own instead of 0, which leaves it to the server */
const own = (field: 'threads' | 'emails_per_hour', suggested: number) =>
	computed({
		get: () => form.value[field] !== 0,
		set: chosen => {
			form.value[field] = chosen ? suggested : 0
		},
	})

const ownThreads = own('threads', 5)

const limited = own('emails_per_hour', 500)

/** How long the whole group takes at the chosen limit */
const duration = computed(() => {
	const { emails_per_hour } = form.value
	if (!emails_per_hour || !props.recipients) return ''
	return formatDurationHighest((props.recipients / emails_per_hour) * 3600).toLowerCase()
})
</script>
