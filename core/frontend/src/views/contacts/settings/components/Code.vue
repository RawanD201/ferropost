<template>
	<div class="code">
		<pre>{{ value || '--' }}</pre>
		<n-button class="copy" size="small" @click="handleCopy">
			<template #icon><i class="i-lucide-copy"></i></template>
			{{ $t('common.actions.copy') }}
		</n-button>
	</div>
</template>

<script lang="ts" setup>
import { useCopy } from '@/hooks/useCopy'

const { value } = defineProps({
	value: {
		type: String,
		default: '',
	},
})

const { copyText } = useCopy()

const handleCopy = async () => {
	await copyText(value)
}
</script>

<style lang="scss" scoped>
.code {
	display: flex;
	align-items: flex-start;
	gap: 12px;
	padding: 8px 8px 8px 14px;
	background: var(--color-bg-1);
	border: 1px solid var(--color-border-1);
	border-radius: 8px;
}

pre {
	flex: 1;
	min-width: 0;
	max-height: 420px;
	margin: 0;
	padding: 5px 0;
	overflow: auto;
	font-family: var(--font-mono);
	font-size: 12px;
	line-height: 18px;
	color: var(--color-text-1);
}

.copy {
	flex: none;
}
</style>
