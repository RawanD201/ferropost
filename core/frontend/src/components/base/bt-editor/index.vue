<template>
	<n-spin class="h-full" :show="loading">
		<div ref="containerRef" class="monaco-editor-container"></div>
	</n-spin>
</template>

<script lang="ts" setup>
import monacoLoader from '@monaco-editor/loader'
import type { editor } from 'monaco-editor'
import { useThemeStore } from '@/store'

const { language, theme, options } = defineProps({
	language: {
		type: String,
		default: 'html',
	},
	/** Monaco theme; follows the console when empty */
	theme: {
		type: String,
		default: '',
	},
	options: {
		type: Object as PropType<editor.IStandaloneEditorConstructionOptions>,
		default: () => ({}),
	},
})

const emit = defineEmits<{
	save: []
}>()

const code = defineModel<string>('value', {
	default: '',
})

const containerRef = ref<HTMLElement | null>(null)

let editorInstance: editor.IStandaloneCodeEditor | null = null

const loading = ref(false)

const themeStore = useThemeStore()

const editorTheme = computed(() => theme || (themeStore.theme === 'dark' ? 'vs-dark' : 'vs'))

monacoLoader.config({
	paths: {
		vs: `${location.origin}/static/plugin/monaco`,
	},
})

const initEditor = async () => {
	if (!containerRef.value || editorInstance) {
		return
	}

	try {
		loading.value = true

		const monaco = await monacoLoader.init()
		editorInstance = monaco.editor.create(containerRef.value, {
			value: code.value,
			language,
			theme: editorTheme.value,
			minimap: { enabled: false },
			automaticLayout: true,
			scrollBeyondLastLine: false,
			fontSize: 13,
			fontFamily: getComputedStyle(document.documentElement).getPropertyValue('--font-mono'),
			tabSize: 2,
			wordWrap: 'on',
			...options,
		})

		editorInstance.onDidChangeModelContent(() => {
			const value = editorInstance?.getValue() || ''
			code.value = value
		})

		editorInstance.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyS, function () {
			emit('save')
		})
	} finally {
		loading.value = false
	}
}

const destroyEditor = () => {
	if (editorInstance) {
		editorInstance.dispose()
		editorInstance = null
	}
}

watch(editorTheme, value => {
	editorInstance?.updateOptions({ theme: value })
})

// Text set from outside
watch(
	() => code.value,
	newVal => {
		if (editorInstance && newVal !== editorInstance.getValue()) {
			editorInstance.setValue(newVal)
		}
	}
)

onMounted(() => {
	initEditor()
})

onBeforeUnmount(() => {
	destroyEditor()
})

defineExpose({
	getEditor: () => editorInstance,
})
</script>

<style scoped>
.monaco-editor-container {
	width: 100%;
	height: 100%;
	min-height: 400px;
	border: 1px solid var(--color-border-1);
	border-radius: var(--radius);
	overflow: hidden;
}
</style>
