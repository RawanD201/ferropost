<template>
	<div class="series-edit">
		<div class="series-edit-body">
			<page-head :title="t(id ? 'series.edit.editTitle' : 'series.add')" @back="handleBack">
			</page-head>
			<bt-form ref="formRef" class="columns" :model="form" :rules="rules">
				<div class="sheet">
					<section class="group">
						<n-form-item :label="t('series.columns.name')" path="name">
							<n-input
								v-model:value="form.name"
								:maxlength="100"
								:placeholder="t('series.edit.namePlaceholder')">
							</n-input>
						</n-form-item>
					</section>
					<section class="group">
						<h2 class="group-title">{{ t('series.edit.start') }}</h2>
						<n-form-item :label="t('market.task.edit.group')" path="group_id">
							<group-select
								v-model:value="form.group_id"
								:disabled="hasPeople"
								:show-create="!hasPeople"
								@update:value="handleUpdateGroup">
							</group-select>
						</n-form-item>
						<n-form-item :label="t('series.edit.startsOn')" path="starts_on">
							<div class="flex-1 min-w-0">
								<n-radio-group v-model:value="form.starts_on" class="lh-32px">
									<n-radio value="joined">{{ t('series.edit.joined') }}</n-radio>
									<n-radio value="tagged">{{ t('series.edit.tagged') }}</n-radio>
								</n-radio-group>
								<n-select
									v-if="form.starts_on === 'tagged'"
									v-model:value="form.tag_id"
									class="mt-8px"
									filterable
									:options="tagOptions"
									:placeholder="t('series.edit.tagPlaceholder')">
								</n-select>
								<p class="mt-6px text-desc">{{ t('series.edit.once') }}</p>
							</div>
						</n-form-item>
					</section>
					<section class="group">
						<h2 class="group-title">{{ t('series.edit.sender') }}</h2>
						<n-form-item :label="t('market.task.edit.from')" path="addresser">
							<from-select v-model:value="form.addresser" v-model:name="form.full_name"></from-select>
						</n-form-item>
						<n-form-item :label="t('market.task.edit.displayName')">
							<n-input
								v-model:value="form.full_name"
								:placeholder="t('market.task.edit.displayNamePlaceholder')">
							</n-input>
						</n-form-item>
						<n-form-item :label="t('market.task.edit.replyTo')" path="reply_to">
							<n-input
								v-model:value="form.reply_to"
								:placeholder="t('market.task.edit.replyToPlaceholder')">
							</n-input>
						</n-form-item>
						<option-switch
							v-model:value="form.warmup"
							:label="t('market.task.edit.ipWarmup')"
							:text="t('market.task.edit.ipWarmupTip')">
						</option-switch>
					</section>
				</div>

				<div>
					<ol class="steps">
						<step-card
							v-for="(step, index) in form.steps"
							:key="step.key"
							v-model:step="form.steps[index]"
							:steps="form.steps"
							:index="index"
							:templates="templateOptions"
							:tags="tagOptions"
							:problem="checked ? stepProblem(form.steps, step) : null"
							@move="by => (form.steps = moveStep(form.steps, index, by))"
							@remove="form.steps.splice(index, 1)"
							@preview="handlePreview(step)">
						</step-card>
					</ol>
					<n-button class="mt-12px" dashed block :disabled="form.steps.length >= 50" @click="handleAdd">
						{{ t('series.step.add') }}
					</n-button>
					<p class="mt-12px text-desc">{{ t('series.edit.branchHint') }}</p>
				</div>
			</bt-form>
		</div>

		<preview-modal />

		<div class="action-buttons">
			<n-button type="primary" @click="handleSave">{{ t('common.actions.save') }}</n-button>
			<n-button quaternary @click="handleBack">{{ t('common.actions.cancel') }}</n-button>
		</div>
	</div>
</template>

<script lang="ts" setup>
import type { FormRules } from 'naive-ui'
import { confirm, getNumber, isArray, isObject } from '@/utils'
import { getTemplateAll } from '@/api/modules/market/template'
import { getSeries, saveSeries } from '@/api/modules/market/series'
import { useModal } from '@/hooks/modal/useModal'
import { getTagAll } from '@/views/contacts/tags/service'
import type { Tag } from '@/views/contacts/tags/types'
import type { Template } from '@/views/market/template/interface'
import { moveStep, newStep, stepProblem, toForm, toParams, type StepForm } from './steps'
import type { SeriesDetails } from './interface'

import PageHead from '@/views/market/components/PageHead.vue'
import OptionSwitch from '@/views/market/components/OptionSwitch.vue'
import FromSelect from '@/views/market/task/components/FromSelect.vue'
import GroupSelect from '@/views/market/task/components/GroupSelect.vue'
import TemplatePreview from '@/views/template/components/TemplatePreview.vue'
import StepCard from './components/StepCard.vue'

const { t } = useI18n()

const route = useRoute()

const router = useRouter()

const id = getNumber(route.query.id || '0')

const formRef = useTemplateRef('formRef')

const form = reactive({
	name: '',
	group_id: null as number | null,
	starts_on: 'joined',
	tag_id: null as number | null,
	addresser: null as string | null,
	full_name: '',
	reply_to: '',
	warmup: 0,
	steps: [newStep()] as StepForm[],
})

/** Whether someone tried to save: from then on the mails say what they need */
const checked = ref(false)

/** With people in it, it keeps its group */
const hasPeople = ref(false)

const templates = ref<Template[]>([])

const templateOptions = computed(() =>
	templates.value.map(item => ({ value: item.id, label: item.temp_name }))
)

const tags = ref<Tag[]>([])

const tagOptions = computed(() =>
	tags.value
		.filter(item => item.group_id === form.group_id)
		.map(item => ({ value: item.id, label: item.name }))
)

const required = (missing: () => boolean, message: string) => ({
	trigger: ['blur', 'change'],
	validator: () => (missing() ? new Error(t(message)) : true),
})

const rules: FormRules = {
	name: required(() => !form.name.trim(), 'series.problem.name'),
	group_id: required(() => !form.group_id, 'market.task.edit.validation.recipientsRequired'),
	starts_on: required(() => form.starts_on === 'tagged' && !form.tag_id, 'series.problem.tag'),
	addresser: required(() => !form.addresser, 'series.problem.sender'),
	reply_to: required(
		() => !!form.reply_to && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(form.reply_to.trim()),
		'market.task.edit.validation.replyToInvalid'
	),
}

// Tags belong to one group
const handleUpdateGroup = () => {
	form.tag_id = null
	for (const step of form.steps) step.tag = null
}

const handleAdd = () => {
	form.steps.push({ ...newStep(), amount: 1 })
}

const [PreviewModal, previewModalApi] = useModal({ component: TemplatePreview })

const handlePreview = (step: StepForm) => {
	const row = templates.value.find(item => item.id === step.template_id)
	previewModalApi.setState({ html: row?.html_content })
	previewModalApi.open()
}

const snapshot = () => JSON.stringify({ ...form, addresser: '', full_name: '' })

let saved = snapshot()

const leave = () => {
	router.push(id ? `/series/${id}` : '/series')
}

const handleBack = () => {
	if (snapshot() === saved) {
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

const handleSave = async () => {
	checked.value = true
	try {
		await formRef.value?.validate()
	} catch {
		// The form shows what is missing
		return
	}
	if (form.steps.some(step => stepProblem(form.steps, step))) return
	const res = await saveSeries({
		id,
		name: form.name.trim(),
		group_id: form.group_id || 0,
		starts_on: form.starts_on,
		tag_id: form.tag_id || 0,
		addresser: form.addresser || '',
		full_name: form.full_name,
		reply_to: form.reply_to.trim(),
		warmup: form.warmup === 1,
		steps: toParams(form.steps),
	})
	if (isObject<{ id: number }>(res)) router.push(`/series/${res.id}`)
}

const getTemplates = async () => {
	const res = await getTemplateAll()
	if (isArray<Template>(res)) templates.value = res
}

const getTags = async () => {
	const res = await getTagAll({})
	if (isObject<{ list: Tag[] }>(res) && isArray<Tag>(res.list)) tags.value = res.list
}

const getDetails = async () => {
	if (!id) return
	const res = await getSeries(id)
	if (!isObject<SeriesDetails>(res)) return
	Object.assign(form, {
		name: res.name,
		group_id: res.group_id || null,
		starts_on: res.starts_on,
		tag_id: res.tag_id || null,
		addresser: res.addresser,
		full_name: res.full_name,
		reply_to: res.reply_to,
		warmup: Number(res.warmup),
		steps: toForm(res.steps),
	})
	hasPeople.value = res.running + res.done + res.left > 0
	saved = snapshot()
}

getTemplates()
getTags()
getDetails()
</script>

<style lang="scss" scoped>
.series-edit {
	display: flex;
	flex-direction: column;
	height: 100%;
	overflow: hidden;
}

.series-edit-body {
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
	grid-template-columns: minmax(0, 9fr) minmax(0, 11fr);
	align-items: start;
	gap: 16px;

	@media (max-width: 960px) {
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

.steps {
	display: flex;
	flex-direction: column;
	gap: 12px;
	margin: 0;
	padding: 0;
	list-style: none;
}

.action-buttons {
	display: flex;
	gap: 8px;
	padding: 12px 24px;
	background: var(--color-bg-1);
	border-top: 1px solid var(--color-border-1);
}
</style>
