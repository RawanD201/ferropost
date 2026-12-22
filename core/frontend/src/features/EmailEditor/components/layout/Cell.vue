<template>
	<div
		:ref="setContainerRef"
		class="cell-container"
		:class="{ 'drop-active': isOver }"
		:style="cellStyle"
		:data-cell-key="blockKey">
		<div ref="contentRef" class="cell-content">
			<template v-for="(item, index) in displayItems" :key="item.key || `placeholder-${index}`">
				<div
					v-if="item.type !== 'placeholder'"
					:ref="el => registerBlockRef(el as HTMLElement | null, index)"
					class="block-wrapper">
					<component
						:is="resolveBlockComponent(item.type)"
						:data="item"
						:block-index="getOriginalIndex(index)"
						:cell-key="blockKey"
						class="block-item">
					</component>
				</div>
				<div v-else class="block-placeholder" :class="{ active: isOver }">
					{{ $t('template.editor.canvas.drop') }}
				</div>
			</template>
		</div>
		<div v-if="!hasChildren" class="column-placeholder">
			{{ $t('template.editor.canvas.emptyColumn') }}
		</div>
	</div>
</template>

<script lang="ts" setup>
import type { VNodeRef } from 'vue'
import { throttle, debounce } from 'lodash-es'
import { useDrop } from 'vue3-dnd'
import { useStyle } from '../../hooks/useStyle'
import { useConfig } from '../../hooks/useConfig'
import { BlockType, BlockCellType, DropBaseBlock, BlockBaseType } from '../../types/base'

import BlockButton from '../elements/Button.vue'
import BlockLink from '../elements/Link.vue'
import BlockDivider from '../elements/Divider.vue'
import BlockHeader from '../elements/Header.vue'
import BlockText from '../elements/Text.vue'
import BlockImage from '../elements/Image.vue'
import BlockMenu from '../elements/Menu.vue'
import BlockCopyright from '../elements/Copyright.vue'

const { data, blockKey } = defineProps({
	data: {
		type: Object as PropType<BlockCellType>,
		required: true,
	},
	blockKey: {
		type: String,
		required: true,
	},
})

const {
	cellMap,
	cellConfigMap,
	blockMap,
	insertBlockToCell,
	moveBlockInCell,
	moveBlockBetweenCells,
} = useConfig()

const { configToStyle } = useStyle()

const containerRef = ref<HTMLElement | null>(null)
const contentRef = ref<HTMLElement | null>(null)
const blockRefs = ref<HTMLElement[]>([])

const setContainerRef: VNodeRef = el => {
	if (!(el instanceof HTMLElement)) return

	containerRef.value = el
	drop(el)
}

const registerBlockRef = (el: HTMLElement | null, index: number) => {
	if (!el) return

	if (blockRefs.value.length <= index) {
		blockRefs.value = blockRefs.value.concat(
			new Array(index - blockRefs.value.length + 1).fill(null)
		)
	}
	blockRefs.value[index] = el
}

const width = computed(() => {
	return `${data.width}%`
})

const cellStyle = computed(() => {
	const { style } = cellConfigMap.value[blockKey]
	return {
		...configToStyle(style),
		width: width.value,
	}
})

const children = computed(() => {
	if (cellMap.value[blockKey]) {
		return cellMap.value[blockKey].children
			.filter(key => !!blockMap.value[key])
			.map(key => {
				return blockMap.value[key]
			})
	}
	return []
})

const hasChildren = computed(() => {
	return children.value && children.value.length > 0
})

const isOver = ref(false)
const dropIndex = ref(-1)
const dragSourceIndex = ref(-1)
const dragSourceCell = ref('')
const dragItemType = ref('')

const mousePosition = ref({
	x: 0,
	y: 0,
})

const isDraggingInSameCell = computed(() => {
	return isOver.value && dragSourceCell.value === blockKey && dragSourceIndex.value !== -1
})

type BlockPositionType = {
	index: number
	top: number
	bottom: number
	center: number
	height: number
}

const blockPositions = ref<BlockPositionType[]>([])

// Index without the placeholder
const getOriginalIndex = (displayIndex: number) => {
	if (!isOver.value || dropIndex.value === -1 || displayIndex < dropIndex.value) {
		return displayIndex
	}
	return displayIndex - 1
}

// The blocks to show, with a placeholder where a new one would land
const displayItems = computed(() => {
	if (!hasChildren.value || !isOver.value || dropIndex.value === -1) {
		return children.value || []
	}

	const result = [...(children.value || [])]

	// While sorting, the block itself moves
	if (isDraggingInSameCell.value) {
		if (dragSourceIndex.value === dropIndex.value) {
			return result
		}

		const draggedItem = result.splice(dragSourceIndex.value, 1)[0]
		result.splice(
			dropIndex.value > dragSourceIndex.value ? dropIndex.value - 1 : dropIndex.value,
			0,
			draggedItem
		)
		return result
	}

	const placeholder: BlockBaseType = {
		key: 'drag-placeholder',
		type: 'placeholder',
		name: 'Placeholder',
	}

	if (dropIndex.value <= result.length) {
		result.splice(dropIndex.value, 0, placeholder)
	} else {
		result.push(placeholder)
	}

	return result
})

const updateBlockPositions = () => {
	if (!containerRef.value || !contentRef.value || blockRefs.value.length === 0) return

	const positions: BlockPositionType[] = []
	const containerRect = containerRef.value.getBoundingClientRect()

	blockRefs.value.forEach((el, index) => {
		if (!el) return

		const rect = el.getBoundingClientRect()
		positions.push({
			index,
			top: rect.top - containerRect.top,
			bottom: rect.bottom - containerRect.top,
			center: rect.top + rect.height / 2 - containerRect.top,
			height: rect.height,
		})
	})

	positions.sort((a, b) => a.top - b.top)
	blockPositions.value = positions
}

// Binary search over the measured blocks
const findBestPositionWithBinarySearch = (
	mouseY: number,
	positions: BlockPositionType[]
): number => {
	if (positions.length === 0) return 0

	if (mouseY < positions[0].top) return 0

	if (mouseY > positions[positions.length - 1].bottom) return positions.length

	let start = 0
	let end = positions.length - 1

	while (start <= end) {
		const mid = Math.floor((start + end) / 2)
		const pos = positions[mid]

		if (mouseY >= pos.top && mouseY <= pos.bottom) {
			// Above or below, depending on the half the pointer is in
			const middlePoint = pos.top + pos.height / 2
			return mouseY < middlePoint ? pos.index : pos.index + 1
		}

		if (mouseY < pos.top) {
			end = mid - 1
		} else {
			start = mid + 1
		}
	}

	return start < positions.length ? start : positions.length
}

const updateDropIndexFromPosition = () => {
	if (!containerRef.value) {
		dropIndex.value = 0
		return
	}

	const containerRect = containerRef.value.getBoundingClientRect()
	const mouseY = mousePosition.value.y - containerRect.top

	if (mouseY < 20) {
		dropIndex.value = 0
		return
	}

	if (mouseY > containerRect.height - 20) {
		dropIndex.value = children.value.length
		return
	}

	if (!blockPositions.value.length) {
		updateBlockPositions()
		if (!blockPositions.value.length) {
			dropIndex.value = 0
			return
		}
	}

	dropIndex.value = findBestPositionWithBinarySearch(mouseY, blockPositions.value)
}

const updateDropIndexThrottled = throttle(
	() => {
		updateDropIndexFromPosition()
	},
	10,
	{ leading: true, trailing: true }
)

const resetDropState = () => {
	isOver.value = false
	dropIndex.value = -1
	dragSourceIndex.value = -1
	dragSourceCell.value = ''
	dragItemType.value = ''
	blockPositions.value = []
}

const [, drop] = useDrop<DropBaseBlock>(() => ({
	accept: ['ADD_BASE_BLOCK', 'SORT_BASE_BLOCK'],
	hover: throttle((item, monitor) => {
		dragItemType.value = item.type

		// Measure the blocks once per drag
		if (!isOver.value) {
			updateBlockPositions()
		}

		if (!monitor.isOver()) {
			resetDropState()
			return
		}

		isOver.value = true

		if (item.type === 'SORT_BASE_BLOCK') {
			dragSourceIndex.value = item.sourceIndex !== undefined ? item.sourceIndex : -1
			dragSourceCell.value = item.sourceCellKey || ''
		}

		const clientOffset = monitor.getClientOffset()
		if (clientOffset) {
			mousePosition.value = {
				x: clientOffset.x,
				y: clientOffset.y,
			}

			updateDropIndexThrottled()
		}
	}, 16),
	drop(item) {
		if (item.type === 'ADD_BASE_BLOCK') {
			if (hasChildren.value && dropIndex.value !== -1) {
				insertBlockToCell(dropIndex.value, blockKey, item.blockData)
			} else {
				insertBlockToCell(0, blockKey, item.blockData)
			}
		}

		if (item.type === 'SORT_BASE_BLOCK') {
			if (dropIndex.value !== -1) {
				if (item.sourceCellKey === blockKey) {
					const adjustedDropIndex =
						item.sourceIndex < dropIndex.value ? dropIndex.value - 1 : dropIndex.value

					if (item.sourceIndex !== adjustedDropIndex) {
						moveBlockInCell(blockKey, item.sourceIndex, dropIndex.value)
					}
				} else if (item.sourceCellKey) {
					moveBlockBetweenCells(
						item.sourceCellKey,
						blockKey,
						item.sourceIndex,
						dropIndex.value,
						item.blockData.key
					)
				}
			}
		}

		resetDropState()
	},
	collect: monitor => {
		if (!monitor.isOver()) {
			resetDropState()
		}
		return {}
	},
}))

const resolveBlockComponent = (type: BlockType) => {
	const componentMap: Record<string, Component> = {
		button: BlockButton,
		link: BlockLink,
		divider: BlockDivider,
		header: BlockHeader,
		text: BlockText,
		image: BlockImage,
		menu: BlockMenu,
		copyright: BlockCopyright,
	}

	return componentMap[type] || null
}

const handleScroll = debounce(
	() => {
		if (isOver.value) {
			updateBlockPositions()
		}
	},
	100,
	{ leading: true, maxWait: 200 }
)

const handleResize = debounce(
	() => {
		if (isOver.value) {
			updateBlockPositions()
		}
	},
	100,
	{ leading: true, maxWait: 200 }
)

onMounted(() => {
	window.addEventListener('scroll', handleScroll, { passive: true })
	window.addEventListener('resize', handleResize, { passive: true })
})

onUnmounted(() => {
	window.removeEventListener('scroll', handleScroll)
	window.removeEventListener('resize', handleResize)

	updateDropIndexThrottled.cancel()
	handleScroll.cancel()
	handleResize.cancel()
})
</script>

<style lang="scss" scoped>
// Drawn on the mail, which is white in both themes
.cell-container {
	&.drop-active {
		outline: 1px dashed #2f49d1;
		outline-offset: -1px;
	}

	.cell-content {
		display: flex;
		flex-direction: column;
	}

	.block-item {
		position: relative;
		transition: transform 0.2s;

		&:hover {
			z-index: 1;
		}
	}

	.block-placeholder {
		display: flex;
		align-items: center;
		justify-content: center;
		height: 0;
		overflow: hidden;
		border: 1px dashed transparent;
		border-radius: 4px;
		color: #2f49d1;
		font-size: 13px;
		transition: height 0.2s;

		&.active {
			height: 44px;
			border-color: #2f49d1;
			background-color: rgb(47 73 209 / 0.06);
		}
	}

	.column-placeholder {
		display: flex;
		align-items: center;
		justify-content: center;
		height: 96px;
		padding: 0 12px;
		border: 1px dashed #c6ccd7;
		background-color: #f8f9fb;
		color: #505a6b;
		font-size: 13px;
		text-align: center;
	}
}
</style>
