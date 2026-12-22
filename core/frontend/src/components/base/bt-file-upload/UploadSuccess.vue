<template>
	<i class="drag-icon i-lucide-file-check"></i>
	<div class="drag-text break-all">{{ fileName }}</div>
</template>

<script lang="ts" setup>
defineProps({
	fileName: {
		type: String,
		default: '',
	},
})
</script>
