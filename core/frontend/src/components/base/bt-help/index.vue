<template>
	<n-button text @click="handleGoHelp">
		<span class="mr-4px">{{ text || $t('common.actions.help') }}</span>
		<i class="i-lucide-external-link text-14px"></i>
	</n-button>
</template>

<script lang="ts" setup>
const { href } = defineProps({
	href: {
		type: String,
		default: '',
	},
	text: {
		type: String,
		default: '',
	},
})

const handleGoHelp = () => {
	window.open(href)
}
</script>
