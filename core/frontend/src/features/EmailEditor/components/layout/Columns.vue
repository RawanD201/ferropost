<template>
	<block-section :data="data" block-type="columns" :block-index="index">
		<div ref="columnsLayoutRef" class="columns-layout" :style="columnsStyle">
			<template v-for="(key, idx) in data.children" :key="key">
				<block-cell :blockKey="key" :data="cellMap[key]"> </block-cell>
				<div
					v-if="idx < data.children.length - 1"
					v-show="isBlockSelected"
					class="column-divider"
					:class="{ active: isResizing && currentResizeIndex === idx }"
					@mousedown="startResizing($event, idx)"></div>
			</template>
		</div>
	</block-section>
</template>

<script lang="ts" setup>
import { useStyle } from '../../hooks/useStyle'
import { useConfig } from '../../hooks/useConfig'
import { useSetData } from '../../hooks/useSetData'
import { BlockColumnsType } from '../../types/base'

import BlockSection from './Section.vue'
import BlockCell from './Cell.vue'

const { data } = defineProps({
	index: Number,
	data: {
		type: Object as PropType<BlockColumnsType>,
		required: true,
	},
})

const { columnsConfigMap, cellMap, selectedBlockKey, pageConfig } = useConfig()
const { autoSaveFn } = useSetData()
const { configToStyle } = useStyle()

const columnsLayoutRef = shallowRef<HTMLElement | null>(null)
const columnWidths = ref<number[]>([])
const isResizing = ref(false)
const currentResizeIndex = ref(-1)
const startX = ref(0)
const startWidths = ref<number[]>([])

const columnsStyle = computed(() => {
	const { style } = columnsConfigMap.value[data.key]
	return {
		...configToStyle(style),
		width: pageConfig.value.style.width,
	}
})

const isBlockSelected = computed(() => selectedBlockKey.value === data.key)

const updateDataTimeout = ref<number | null>(null)

const updateColumnsDataModel = (leftIndex: number, rightIndex: number) => {
	if (updateDataTimeout.value) {
		clearTimeout(updateDataTimeout.value)
	}

	updateDataTimeout.value = window.setTimeout(() => {
		cellMap.value[data.children[leftIndex]].width = columnWidths.value[leftIndex]
		cellMap.value[data.children[rightIndex]].width = columnWidths.value[rightIndex]
		updateDataTimeout.value = null
	}, 16) // about one frame
}

watch(
	() => data.children.length,
	() => initColumnWidths()
)

const initColumnWidths = () => {
	if (!data?.children?.length) return

	// The widths always add up to 100%
	const totalColumns = data.children.length
	const defaultWidth = Math.floor(100 / totalColumns)
	const remainder = 100 - defaultWidth * totalColumns

	columnWidths.value = data.children.map((cellKey, index) => {
		const child = cellMap.value[cellKey]
		if (typeof child.width === 'number' && !isNaN(child.width)) {
			return child.width
		} else {
			// Rounding goes to the last column
			const width = index === totalColumns - 1 ? defaultWidth + remainder : defaultWidth
			child.width = width
			return width
		}
	})

	validateTotalWidth()
}

const validateTotalWidth = () => {
	if (!columnWidths.value || columnWidths.value.length === 0) return

	const total = columnWidths.value.reduce((sum, width) => sum + (isNaN(width) ? 0 : width), 0)
	if (total !== 100) {
		// Rounding goes to the last column
		const diff = 100 - total
		const lastIndex = columnWidths.value.length - 1
		columnWidths.value[lastIndex] = Math.max(10, (columnWidths.value[lastIndex] || 0) + diff)

		if (data.children[lastIndex]) {
			cellMap.value[data.children[lastIndex]].width = columnWidths.value[lastIndex]
		}
	}
}

const startResizing = (event: MouseEvent, idx: number) => {
	if (idx < 0 || idx >= data.children.length - 1) return

	event.preventDefault()

	isResizing.value = true
	currentResizeIndex.value = idx
	startX.value = event.clientX

	if (columnWidths.value.length === 0) {
		initColumnWidths()
	}

	const cells = columnsLayoutRef.value?.querySelectorAll('.cell-container')
	if (!cells || cells.length <= idx + 1) {
		isResizing.value = false
		return
	}

	const leftWidth = cells[idx].getBoundingClientRect().width
	const rightWidth = cells[idx + 1].getBoundingClientRect().width

	if (leftWidth > 0 && rightWidth > 0) {
		startWidths.value = [leftWidth, rightWidth]

		addResizeEventListeners()

		document.body.style.userSelect = 'none'
		document.body.style.cursor = 'col-resize'
	} else {
		isResizing.value = false
	}
}

const addResizeEventListeners = () => {
	// Capture phase, to run before other handlers
	document.addEventListener('mousemove', handleMouseMove, { passive: false, capture: true })
	document.addEventListener('mouseup', stopResizing, { passive: false, capture: true })

	document.addEventListener('touchmove', handleTouchMove, { passive: false, capture: true })
	document.addEventListener('touchend', stopResizing, { passive: false, capture: true })
	document.addEventListener('touchcancel', stopResizing, { passive: false, capture: true })
}

const removeResizeEventListeners = () => {
	document.removeEventListener('mousemove', handleMouseMove, { capture: true })
	document.removeEventListener('mouseup', stopResizing, { capture: true })
	document.removeEventListener('touchmove', handleTouchMove, { capture: true })
	document.removeEventListener('touchend', stopResizing, { capture: true })
	document.removeEventListener('touchcancel', stopResizing, { capture: true })
}

const handleTouchMove = (event: TouchEvent) => {
	if (!isResizing.value || !event.touches[0]) return

	event.preventDefault()

	const touchEvent = {
		clientX: event.touches[0].clientX,
		preventDefault: () => event.preventDefault(),
	} as MouseEvent

	handleMouseMove(touchEvent)
}

let rafId: number | null = null
let lastMoveEvent: MouseEvent | null = null

const handleMouseMove = (event: MouseEvent) => {
	event.preventDefault()

	if (!isResizing.value) return

	lastMoveEvent = event

	// One update per frame
	if (rafId === null) {
		rafId = requestAnimationFrame(updateColumnWidths)
	}
}

const updateColumnWidths = () => {
	rafId = null

	if (!lastMoveEvent || !isResizing.value) return

	const event = lastMoveEvent
	const idx = currentResizeIndex.value

	if (
		idx < 0 ||
		idx >= columnWidths.value.length - 1 ||
		startWidths.value.length < 2 ||
		startWidths.value[0] <= 0 ||
		startWidths.value[1] <= 0
	) {
		return
	}

	const totalWidth = startWidths.value[0] + startWidths.value[1]
	const deltaX = event.clientX - startX.value
	const newLeftWidth = Math.max(50, Math.min(totalWidth - 50, startWidths.value[0] + deltaX))

	const twoColumnsTotalPercent = columnWidths.value[idx] + columnWidths.value[idx + 1]

	const minPercentage = 10
	const maxLeftPercent = twoColumnsTotalPercent - minPercentage

	let newLeftPercent = Math.round((newLeftWidth / totalWidth) * twoColumnsTotalPercent)
	newLeftPercent = Math.max(minPercentage, Math.min(maxLeftPercent, newLeftPercent))
	let newRightPercent = twoColumnsTotalPercent - newLeftPercent

	columnWidths.value[idx] = newLeftPercent
	columnWidths.value[idx + 1] = newRightPercent

	updateColumnsDataModel(idx, idx + 1)
}

const stopResizing = (event: MouseEvent | TouchEvent) => {
	event.preventDefault()

	isResizing.value = false

	if (rafId !== null) {
		cancelAnimationFrame(rafId)
		rafId = null
	}

	// Write the last position before the listeners go
	if (updateDataTimeout.value) {
		clearTimeout(updateDataTimeout.value)
		updateDataTimeout.value = null

		const idx = currentResizeIndex.value
		if (idx >= 0 && idx < columnWidths.value.length - 1) {
			cellMap.value[data.children[idx]].width = columnWidths.value[idx]
			cellMap.value[data.children[idx + 1]].width = columnWidths.value[idx + 1]
		}
	}

	removeResizeEventListeners()

	document.body.style.userSelect = ''
	document.body.style.cursor = ''

	lastMoveEvent = null

	autoSaveFn()
}

onMounted(() => {
	initColumnWidths()
})

onUnmounted(() => {
	if (rafId !== null) {
		cancelAnimationFrame(rafId)
	}
	if (updateDataTimeout.value) {
		clearTimeout(updateDataTimeout.value)
	}
	removeResizeEventListeners()
})
</script>

<style lang="scss" scoped>
.columns-layout {
	position: relative;
	display: flex;
	margin: 0 auto;

	.column-divider {
		position: relative;
		width: 2px;
		&::after {
			content: '';
			display: block;
			position: absolute;
			top: 0;
			left: 50%;
			width: 2px;
			height: 100%;
			transform: translateX(-50%);
			background-color: #2f49d1;
			opacity: 0.5;
			transition: all 0.2s ease;
			cursor: col-resize;
		}
		&:hover,
		&.active {
			&::after {
				width: 4px;
				opacity: 1;
			}
		}
	}
}
</style>
