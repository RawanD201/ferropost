<template>
	<div class="copy-value">
		<code class="value">{{ value || '–' }}</code>
		<n-button
			v-if="value"
			quaternary
			size="small"
			class="copy-button"
			:aria-label="`${$t('common.actions.copy')}: ${label}`"
			:title="$t('common.actions.copy')"
			@click="copyText(value)">
			<i :class="copied ? 'i-lucide-check text-success' : 'i-lucide-copy'"></i>
		</n-button>
	</div>
</template>

<script lang="ts" setup>
import { useCopy } from '@/hooks/useCopy'

defineProps({
	value: {
		type: String,
		default: '',
	},
	/** What the value is, for screen readers */
	label: {
		type: String,
		default: '',
	},
})

const { copyText, copied } = useCopy()
</script>

<style lang="scss" scoped>
.copy-value {
	display: flex;
	align-items: flex-start;
	gap: 4px;
	min-width: 0;
}

.value {
	padding: 4px 0;
	font-family: var(--font-mono);
	font-size: 12px;
	line-height: 20px;
	color: var(--color-text-1);
	word-break: break-all;
}

.copy-button {
	flex-shrink: 0;
	--n-padding: 0 7px !important;
	font-size: 14px;
}
</style>
