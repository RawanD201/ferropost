<template>
	<!-- Mail HTML is shown, never run: no scripts, no access to the console -->
	<iframe
		sandbox="allow-popups allow-popups-to-escape-sandbox"
		width="100%"
		:height="height"
		:srcdoc="value"
		:style="{ border: 'none', borderRadius: '4px' }">
	</iframe>
</template>

<script lang="ts" setup>
defineProps({
	value: {
		type: String,
		default: '',
	},
	height: {
		type: [String, Number],
		default: '100%',
	},
})
</script>

<style lang="scss" scoped></style>
