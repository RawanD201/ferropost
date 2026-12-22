<template>
	<div :ref="drag" class="block-item">
		<i :class="[icons[type], 'icon']"></i>
		<div>{{ label }}</div>
	</div>
</template>

<script lang="ts" setup>
import { useDrag } from 'vue3-dnd'
import { cloneDeep } from 'lodash-es'
import { BlockType, MenuBlock } from '../../types/base'

const { type, data } = defineProps({
	type: {
		type: String as PropType<BlockType>,
		required: true,
	},
	data: {
		type: Object as PropType<MenuBlock>,
		required: true,
	},
	label: {
		type: String,
		required: true,
	},
})

const dragType = type === 'columns' ? 'ADD_COLUMNS_BLOCK' : 'ADD_BASE_BLOCK'

const [, drag] = useDrag(() => ({
	type: dragType,
	item: {
		type: dragType,
		blockData: cloneDeep(data),
	},
}))

const icons: Partial<Record<BlockType, string>> = {
	columns: 'i-lucide-columns-2',
	button: 'i-lucide-rectangle-horizontal',
	link: 'i-lucide-link',
	divider: 'i-lucide-minus',
	header: 'i-lucide-heading',
	text: 'i-lucide-type',
	image: 'i-lucide-image',
	menu: 'i-lucide-menu',
}
</script>

<style lang="scss" scoped>
.block-item {
	display: flex;
	flex-direction: column;
	align-items: center;
	justify-content: center;
	gap: 6px;
	height: 68px;
	border: 1px solid var(--color-border-1);
	border-radius: 6px;
	background-color: var(--color-bg-1);
	color: var(--color-text-1);
	font-size: 12px;
	cursor: grab;

	.icon {
		font-size: 20px;
		color: var(--color-text-2);
	}

	&:hover {
		border-color: var(--color-primary-1);

		.icon {
			color: var(--color-primary-1);
		}
	}
}
</style>
