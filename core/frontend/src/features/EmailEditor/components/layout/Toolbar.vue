<template>
	<div class="block-toolbar">
		<button
			type="button"
			class="tool-btn"
			:aria-label="$t('template.editor.canvas.duplicate')"
			:title="$t('template.editor.canvas.duplicate')"
			@click.stop="duplicate">
			<i class="i-lucide-copy"></i>
		</button>
		<button
			type="button"
			class="tool-btn"
			:aria-label="$t('template.editor.canvas.delete')"
			:title="$t('template.editor.canvas.delete')"
			@click.stop="remove">
			<i class="i-lucide-trash-2"></i>
		</button>
	</div>
</template>

<script lang="ts" setup>
import { useConfig } from '../../hooks/useConfig'
import { BlockBaseType } from '../../types/base'

const { cellKey, data } = defineProps({
	cellKey: {
		type: String,
		required: true,
	},
	data: {
		type: Object as PropType<BlockBaseType>,
		required: true,
	},
})

const { duplicateBlock, duplicateColumn, removeBlock, removeColumn } = useConfig()

const duplicate = () => {
	if (data.type !== 'columns') {
		duplicateBlock(cellKey, data.key)
	} else {
		duplicateColumn(data.key)
	}
}

const remove = () => {
	if (data.type !== 'columns') {
		removeBlock(cellKey, data.key)
	} else {
		removeColumn(data.key)
	}
}
</script>

<style lang="scss" scoped>
.block-toolbar {
	position: absolute;
	right: 0;
	bottom: -30px;
	z-index: 102;
	display: flex;
	border-radius: 0 0 4px 4px;
	background-color: #2f49d1;
	overflow: hidden;
}

.tool-btn {
	display: flex;
	align-items: center;
	justify-content: center;
	width: 32px;
	height: 30px;
	padding: 0;
	border: none;
	background: transparent;
	color: #fff;
	font-size: 15px;
	cursor: pointer;

	&:hover {
		background-color: #2238ac;
	}
}
</style>
