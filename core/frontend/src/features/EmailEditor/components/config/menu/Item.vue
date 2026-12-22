<template>
	<li :ref="setDrop" class="link-item" :style="{ opacity }">
		<div :ref="drag" class="handle" :title="$t('template.editor.canvas.move')">
			<i class="i-lucide-grip-vertical"></i>
		</div>
		<n-input
			v-model:value="label"
			size="small"
			:placeholder="$t('template.editor.fields.itemText')">
		</n-input>
		<n-input v-model:value="href" size="small" :placeholder="$t('template.editor.fields.itemLink')">
		</n-input>
		<n-button
			text
			class="delete"
			:aria-label="$t('template.editor.fields.deleteItem')"
			:title="$t('template.editor.fields.deleteItem')"
			@click="onDel">
			<i class="i-lucide-trash-2"></i>
		</n-button>
	</li>
</template>

<script lang="ts" setup>
import type { VNodeRef } from 'vue'
import { useDrag, useDrop } from 'vue3-dnd'
import { MoveLinkFunc, FindLinkFunc } from '../../../types/base'

const { menuId, menuIndex, moveLink, findLink } = defineProps({
	menuId: {
		type: String,
		required: true,
	},
	menuIndex: {
		type: Number,
		required: true,
	},
	moveLink: {
		type: Function as PropType<MoveLinkFunc>,
		required: true,
	},
	findLink: {
		type: Function as PropType<FindLinkFunc>,
		required: true,
	},
})

const emit = defineEmits<{
	del: []
}>()

const label = defineModel<string>('label')

const href = defineModel<string>('href')

const onDel = () => {
	emit('del')
}

const [collect, drag, preview] = useDrag({
	type: 'MenuLink',
	item: () => ({ id: menuId, index: menuIndex }),
	collect: monitor => ({
		isDragging: monitor.isDragging(),
	}),
	end: (item, monitor) => {
		const { id, index } = item
		const didDrop = monitor.didDrop()
		if (!didDrop) {
			moveLink(id, index)
		}
	},
})

const [, drop] = useDrop(() => ({
	accept: 'MenuLink',
	hover({ id: draggedId }: { id: string }) {
		if (draggedId !== menuId) {
			const { index: overIndex } = findLink(menuId)
			moveLink(draggedId, overIndex)
		}
	},
}))

const setDrop: VNodeRef = el => {
	if (el instanceof HTMLElement) {
		preview(drop(el))
	}
}

const opacity = computed(() => (collect.value.isDragging ? 0 : 1))
</script>

<style lang="scss" scoped>
.link-item {
	display: flex;
	align-items: center;
	gap: 6px;
	width: 100%;
	list-style: none;
}

.handle {
	display: flex;
	color: var(--color-text-3);
	cursor: grab;
}

.delete {
	color: var(--color-text-3);
	font-size: 15px;
}
</style>
