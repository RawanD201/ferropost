<template>
	<div class="bt-code">
		<pre class="code">{{ code }}</pre>
		<n-button
			quaternary
			size="small"
			:aria-label="$t('common.actions.copy')"
			:title="$t('common.actions.copy')"
			@click="copyText(code)">
			<i class="text-15px" :class="copied ? 'i-lucide-check' : 'i-lucide-copy'"></i>
		</n-button>
	</div>
</template>

<script lang="ts" setup>
import { useCopy } from '@/hooks/useCopy'

defineProps({
	code: {
		type: String,
		default: '',
	},
})

const { copied, copyText } = useCopy()
</script>

<style lang="scss" scoped>
.bt-code {
	display: flex;
	align-items: flex-start;
	gap: 8px;
	width: 100%;
	padding: 6px 6px 6px 14px;
	border: 1px solid var(--color-border-1);
	border-radius: var(--radius);
	background: var(--color-bg-3);
}

.code {
	flex: 1;
	min-width: 0;
	padding: 5px 0;
	font-size: 12px;
	line-height: 18px;
	color: var(--color-text-1);
	overflow-wrap: anywhere;
}
</style>
