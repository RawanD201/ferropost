<template>
	<div ref="editorBoxRef" class="editor-box">
		<div v-show="showToolbar" ref="toolbarDomRef" class="toolbar"></div>
		<div ref="editorDomRef" class="editor"></div>
	</div>
</template>

<script lang="ts" setup>
import '@wangeditor/editor/dist/css/style.css'
import {
	IDomEditor,
	DomEditor,
	i18nChangeLanguage,
	createEditor,
	createToolbar,
} from '@wangeditor/editor'

const { type } = defineProps({
	type: {
		type: String as PropType<'button' | 'text' | 'header'>,
		default: 'button',
	},
})

// The editor breaks when it is deeply reactive
const editorRef = shallowRef<IDomEditor | undefined>(undefined)

const toolbarDomRef = useTemplateRef('toolbarDomRef')

const editorDomRef = useTemplateRef('editorDomRef')

const valueHtml = defineModel<string>('value')

const getToolbarKeys = () => {
	switch (type) {
		case 'button':
			return ['bold', 'underline', 'italic', 'through']
		case 'text':
			return [
				'bold',
				'underline',
				'italic',
				'through',
				'sup',
				'sub',
				'color',
				'bgColor',
				'bulletedList',
				'numberedList',
				'insertLink',
			]
		case 'header':
			return [
				'bold',
				'underline',
				'italic',
				'through',
				'color',
				'bgColor',
				'bulletedList',
				'numberedList',
				'insertLink',
			]
	}
}

const { locale } = useI18n()

// The editor has English and Chinese texts
i18nChangeLanguage(locale.value === 'zh' ? 'zh-CN' : 'en')

const showToolbar = ref(false)

let lockShow = false

const updateToolbarPosition = () => {
	if (!editorRef.value) return
	if (!toolbarDomRef.value) return

	const editorEl = editorRef.value.getEditableContainer()
	if (!editorEl) return

	const rect = editorEl.getBoundingClientRect()

	const toolbarEl = toolbarDomRef.value.querySelector('.w-e-toolbar')
	let toolbarWidth = 300 // estimate until it is drawn

	if (toolbarEl) {
		toolbarWidth = toolbarEl.getBoundingClientRect().width
	}

	const leftPosition = rect.left + (rect.width - toolbarWidth) / 2

	toolbarDomRef.value.style.top = `${rect.top - 56}px`
	toolbarDomRef.value.style.left = `${leftPosition}px`
}

const handleCreated = (editor: IDomEditor) => {
	editorRef.value = editor

	nextTick(() => {
		window.addEventListener('resize', updateToolbarPosition)

		const toolbar = DomEditor.getToolbar(editor)
		if (toolbar) {
			const linkBtn = toolbar.$box.find('button[data-menu-key="insertLink"]')
			linkBtn.on('click', () => {
				lockShow = true
			})
		}
	})
}

const handleFocus = () => {
	showToolbar.value = true
	nextTick(() => {
		updateToolbarPosition()
	})
}

const handleBlur = () => {
	if (lockShow) {
		lockShow = false
		return
	}
	showToolbar.value = false
}

const initEditor = () => {
	if (!editorDomRef.value) return
	const editor = createEditor({
		selector: editorDomRef.value,
		html: valueHtml.value,
		mode: 'simple',
		config: {
			autoFocus: false,
			scroll: false,
			placeholder: '',
			onChange(editor: IDomEditor) {
				const html = editor.getHtml()
				valueHtml.value = html
			},
			onCreated: handleCreated,
			onFocus: handleFocus,
			onBlur: handleBlur,
		},
	})

	if (!toolbarDomRef.value) return
	createToolbar({
		editor,
		selector: toolbarDomRef.value,
		mode: 'default',
		config: {
			toolbarKeys: getToolbarKeys(),
		},
	})
}

onMounted(() => {
	initEditor()
})

onBeforeUnmount(() => {
	const editor = editorRef.value
	if (editor == null) return
	editor.destroy()

	window.removeEventListener('resize', updateToolbarPosition)
})

defineExpose({
	focus: () => {
		showToolbar.value = true
		editorRef.value?.focus()
	},
	blur: () => {
		showToolbar.value = false
	},
})
</script>

<style lang="scss" scoped>
.editor-box {
	position: relative;
	width: 100%;
}

.toolbar {
	position: fixed;
	top: -100px;
	left: 0;
	z-index: 200;
	display: flex;
	flex-direction: column;

	:deep(.w-e-toolbar) {
		--w-e-toolbar-color: var(--color-text-2);
		--w-e-toolbar-bg-color: var(--color-bg-1);
		--w-e-toolbar-active-color: var(--color-primary-1);
		--w-e-toolbar-active-bg-color: var(--color-primary-2);
		--w-e-toolbar-disabled-color: var(--color-text-3);
		--w-e-toolbar-border-color: var(--color-border-1);
		--w-e-modal-button-bg-color: var(--color-bg-1);
		--w-e-modal-button-border-color: var(--color-border-2);
		max-width: 500px;
		padding: 0 4px;
		border: 1px solid var(--color-border-1);
		border-radius: 6px;
		box-shadow: var(--shadow-pop);

		.w-e-bar {
			overflow: hidden;
		}

		.w-e-bar-item {
			display: inline-flex;
			padding: 4px 2px;

			button .title {
				height: auto;
				border-bottom: none;
			}
		}
	}
}

.editor {
	:deep(.w-e-text-container) {
		background: none;
		color: inherit;

		[data-slate-editor] {
			padding: 0;
			border-top: none;
		}

		p {
			margin: 0;
			line-height: inherit;
		}
	}

	:deep(.w-e-modal) {
		z-index: 100;
	}
}
</style>
