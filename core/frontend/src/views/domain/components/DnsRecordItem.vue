<template>
	<section class="record">
		<div>
			<h3 class="record-title">{{ title }}</h3>
			<div class="record-status" :class="status.color">
				<i :class="status.icon"></i>
				{{ status.text }}
			</div>
			<p class="record-help">{{ help }}</p>
			<slot></slot>
		</div>
		<dl class="record-fields">
			<dt>{{ $t('domain.dns.table.recordType') }}</dt>
			<dd class="record-type">{{ type }}</dd>
			<dt>{{ $t('domain.dns.table.host') }}</dt>
			<dd>
				<copy-value :value="host" :label="$t('domain.dns.table.host')"></copy-value>
			</dd>
			<dt>{{ $t('domain.dns.table.value') }}</dt>
			<dd>
				<copy-value :value="value" :label="$t('domain.dns.table.value')"></copy-value>
			</dd>
			<template v-if="priority">
				<dt>{{ $t('domain.dns.table.mxPriority') }}</dt>
				<dd>
					<copy-value :value="priority" :label="$t('domain.dns.table.mxPriority')"></copy-value>
				</dd>
			</template>
		</dl>
	</section>
</template>

<script lang="ts" setup>
import CopyValue from './CopyValue.vue'

const props = defineProps<{
	title: string
	help: string
	type: string
	host: string
	value: string
	valid: boolean
	priority?: string
	/** Works without it too */
	optional?: boolean
}>()

const { t } = useI18n()

const status = computed(() => {
	if (props.valid) {
		return { color: 'text-success', icon: 'i-lucide-circle-check', text: t('domain.dns.status.ok') }
	}
	if (props.optional) {
		return { color: 'text-desc', icon: 'i-lucide-circle-dashed', text: t('domain.dns.status.optional') }
	}
	return {
		color: 'text-warning',
		icon: 'i-lucide-circle-alert',
		text: t('domain.dns.status.notSet'),
	}
})
</script>

<style lang="scss" scoped>
.record {
	display: grid;
	grid-template-columns: 220px minmax(0, 1fr);
	gap: 32px;
	padding: 20px 0;

	@media (max-width: 760px) {
		grid-template-columns: minmax(0, 1fr);
		gap: 8px;
	}

	& + & {
		border-top: 1px solid var(--color-border-1);
	}
}

.record-title {
	margin: 0;
	font-size: 14px;
	line-height: 20px;
	font-weight: 600;
	color: var(--color-text-1);
}

.record-status {
	display: flex;
	align-items: center;
	gap: 6px;
	margin-top: 4px;
	font-weight: 500;
}

.record-help {
	margin: 8px 0 0;
	font-size: 12px;
	line-height: 18px;
	color: var(--color-text-3);
}

.record-fields {
	display: grid;
	grid-template-columns: 64px minmax(0, 1fr);
	align-content: start;
	margin: 0;

	dt {
		padding: 4px 0;
		font-size: 12px;
		line-height: 20px;
		color: var(--color-text-3);
	}

	dd {
		margin: 0;
		min-width: 0;
	}
}

.record-type {
	padding: 4px 0;
	font-family: var(--font-mono);
	font-size: 12px;
	line-height: 20px;
	font-weight: 600;
	color: var(--color-text-1);
}
</style>
