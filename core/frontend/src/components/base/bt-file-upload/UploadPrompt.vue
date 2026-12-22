<template>
	<i class="drag-icon i-lucide-upload"></i>
	<div class="drag-text">{{ $t('components.upload.prompt.dragText') }}</div>
	<div v-if="suffix" class="drag-suffix">{{ $t('components.upload.prompt.supportedFiles', { suffix }) }}</div>
</template>

<script lang="ts" setup>
defineProps({
	suffix: {
		type: String,
		default: '',
	},
})
</script>
