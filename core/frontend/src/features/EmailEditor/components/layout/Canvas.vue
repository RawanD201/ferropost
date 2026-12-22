<template>
	<div :ref="setContainerRef" class="canvas-area" @click.stop="onSelectEmpty">
		<div
			ref="canvasRef"
			class="canvas-container"
			:style="pageStyle"
			@mousemove="handleMouseMove"
			@mouseleave="handleMouseLeave">
			<template v-for="(item, index) in displayItems" :key="item.key || `placeholder-${index}`">
				<div
					v-if="item.type === 'columns'"
					:ref="el => registerColumnRef(el as HTMLElement | null, index)"
					class="block-columns-wrapper">
					<block-columns :data="item" :index="getOriginalIndex(index)"> </block-columns>
				</div>
				<div
					v-if="item.type === 'placeholder'"
					class="block-placeholder"
					:class="{ active: dragState.isDragging }">
					{{ $t('template.editor.canvas.drop') }}
				</div>
			</template>

			<div v-if="columnsMaps.length === 0 && !dragState.isDragging" class="empty-container">
				{{ $t('template.editor.canvas.empty') }}
			</div>

			<block-copyright></block-copyright>
		</div>
	</div>
</template>

<script lang="ts" setup>
import type { VNodeRef } from 'vue'
import { useDrop } from 'vue3-dnd'
import { throttle } from 'lodash-es'
import { useConfig } from '../../hooks/useConfig'
import { BlockBaseType, BlockColumnsType, DropBaseBlock } from '../../types/base'

import BlockColumns from './Columns.vue'
import BlockCopyright from '../elements/Copyright.vue'

const { pageConfig, columnsMaps, selectBlock, insertColumnSourceAt, insertBlockToCell, moveColumnSource } =
	useConfig()

const containerRef = ref<HTMLElement | null>(null)
const canvasRef = ref<HTMLElement | null>(null)

const setContainerRef: VNodeRef = el => {
	if (!(el instanceof HTMLElement)) return

	containerRef.value = el
	drop(el)
}

const columnRefsMap = ref(new Map<number, HTMLElement>())

interface ColumnPosition {
	index: number
	domIndex: number
	top: number
	bottom: number
	center: number
	height: number
	element: HTMLElement
}

const columnPositions = ref<ColumnPosition[]>([])

// When to measure the rows again
const positionCache = reactive({
	needsUpdate: true,
	isUpdating: false,
	lastUpdateTime: 0,
	lastColumnsLength: 0,
})

const mousePosition = ref({
	x: 0,
	y: 0,
})

const dragState = reactive({
	isDragging: false,
	isProcessingDrop: false,
	placeholderIndex: -1,
	highlightIndex: -1,
	insertPosition: null as 'before' | 'after' | null,
	currentDragType: null as string | null,
	sortingActive: false,
})

const sortingState = reactive({
	isSorting: false,
	sourceIndex: -1,
	lastAppliedTarget: -1,
	originalOrder: [] as BlockColumnsType[],
	draggedElement: null as HTMLElement | null,
	dragSourceDisplayIndex: -1,
})

const operationCounter = ref(0)

// The rows to show, with a placeholder where a new one would land
const displayItems = computed(() => {
	// While sorting, the rows themselves move
	if (sortingState.isSorting) {
		return columnsMaps.value
	}

	if (!dragState.isDragging || dragState.placeholderIndex < 0) {
		return columnsMaps.value
	}

	const result = [...columnsMaps.value]
	const placeholder: BlockColumnsType = {
		key: 'drag-placeholder',
		type: 'placeholder',
		name: 'Placeholder',
		children: [],
	}

	const safeIndex = Math.min(Math.max(0, dragState.placeholderIndex), result.length)
	result.splice(safeIndex, 0, placeholder)

	return result
})

const pageStyle = computed(() => {
	return {
		backgroundColor: pageConfig.value.style.backgroundColor,
	}
})

const getOriginalIndex = (displayIndex: number): number => {
	const item = displayItems.value[displayIndex]
	if (!item) return displayIndex

	if (!sortingState.isSorting) return displayIndex

	const originalIndex = columnsMaps.value.findIndex(col => col === item)
	return originalIndex === -1 ? displayIndex : originalIndex
}

const dragUtils = {
	isAllowedDragType(type: string): boolean {
		if (type === 'SORT_COLUMNS_BLOCK') return true

		// An empty mail takes every block
		if (columnsMaps.value.length === 0) return true

		// Otherwise the other blocks go into a column
		return type === 'ADD_COLUMNS_BLOCK'
	},
	findTargetPosition(
		mouseY: number
	): { targetIndex: number; targetPosition: 'before' | 'after' } | null {
		if (columnPositions.value.length === 0) return null

		if (mouseY < columnPositions.value[0].top) {
			return { targetIndex: 0, targetPosition: 'before' }
		}

		const lastPos = columnPositions.value[columnPositions.value.length - 1]
		if (mouseY > lastPos.bottom) {
			return { targetIndex: lastPos.index, targetPosition: 'after' }
		}

		for (const pos of columnPositions.value) {
			if (sortingState.isSorting && pos.index === sortingState.sourceIndex) continue

			if (mouseY >= pos.top && mouseY <= pos.bottom) {
				return {
					targetIndex: pos.index,
					targetPosition: mouseY < pos.center ? 'before' : 'after',
				}
			}
		}

		for (let i = 0; i < columnPositions.value.length - 1; i++) {
			const current = columnPositions.value[i]
			const next = columnPositions.value[i + 1]

			if (
				sortingState.isSorting &&
				(current.index === sortingState.sourceIndex || next.index === sortingState.sourceIndex)
			) {
				continue
			}

			if (mouseY > current.bottom && mouseY < next.top) {
				return { targetIndex: current.index, targetPosition: 'after' }
			}
		}

		return null
	},

	getMoveToIndex(
		targetInfo: { targetIndex: number; targetPosition: 'before' | 'after' } | null
	): number {
		if (!targetInfo) return -1
		return targetInfo.targetPosition === 'before'
			? targetInfo.targetIndex
			: targetInfo.targetIndex + 1
	},

	shouldSkipMove(sourceIndex: number, moveToIndex: number, lastAppliedTarget: number): boolean {
		// Dropped on its own place
		if (moveToIndex === sourceIndex || moveToIndex === sourceIndex + 1) {
			return true
		}

		if (moveToIndex === lastAppliedTarget) {
			return true
		}

		return false
	},

	getNewSourceIndex(sourceIndex: number, moveToIndex: number): number {
		return moveToIndex > sourceIndex ? moveToIndex - 1 : moveToIndex
	},
}

const registerColumnRef = (el: HTMLElement | null, index: number) => {
	if (!el) {
		columnRefsMap.value.delete(index)
		return
	}

	const originalIndex = getOriginalIndex(index)
	el.dataset.index = originalIndex.toString()

	columnRefsMap.value.set(index, el)
	positionCache.needsUpdate = true
}

const updateColumnPositions = (forceSync = false) => {
	if (positionCache.isUpdating && !forceSync) return
	if (!positionCache.needsUpdate && !forceSync) return

	positionCache.isUpdating = true

	try {
		const container = containerRef.value
		if (!container) return

		const containerRect = container.getBoundingClientRect()
		const positions: ColumnPosition[] = []

		const elements = container.querySelectorAll('.block-columns-wrapper')

		if (elements.length === 0) {
			columnPositions.value = []
			positionCache.needsUpdate = false
			return
		}

		elements.forEach((el, domIndex) => {
			const rect = el.getBoundingClientRect()
			const dataIndexAttr = (el as HTMLElement).dataset.index
			let dataIndex = dataIndexAttr ? parseInt(dataIndexAttr, 10) : domIndex

			positions.push({
				index: dataIndex,
				domIndex,
				top: rect.top - containerRect.top,
				bottom: rect.bottom - containerRect.top,
				height: rect.height,
				center: rect.top - containerRect.top + rect.height / 2,
				element: el as HTMLElement,
			})
		})

		columnPositions.value = positions.sort((a, b) => a.top - b.top)

		positionCache.needsUpdate = false
		positionCache.lastUpdateTime = Date.now()
		positionCache.lastColumnsLength = columnsMaps.value.length
	} finally {
		positionCache.isUpdating = false
	}
}

watch(
	() => columnsMaps.value.length,
	(newLength, oldLength) => {
		if (newLength !== oldLength) {
			positionCache.needsUpdate = true

			// After the DOM update
			nextTick(() => {
				updateColumnPositions()
			})
		}
	}
)

const onSelectEmpty = () => {
	selectBlock('', '')
}

const handleMouseMove = throttle((event: MouseEvent) => {
	if (dragState.isProcessingDrop) return

	mousePosition.value = {
		x: event.clientX,
		y: event.clientY,
	}

	if (dragState.isDragging) {
		if (sortingState.isSorting) {
			debouncedDragHandler(mousePosition.value)
		}
		else {
			updateDropIndicator(mousePosition.value)
		}
	}
}, 16)

const handleMouseLeave = () => {
	if (!dragState.isDragging || dragState.isProcessingDrop) return

	resetInsertIndicators()
}

const resetInsertIndicators = () => {
	dragState.highlightIndex = -1
	dragState.insertPosition = null
}

const updateDropIndicator = (position: { x: number; y: number }) => {
	if (!dragState.isDragging || dragState.isProcessingDrop || sortingState.isSorting) return

	if (!dragUtils.isAllowedDragType(dragState.currentDragType || '')) {
		dragState.placeholderIndex = -1
		return
	}

	const container = containerRef.value
	if (!container) return

	const containerRect = container.getBoundingClientRect()
	const mouseY = position.y - containerRect.top

	if (columnPositions.value.length === 0) {
		dragState.placeholderIndex = 0
		return
	}

	if (positionCache.needsUpdate) {
		updateColumnPositions()
	}

	const targetInfo = dragUtils.findTargetPosition(mouseY)
	if (!targetInfo) return

	const { targetIndex, targetPosition } = targetInfo
	dragState.highlightIndex = targetIndex
	dragState.insertPosition = targetPosition
	dragState.placeholderIndex = targetPosition === 'before' ? targetIndex : targetIndex + 1
}

const debouncedDragHandler = throttle(
	(position: { x: number; y: number }) => {
		if (!sortingState.isSorting || dragState.isProcessingDrop) return

		if (positionCache.needsUpdate) {
			updateColumnPositions(true)
		}

		handleSortingDrag(position)
	},
	16,
	{ leading: true, trailing: true }
)

const handleSortingDrag = (position: { x: number; y: number }) => {
	if (!sortingState.isSorting) return

	const containerRect = containerRef.value?.getBoundingClientRect()
	if (!containerRect) return

	const mouseY = position.y - containerRect.top

	const targetInfo = dragUtils.findTargetPosition(mouseY)
	if (!targetInfo) return

	const moveToIndex = dragUtils.getMoveToIndex(targetInfo)

	if (
		dragUtils.shouldSkipMove(sortingState.sourceIndex, moveToIndex, sortingState.lastAppliedTarget)
	) {
		return
	}

	dragState.highlightIndex = targetInfo.targetIndex
	dragState.insertPosition = targetInfo.targetPosition

	operationCounter.value++

	moveColumnSource(sortingState.sourceIndex, moveToIndex)

	const newSourceIndex = dragUtils.getNewSourceIndex(sortingState.sourceIndex, moveToIndex)
	sortingState.lastAppliedTarget = moveToIndex
	sortingState.sourceIndex = newSourceIndex

	positionCache.needsUpdate = true

	nextTick(() => {
		updateColumnPositions(true)
	})
}

const startSorting = (sourceIndex: number) => {
	if (sortingState.isSorting) return

	updateColumnPositions(true)

	// Find the element of the dragged row
	let sourceElement = null
	let sourceDisplayIndex = -1

	for (const pos of columnPositions.value) {
		if (pos.index === sourceIndex) {
			sourceDisplayIndex = pos.domIndex
			sourceElement = pos.element
			break
		}
	}

	if (!sourceElement) {
		const container = containerRef.value
		if (container) {
			const elements = container.querySelectorAll('.block-columns-wrapper')
			elements.forEach((el, i) => {
				const dataIndex = parseInt((el as HTMLElement).dataset.index || '-1', 10)
				if (dataIndex === sourceIndex) {
					sourceElement = el as HTMLElement
					sourceDisplayIndex = i
				}
			})
		}
	}

	if (sourceDisplayIndex === -1) {
		sourceDisplayIndex = sourceIndex
	}

	sortingState.isSorting = true
	sortingState.sourceIndex = sourceIndex
	sortingState.originalOrder = [...columnsMaps.value]
	sortingState.lastAppliedTarget = -1
	sortingState.draggedElement = sourceElement
	sortingState.dragSourceDisplayIndex = sourceDisplayIndex

	dragState.isDragging = true
	dragState.currentDragType = 'SORT_COLUMNS_BLOCK'
	dragState.sortingActive = true

	operationCounter.value = 0

	positionCache.needsUpdate = true
	updateColumnPositions(true)
}

const finishSorting = () => {
	sortingState.isSorting = false
	sortingState.sourceIndex = -1
	sortingState.originalOrder = []
	sortingState.lastAppliedTarget = -1
	sortingState.draggedElement = null
	sortingState.dragSourceDisplayIndex = -1

	dragState.sortingActive = false
	dragState.highlightIndex = -1
	dragState.insertPosition = null

	operationCounter.value = 0

	positionCache.needsUpdate = true
	nextTick(() => updateColumnPositions(true))
}

const handleItemDrop = (item: DropBaseBlock): void => {
	try {
		const { type, blockData } = item

		if (!blockData) return

		if (!dragUtils.isAllowedDragType(type)) {
			return
		}

		if (type === 'ADD_COLUMNS_BLOCK') {
			const index =
				dragState.placeholderIndex >= 0 ? dragState.placeholderIndex : columnsMaps.value.length

			insertColumnSourceAt(index)
		} else if (type === 'ADD_BASE_BLOCK') {
			// The mail is empty: put the block in a row of its own
			insertBlockToCell(0, insertColumnSourceAt(0), blockData as BlockBaseType)
		}
	} finally {
		positionCache.needsUpdate = true
		nextTick(() => updateColumnPositions(true))
	}
}

const resetDragStates = () => {
	dragState.isDragging = false
	dragState.isProcessingDrop = false
	dragState.currentDragType = null
	dragState.placeholderIndex = -1
	dragState.highlightIndex = -1
	dragState.insertPosition = null
	dragState.sortingActive = false

	sortingState.isSorting = false
	sortingState.sourceIndex = -1
	sortingState.originalOrder = []
	sortingState.lastAppliedTarget = -1
	sortingState.draggedElement = null
	sortingState.dragSourceDisplayIndex = -1

	positionCache.needsUpdate = true
}

const clearDragStates = () => {
	resetDragStates()
	nextTick(() => updateColumnPositions())
}

const [, drop] = useDrop<DropBaseBlock, void>(() => ({
	accept: ['ADD_COLUMNS_BLOCK', 'ADD_BASE_BLOCK', 'SORT_COLUMNS_BLOCK'],
	hover: throttle(
		(item, monitor) => {
			if (dragState.isProcessingDrop) return

			// Over the canvas itself, not over a column in it
			const isDirectlyOver = monitor.isOver({ shallow: true })

			dragState.currentDragType = item.type

			const canDrop = item.type === 'SORT_COLUMNS_BLOCK' || dragUtils.isAllowedDragType(item.type)

			const isDraggingOver = isDirectlyOver && monitor.canDrop() && canDrop

			if (dragState.isDragging && !isDraggingOver && !sortingState.isSorting) {
				dragState.placeholderIndex = -1
			}

			dragState.isDragging = isDraggingOver

			if (!canDrop && item.type !== 'SORT_COLUMNS_BLOCK') {
				return
			}

			if (!isDirectlyOver) {
				return
			}

			const clientOffset = monitor.getClientOffset()
			if (!clientOffset) return

			if (item.type === 'SORT_COLUMNS_BLOCK' && 'sourceIndex' in item) {
				if (!sortingState.isSorting) {
					startSorting(item.sourceIndex)
				}

				debouncedDragHandler(clientOffset)
			} else if (item.type === 'ADD_COLUMNS_BLOCK' || item.type === 'ADD_BASE_BLOCK') {
				updateDropIndicator(clientOffset)
			}
		},
		16,
		{ leading: true, trailing: true }
	),
	drop: (item, monitor) => {
		if (dragState.isProcessingDrop) return
		dragState.isProcessingDrop = true

		try {
			if (!monitor.isOver({ shallow: true })) {
				return
			}

			if (item.type === 'SORT_COLUMNS_BLOCK') {
				finishSorting()
			} else if (item.type === 'ADD_COLUMNS_BLOCK' || item.type === 'ADD_BASE_BLOCK') {
				handleItemDrop(item)
			}
		} finally {
			// After the drop events of the columns
			setTimeout(() => {
				clearDragStates()
			}, 50)
		}
	},
	collect: monitor => {
		// The pointer has left the canvas
		if (dragState.isDragging && !monitor.isOver()) {
			if (!sortingState.isSorting) {
				dragState.placeholderIndex = -1
			}
			dragState.isDragging = false
		}

		return {}
	},
}))
</script>

<style lang="scss" scoped>
.canvas-area {
	position: relative;
	flex: 1;
	min-width: 0;
	height: 100%;
	background-color: var(--color-bg-2);
}

// The mail itself: white paper with black text in both themes, like in a mail client
.canvas-container {
	position: absolute;
	inset: 20px;
	border: 1px solid var(--color-border-1);
	border-radius: 4px;
	background-color: #fff;
	color: #000;
	color-scheme: light;
	overflow-y: auto;
}

.block-columns-wrapper {
	position: relative;
}

.block-placeholder,
.empty-container {
	display: flex;
	align-items: center;
	justify-content: center;
	border: 1px dashed #2f49d1;
	border-radius: 4px;
	color: #2f49d1;
	text-align: center;
}

.block-placeholder {
	height: 80px;
	background-color: rgb(47 73 209 / 0.06);
}

.empty-container {
	height: 200px;
	margin: 20px;
	border-color: #c6ccd7;
	color: #505a6b;
}
</style>
