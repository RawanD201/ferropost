<template>
	<span v-if="!active" class="text-desc">{{ $t('smtp.status.disabled') }}</span>
	<n-tooltip v-else :disabled="!message">
		<template #trigger>
			<span
				class="inline-flex items-center gap-6px whitespace-nowrap"
				:class="value ? 'text-success' : 'text-warning'">
				<i :class="value ? 'i-lucide-circle-check' : 'i-lucide-circle-alert'"></i>
				{{ value ? $t('smtp.status.online') : $t('smtp.status.offline') }}
			</span>
		</template>
		{{ message }}
	</n-tooltip>
</template>

<script lang="ts" setup>
defineProps({
	/** The last connection check succeeded */
	value: {
		type: Boolean,
		default: false,
	},
	active: {
		type: Boolean,
		default: true,
	},
	/** What the check reported */
	message: {
		type: String,
		default: '',
	},
})
</script>
