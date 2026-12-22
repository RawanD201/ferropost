<template>
	<div class="block-panel">
		<div class="title">{{ $t('template.editor.blocks.title') }}</div>
		<div class="hint">{{ $t('template.editor.blocks.hint') }}</div>
		<div class="block-list">
			<block-item
				v-for="item of blocks"
				:key="item.type"
				:type="item.type"
				:data="item"
				:label="$t(`template.editor.blocks.${item.type}`)">
			</block-item>
		</div>
	</div>
</template>

<script lang="ts" setup>
import { MenuBlock } from '../../types/base'
import BlockItem from './block.vue'

// The names are saved in the template; the menu shows translated labels
const blocks: MenuBlock[] = [
	{ type: 'columns', name: 'Columns', key: '0' },
	{ type: 'header', name: 'Header', key: '0' },
	{ type: 'text', name: 'Text', key: '0' },
	{ type: 'image', name: 'Image', key: '0' },
	{ type: 'button', name: 'Button', key: '0' },
	{ type: 'link', name: 'Link', key: '0' },
	{ type: 'divider', name: 'Divider', key: '0' },
	{ type: 'menu', name: 'Menu', key: '0' },
]
</script>

<style lang="scss" scoped>
.block-panel {
	flex: none;
	width: 196px;
	height: 100%;
	padding: 14px 16px;
	border-right: 1px solid var(--color-border-1);
	background-color: var(--color-bg-1);
	overflow: auto;
}

.title {
	font-weight: 600;
}

.hint {
	margin: 2px 0 12px;
	font-size: 12px;
	color: var(--color-text-3);
}

.block-list {
	display: grid;
	grid-template-columns: repeat(2, 1fr);
	gap: 8px;
}
</style>
