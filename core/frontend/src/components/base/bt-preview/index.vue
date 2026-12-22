<template>
	<!-- Mail HTML is shown, never run: no scripts, no access to the console -->
	<iframe
		class="bt-preview"
		sandbox="allow-popups allow-popups-to-escape-sandbox"
		width="100%"
		:height="height"
		:srcdoc="value">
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

<style lang="scss" scoped>
// Mail programs show mail on white, whatever the theme of the console
.bt-preview {
	border-radius: var(--radius);
	background: #fff;
	color-scheme: light;
}
</style>
