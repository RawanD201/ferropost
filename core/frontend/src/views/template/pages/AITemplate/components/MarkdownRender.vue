<template>
	<div v-if="languageTit" class="code-area">
		<div class="code-head">
			<span class="mr-auto">{{ languageTit }}</span>
			<n-button text size="tiny" @click="copyContent">
				{{ copied ? $t('template.ai.buttons.copied') : $t('template.ai.buttons.copy') }}
			</n-button>
			<n-button text size="tiny" @click="viewCodeRender">
				{{ $t('template.ai.buttons.view') }}
			</n-button>
			<n-button v-if="isWholeMail" text size="tiny" type="primary" @click="applyCode">
				{{ $t('template.ai.buttons.apply') }}
			</n-button>
		</div>
		<div v-html="codeHtml"></div>
	</div>
	<div v-else v-html="codeHtml"></div>
</template>

<script setup lang="ts">
import markdownit from 'markdown-it'
import hljs from 'highlight.js'
import '../highlight.theme.css'
import { removeHtmlCodeBlockMarkers, removeSignCode, saveCodeChange } from '../controller'
import { TemplateStore } from '../dto'
import { useClipboard } from '@vueuse/core'
const { copy, copied } = useClipboard()
const store = inject<TemplateStore>('modelStore')!
const { currentChatRecordKey, previewCode } = store
const props = defineProps<{
	content: string
	chatRecordKey: string
}>()
const emits = defineEmits(['codeRender'])
const languageTit = ref('')
const codeHtml = ref('')

// The answer can repeat text from web pages, so its HTML is shown, not run
const md = markdownit({
	html: false,
	linkify: true,
	typographer: true,
	langPrefix: 'language-',
	highlight: function (str, lang): any {
		languageTit.value = lang
		if (lang && hljs.getLanguage(lang)) {
			try {
				return hljs.highlight(str, { language: lang }).value
			} catch {
				// Shown without colors
			}
		}

		return md.utils.escapeHtml(str)
	},
})

/**
 * @description Render an answer without the marks around tool calls
 */
function renderAnswer(content: string) {
	return md.render(content.replace(/<\/?tool>/g, ''))
}

codeHtml.value = renderAnswer(removeSignCode(props.content))
watch(
	() => props.content,
	val => {
		codeHtml.value = renderAnswer(val)
		if (languageTit.value) {
			emits('codeRender', {
				code: props.content,
				key: props.chatRecordKey,
			})
		}
	},
	{ immediate: true }
)

/**
 * @description Click to view code render
 */
function viewCodeRender() {
	currentChatRecordKey.value = props.chatRecordKey
	previewCode.value = removeHtmlCodeBlockMarkers(props.content)
}

// An answer can also hold only the changed part of the mail
const isWholeMail = computed(() => /<(html|body)[\s>]/i.test(props.content))

/**
 * @description Go back to the mail of this answer
 */
function applyCode() {
	viewCodeRender()
	saveCodeChange(store)
}

/**
 * @description Click to copy code
 */
function copyContent() {
	copy(removeHtmlCodeBlockMarkers(props.content).trim())
}
</script>

<style scoped lang="scss">
.code-area {
	border: 1px solid var(--color-border-1);
	border-radius: 6px;
	overflow: hidden;
}

.code-head {
	display: flex;
	align-items: center;
	gap: 14px;
	padding: 6px 12px;
	border-bottom: 1px solid var(--color-border-1);
	background: var(--color-bg-3);
	color: var(--color-text-3);
	font-size: 12px;
}

.code-area :deep(pre) {
	max-height: 260px;
	padding: 10px 12px;
	background: var(--color-bg-1);
	font-size: 12px;
	overflow: auto;
}
</style>
