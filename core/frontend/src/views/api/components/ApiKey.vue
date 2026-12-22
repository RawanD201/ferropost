<template>
	<div class="flex items-center gap-4px">
		<n-ellipsis class="min-w-0 font-mono text-12px" :tooltip="{ contentStyle: { maxWidth: '300px' } }">
			{{ value }}
		</n-ellipsis>
		<n-button
			quaternary
			size="tiny"
			:aria-label="$t('common.actions.copy')"
			:title="$t('common.actions.copy')"
			@click="onCopy">
			<i class="i-lucide-copy text-14px"></i>
		</n-button>
	</div>
</template>

<script lang="ts" setup>
import { useCopy } from '@/hooks/useCopy'

interface Props {
	value: string | number
}

const props = withDefaults(defineProps<Props>(), {
	value: '',
})

const { copyText } = useCopy()

const onCopy = async () => {
	await copyText(`${props.value}`)
}
</script>
