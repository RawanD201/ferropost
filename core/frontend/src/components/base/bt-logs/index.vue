<template>
	<div class="bt-logs" :class="{ wrap: wordWrap }" :style="{ height, '--gutter': gutter }">
		<!-- Only the lines in view are in the page, so long logs stay fast -->
		<n-virtual-list
			v-if="lines.length > 0"
			ref="listRef"
			:items="lines"
			:item-size="LINE_HEIGHT"
			item-resizable
			key-field="number"
			:padding-top="8"
			:padding-bottom="8">
			<template #default="{ item }">
				<div :key="item.number" class="line" :class="{ highlighted: highlightedLines.includes(item.number) }">
					<span v-if="showLineNumbers" class="number">{{ item.number }}</span>
					<span class="text" v-html="highlight(item.text)"></span>
				</div>
			</template>
		</n-virtual-list>
		<div v-else class="empty">{{ $t('components.logs.empty') }}</div>
	</div>
</template>

<script lang="ts" setup>
import Prism from 'prismjs'
import 'prismjs/components/prism-log'
import type { VirtualListInst } from 'naive-ui'

const LINE_HEIGHT = 20

interface Line {
	number: number
	text: string
}

const props = withDefaults(
	defineProps<{
		code: string
		height?: string
		showLineNumbers?: boolean
		highlightedLines?: number[]
		wordWrap?: boolean
		/** Start with the newest lines */
		scrollToBottom?: boolean
	}>(),
	{
		height: '100%',
		showLineNumbers: true,
		highlightedLines: () => [],
		wordWrap: true,
		scrollToBottom: false,
	}
)

const listRef = useTemplateRef<VirtualListInst>('listRef')

const lines = computed<Line[]>(() => {
	const code = props.code.trim()
	if (!code) return []
	return code.split('\n').map((text, index) => ({ number: index + 1, text }))
})

const gutter = computed(() => `${String(lines.value.length).length}ch`)

// Prism escapes the text, so log lines are safe in v-html
const highlight = (text: string) => Prism.highlight(text, Prism.languages.log, 'log')

const scrollToBottom = async () => {
	await nextTick()
	listRef.value?.scrollTo({ position: 'bottom' })
	// Wrapped lines get their real height once shown, which moves the end
	setTimeout(() => {
		listRef.value?.scrollTo({ position: 'bottom' })
	}, 50)
}

const scrollToLine = (line: number) => {
	listRef.value?.scrollTo({ index: line - 1 })
}

watch(
	lines,
	() => {
		if (props.scrollToBottom) scrollToBottom()
	},
	{ immediate: true }
)

defineExpose({
	scrollToBottom,
	scrollToLine,
})
</script>

<style lang="scss" scoped>
.bt-logs {
	overflow: hidden;
	border: 1px solid var(--color-border-1);
	border-radius: 8px;
	background: var(--color-bg-1);
	color: var(--color-text-1);
	font-family: var(--font-mono);
	font-size: 12px;
	line-height: 20px;

	:deep(.v-vl) {
		height: 100%;
	}
}

.line {
	display: flex;
	min-height: 20px;

	&:hover {
		background: var(--color-table-hover-1);
	}

	&.highlighted {
		background: var(--color-primary-2);
	}
}

.number {
	flex-shrink: 0;
	box-sizing: content-box;
	width: var(--gutter);
	padding: 0 12px;
	color: var(--color-text-3);
	text-align: right;
	user-select: none;
}

.text {
	flex: 1;
	min-width: 0;
	padding-right: 16px;
	white-space: pre;

	&:first-child {
		padding-left: 16px;
	}

	.wrap & {
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}

	:deep(.token) {
		&.date,
		&.time,
		&.separator,
		&.operator {
			color: var(--color-text-3);
		}

		&.property {
			color: var(--color-text-2);
		}

		&.info,
		&.debug,
		&.trace {
			color: var(--color-primary-1);
		}

		&.warning {
			color: var(--color-warning-1);
		}

		&.error,
		&.exception {
			color: var(--color-error-1);
		}

		&.level {
			font-weight: 500;
		}
	}
}

.empty {
	display: flex;
	align-items: center;
	justify-content: center;
	height: 100%;
	min-height: 120px;
	color: var(--color-text-3);
	font-family: var(--font-sans);
	font-size: 13px;
}
</style>
