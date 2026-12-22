<template>
	<div class="flex items-center gap-16px w-full">
		<div class="markdown-body flex-1 w-0" v-html="result"></div>
		<n-button @click="handleCopy">{{ $t('common.actions.copy') }}</n-button>
	</div>
</template>

<script lang="ts" setup>
import hljs from 'highlight.js'
import 'highlight.js/styles/github.css'
import 'github-markdown-css'
import { useCopy } from '@/hooks/useCopy'

const { code, language } = defineProps({
	code: {
		type: String,
		default: '',
	},
	language: {
		type: String,
		default: 'shell',
	},
})

const result = computed(() => {
	const highlighted = hljs.highlight(code, { language }).value
	return `<pre><code class="hljs language-${language}">${highlighted}</code></pre>`
})

const { copyText } = useCopy()

const handleCopy = () => {
	copyText(code)
}
</script>

<style lang="scss" scoped></style>
