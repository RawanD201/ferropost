<template>
	<span class="inline-flex items-center gap-6px">
		<n-spin v-if="status === 'applying'" :size="14"></n-spin>
		<i v-else :class="icon" :title="showLabel ? undefined : label"></i>
		<span v-if="showLabel">{{ label }}</span>
	</span>
</template>

<script lang="ts" setup>
const { status } = defineProps({
	status: {
		type: String,
		default: 'pending',
	},
	showLabel: {
		type: Boolean,
		default: false,
	},
})

const { t } = useI18n()

const icon = computed(() => {
	switch (status) {
		case 'applied':
			return 'i-lucide-circle-check text-success'
		case 'failed':
			return 'i-lucide-circle-x text-error'
		default:
			return 'i-lucide-clock text-desc'
	}
})

const label = computed(() => {
	switch (status) {
		case 'applied':
			return t('domain.ipSet.status.applied')
		case 'failed':
			return t('domain.ipSet.status.failed')
		case 'applying':
			return t('domain.ipSet.status.applying')
		default:
			return t('domain.ipSet.status.pending')
	}
})
</script>
