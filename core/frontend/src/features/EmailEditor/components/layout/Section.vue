<template>
	<div
		:ref="preview"
		class="block-base"
		:class="[`block-${blockType}`, { 'is-selected': isSelected }, { 'is-dragging': isDragging }]"
		:data-block-id="data.key"
		:style="sectionStyle"
		@click.stop="handleSelect">
		<div class="block-section">
			<block-toolbar v-show="isSelected && !isDragging" :cell-key="cellKey" :data="data" />
			<div
				:ref="data.type === 'columns' ? columnsDrag : drag"
				class="drag-handle"
				:class="{ 'columns-drag-handle': data.type === 'columns' }"
				:title="$t('template.editor.canvas.move')">
				<i class="i-lucide-grip-vertical"></i>
			</div>
		</div>
		<div class="block-content">
			<slot></slot>
		</div>
	</div>
</template>

<script lang="ts" setup>
import { useDrag } from 'vue3-dnd'
import { cloneDeep } from 'lodash-es'
import { useStyle } from '../../hooks/useStyle'
import { useConfig } from '../../hooks/useConfig'
import { BlockBaseType, BlockType } from '../../types/base'

import BlockToolbar from './Toolbar.vue'

const { data, cellKey, blockIndex, blockType } = defineProps({
	data: {
		type: Object as PropType<BlockBaseType>,
		required: true,
	},
	cellKey: {
		type: String,
		default: '',
	},
	blockType: {
		type: String as PropType<BlockType>,
		required: true,
	},
	blockIndex: {
		type: Number,
		default: -1,
	},
})

const emit = defineEmits<{
	select: []
	unSelect: []
}>()

const { selectedBlockKey, columnsConfigMap, blockConfigMap, selectBlock } = useConfig()
const { configToStyle } = useStyle()

const isSelected = computed(() => {
	return selectedBlockKey.value === data.key
})

const handleSelect = () => {
	selectBlock(data.key, data.type)
	emit('select')
}

const sectionStyle = computed(() => {
	const configMap = data.type === 'columns' ? columnsConfigMap : blockConfigMap
	return configToStyle(configMap.value[data.key].containerStyle)
})

const [baseCollect, drag, preview] = useDrag(() => ({
	type: 'SORT_BASE_BLOCK',
	item: () => ({
		type: 'SORT_BASE_BLOCK',
		sourceIndex: blockIndex,
		sourceCellKey: cellKey,
		blockData: cloneDeep(data),
	}),
	collect: monitor => ({
		isDragging: monitor.isDragging(),
	}),
}))

const [columnsCollect, columnsDrag] = useDrag(() => ({
	type: 'SORT_COLUMNS_BLOCK',
	item: () => ({
		type: 'SORT_COLUMNS_BLOCK',
		sourceIndex: blockIndex,
		blockData: cloneDeep(data),
	}),
	collect: monitor => ({
		isDragging: monitor.isDragging(),
	}),
}))

const isDragging = computed(() => {
	return baseCollect.value.isDragging || columnsCollect.value.isDragging
})

watch(
	() => isDragging.value,
	newVal => {
		if (newVal === true) {
			emit('unSelect')
		}
	}
)

watch(
	() => isSelected.value,
	(newVal, oldVal) => {
		if (newVal === false && oldVal === true) {
			emit('unSelect')
		}
	}
)
</script>

<style lang="scss" scoped>
// Drawn on the mail, which is white in both themes
.block-base {
	position: relative;

	.block-section {
		position: absolute;
		inset: 0;
		user-select: none;

		&::after {
			content: '';
			position: absolute;
			inset: 0;
			z-index: 100;
			opacity: 0;
			pointer-events: none;
		}

		&:hover {
			&::after {
				opacity: 1;
				border: 1px solid #a9b5f0;
			}

			.drag-handle {
				opacity: 1;
			}
		}
	}

	&.is-selected {
		> .block-section {
			&::after {
				opacity: 1;
				border: 2px solid #2f49d1;
			}

			.drag-handle {
				opacity: 1;
			}
		}
	}

	&.is-dragging {
		opacity: 0.4;
	}

	.block-content {
		margin: 0 auto;
	}

	.drag-handle {
		position: absolute;
		top: 50%;
		right: -11px;
		z-index: 101;
		display: flex;
		align-items: center;
		justify-content: center;
		width: 22px;
		height: 24px;
		border: 1px solid #c6ccd7;
		border-radius: 4px;
		background-color: #fff;
		color: #505a6b;
		font-size: 14px;
		opacity: 0;
		transform: translateY(-50%);
		cursor: grab;
		transition: opacity 0.15s;

		&.columns-drag-handle {
			right: 4px;
		}

		&:hover {
			color: #2f49d1;
		}
	}
}
</style>
