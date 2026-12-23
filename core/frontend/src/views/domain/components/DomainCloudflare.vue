<template>
	<section class="cloudflare">
		<div class="head">
			<div>
				<h3 class="title">{{ t('domain.cloudflare.title') }}</h3>
				<p class="help">{{ message }}</p>
				<router-link v-if="canConnect" to="/settings/common?section=network">
					{{ t('domain.cloudflare.connect') }}
				</router-link>
			</div>
			<n-button v-if="!steps.length" :loading="loading" @click="handleShow">
				{{ t('domain.cloudflare.show') }}
			</n-button>
		</div>

		<template v-if="steps.length">
			<ul class="steps">
				<li v-for="step in steps" :key="step.record" class="step">
					<div>
						<div class="record">{{ t(`domain.dns.records.${step.record}.title`) }}</div>
						<div :class="states[state(step)].color" class="state">
							<i :class="states[state(step)].icon"></i>
							{{ t(`domain.cloudflare.states.${state(step)}`) }}
						</div>
					</div>
					<div class="min-w-0">
						<div class="content">{{ step.type }} {{ step.name }}</div>
						<div class="content text-default">{{ step.value }}</div>
						<div v-if="step.current.length && state(step) !== 'saved'" class="note">
							{{ t('domain.cloudflare.now', { value: step.current.join(', ') }) }}
						</div>
						<div v-if="step.error" class="note text-error">{{ step.error }}</div>
						<div v-else-if="step.reason" class="note">
							{{ t(`domain.cloudflare.reasons.${step.reason}`) }}
						</div>
					</div>
				</li>
			</ul>
			<n-flex justify="end">
				<n-button @click="reset">
					{{ applied || !changes ? t('common.actions.close') : t('common.actions.cancel') }}
				</n-button>
				<n-button v-if="!applied && changes" type="primary" :loading="saving" @click="handleApply">
					{{ t('domain.cloudflare.apply', { count: changes }) }}
				</n-button>
			</n-flex>
		</template>
	</section>
</template>

<script lang="ts" setup>
import { isObject } from '@/utils'
import { useUserStore } from '@/store'
import { canOpen } from '@/router/access'
import {
	applyCloudflarePlan,
	getCloudflarePlan,
	type CloudflarePlan,
	type CloudflareStep,
} from '@/api/modules/cloudflare'

const props = defineProps<{
	domain: string
}>()

const { t } = useI18n()

const userStore = useUserStore()

const plan = ref<CloudflarePlan | null>(null)

const applied = ref(false)

const loading = ref(false)

const saving = ref(false)

const steps = computed(() => plan.value?.steps || [])

const changes = computed(() => steps.value.filter(step => step.action !== 'manual').length)

const canConnect = computed(
	() =>
		plan.value?.connected === false &&
		canOpen(userStore.account?.pages || [], '/settings/common')
)

const message = computed(() => {
	if (!plan.value) return t('domain.cloudflare.intro')
	if (!plan.value.connected) return t('domain.cloudflare.notConnected')
	if (!plan.value.zone) return t('domain.cloudflare.otherAccount')
	if (applied.value) return t('domain.cloudflare.applied')
	if (!steps.value.length) return t('domain.cloudflare.nothing')
	if (plan.value.zone.status !== 'active') return t('domain.cloudflare.pending')
	return t('domain.cloudflare.review')
})

const states = {
	add: { icon: 'i-lucide-plus', color: 'text-primary' },
	change: { icon: 'i-lucide-pencil', color: 'text-primary' },
	manual: { icon: 'i-lucide-hand', color: 'text-warning' },
	saved: { icon: 'i-lucide-circle-check', color: 'text-success' },
	failed: { icon: 'i-lucide-circle-alert', color: 'text-error' },
}

const state = (step: CloudflareStep) => {
	if (step.error) return 'failed'
	return applied.value && step.action !== 'manual' ? 'saved' : step.action
}

const reset = () => {
	plan.value = null
	applied.value = false
}

const handleShow = async () => {
	loading.value = true
	try {
		const res = await getCloudflarePlan({ domain: props.domain })
		if (isObject<CloudflarePlan>(res)) plan.value = res
	} finally {
		loading.value = false
	}
}

const handleApply = async () => {
	saving.value = true
	try {
		const res = await applyCloudflarePlan({ domain: props.domain })
		if (Array.isArray(res) && plan.value) {
			plan.value = { ...plan.value, steps: res }
			applied.value = true
		}
	} finally {
		saving.value = false
	}
}

watch(() => props.domain, reset)
</script>

<style lang="scss" scoped>
.cloudflare {
	padding: 16px 0;
	border-bottom: 1px solid var(--color-border-1);
}

.head {
	display: flex;
	align-items: center;
	justify-content: space-between;
	gap: 32px;
}

.title {
	margin: 0;
	font-size: 14px;
	font-weight: 600;
	color: var(--color-text-1);
}

.help {
	margin: 4px 0 0;
	color: var(--color-text-2);
}

.steps {
	margin: 12px 0;
	padding: 0;
	list-style: none;
}

.step {
	display: grid;
	grid-template-columns: 160px minmax(0, 1fr);
	gap: 24px;
	padding: 10px 0;
	border-top: 1px solid var(--color-border-1);

	@media (max-width: 760px) {
		grid-template-columns: minmax(0, 1fr);
	}
}

.record {
	font-weight: 500;
	color: var(--color-text-1);
}

.state {
	display: flex;
	align-items: center;
	gap: 6px;
	margin-top: 2px;
}

.content {
	font-family: var(--font-mono);
	font-size: 12px;
	line-height: 20px;
	overflow-wrap: anywhere;
}

.note {
	margin-top: 2px;
	font-size: 12px;
	overflow-wrap: anywhere;
	color: var(--color-text-3);

	&.text-error {
		color: var(--color-error-1);
	}
}
</style>
