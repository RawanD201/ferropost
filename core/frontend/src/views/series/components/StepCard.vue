<template>
	<li class="step">
		<div class="step-head">
			<span class="step-number">{{ index + 1 }}</span>
			<span class="step-title">{{ step.subject || $t('series.step.untitled') }}</span>
			<n-button
				quaternary
				size="small"
				:disabled="index === 0"
				:aria-label="$t('series.step.up')"
				:title="$t('series.step.up')"
				@click="emit('move', -1)">
				<i class="i-lucide-arrow-up"></i>
			</n-button>
			<n-button
				quaternary
				size="small"
				:disabled="index === steps.length - 1"
				:aria-label="$t('series.step.down')"
				:title="$t('series.step.down')"
				@click="emit('move', 1)">
				<i class="i-lucide-arrow-down"></i>
			</n-button>
			<n-button
				quaternary
				size="small"
				:disabled="steps.length === 1"
				:aria-label="$t('common.actions.delete')"
				:title="$t('common.actions.delete')"
				@click="emit('remove')">
				<i class="i-lucide-trash-2"></i>
			</n-button>
		</div>
		<div class="step-body">
			<n-form-item
				:label="$t(index === 0 ? 'series.step.waitStart' : 'series.step.wait')"
				:show-feedback="false">
				<n-input-number
					v-model:value="step.amount"
					class="w-110px"
					:min="0"
					:max="maxWait(step.unit)"
					:precision="0">
				</n-input-number>
				<n-select v-model:value="step.unit" class="ml-8px w-130px!" :options="unitOptions"></n-select>
			</n-form-item>
			<n-form-item v-if="onlyOptions.length > 1" :label="$t('series.step.who')" :show-feedback="false">
				<div class="who">
					<n-select v-model:value="step.only_if" :options="onlyOptions"></n-select>
					<n-select
						v-if="asksMail(step.only_if)"
						v-model:value="step.about"
						:options="mailOptions"
						:placeholder="$t('series.step.whichMail')">
					</n-select>
					<n-select
						v-if="asksTag(step.only_if)"
						v-model:value="step.tag"
						filterable
						:options="tags"
						:placeholder="$t('series.edit.tagPlaceholder')">
					</n-select>
				</div>
			</n-form-item>
			<n-form-item :label="$t('market.task.edit.subject')" :show-feedback="false">
				<n-input
					v-model:value="step.subject"
					:placeholder="$t('market.task.edit.subjectPlaceholder')">
				</n-input>
			</n-form-item>
			<n-form-item :label="$t('market.task.edit.template')" :show-feedback="false">
				<n-select
					v-model:value="step.template_id"
					filterable
					:options="templates"
					:placeholder="$t('series.step.templatePlaceholder')">
				</n-select>
				<n-button
					class="ml-8px"
					:disabled="!step.template_id"
					@click="emit('preview')">
					{{ $t('common.actions.preview') }}
				</n-button>
			</n-form-item>
			<p v-if="problem" class="step-problem" role="alert">{{ $t(`series.problem.${problem}`) }}</p>
		</div>
	</li>
</template>

<script lang="ts" setup>
import type { SelectOption } from 'naive-ui'
import { asksMail, asksTag, earlier, maxWait, type StepForm, type StepProblem } from '../steps'
import type { OnlyIf } from '../interface'

const { steps, index, tags } = defineProps<{
	steps: StepForm[]
	index: number
	templates: SelectOption[]
	tags: SelectOption[]
	/** What is missing, once someone tried to save */
	problem: StepProblem | null
}>()

const emit = defineEmits<{ move: [by: number]; remove: []; preview: [] }>()

const step = defineModel<StepForm>('step', { required: true })

const { t } = useI18n()

const unitOptions = computed(() =>
	(['minutes', 'hours', 'days'] as const).map(value => ({ value, label: t(`common.unit.${value}`) }))
)

// The first mail has no earlier one, and a group may have no tags; a choice
// made before stays visible
const onlyOptions = computed(() => {
	const names: OnlyIf[] = ['everyone']
	if (index > 0 || asksMail(step.value.only_if)) {
		names.push('opened', 'not_opened', 'clicked', 'not_clicked')
	}
	if (tags.length > 0 || asksTag(step.value.only_if)) names.push('tagged', 'not_tagged')
	return names.map(value => ({ value, label: t(`series.only.${value}`) }))
})

const mailOptions = computed(() =>
	earlier(steps, step.value).map((item, at) => ({
		value: item.key,
		label: `${at + 1}. ${item.subject || t('series.step.untitled')}`,
	}))
)
</script>

<style lang="scss" scoped>
.step {
	border: 1px solid var(--color-border-1);
	border-radius: 8px;
	background: var(--color-bg-1);
}

.step-head {
	display: flex;
	align-items: center;
	gap: 4px;
	padding: 8px 8px 8px 16px;
	border-bottom: 1px solid var(--color-border-1);
}

.step-number {
	margin-right: 8px;
	color: var(--color-text-3);
}

.step-title {
	flex: 1;
	min-width: 0;
	overflow: hidden;
	text-overflow: ellipsis;
	white-space: nowrap;
	font-weight: 500;
	color: var(--color-text-1);
}

.step-body {
	display: flex;
	flex-direction: column;
	gap: 14px;
	padding: 16px;
}

.who {
	display: grid;
	flex: 1;
	grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
	gap: 8px;
	min-width: 0;
}

.step-problem {
	color: var(--color-error-1);
}
</style>
