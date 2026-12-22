<template>
	<div class="layout-grid">
		<button
			v-for="layout in layouts"
			:key="layout.type"
			type="button"
			class="layout-option"
			:class="{ active: selectedLayout === layout.type }"
			:aria-label="layout.columns.join(' / ')"
			:aria-pressed="selectedLayout === layout.type"
			@click="selectLayout(layout.type)">
			<span
				v-for="(column, index) in layout.columns"
				:key="index"
				class="column"
				:style="{ width: column + '%' }">
				{{ column }}
			</span>
		</button>
		<!-- Widths set by hand -->
		<div v-if="!isStandardLayout" class="layout-option custom active">
			<span
				v-for="(width, index) in getColumnWidths"
				:key="index"
				class="column"
				:style="{ width: width + '%' }">
				{{ width }}
			</span>
		</div>
	</div>
</template>

<script lang="ts" setup>
import { useConfig } from '../../../hooks/useConfig'
import { useSetData } from '../../../hooks/useSetData'

const { columnsMap, cellMap, selectedBlockKey, generateNewCell } = useConfig()
const { autoSaveFn } = useSetData()

const columnsConfig = computed(() => {
	return columnsMap.value[selectedBlockKey.value]
})

type LayoutType =
	| 'single'
	| 'two-equal'
	| 'three-equal'
	| 'two-left-small'
	| 'two-right-small'
	| 'four-equal'
	| 'four-left-small'
	| 'four-right-small'

interface LayoutConfig {
	type: LayoutType
	columns: number[]
}

const layouts: LayoutConfig[] = [
	{ type: 'single', columns: [100] },
	{ type: 'two-equal', columns: [50, 50] },
	{ type: 'three-equal', columns: [33, 33, 33] },
	{ type: 'four-equal', columns: [25, 25, 25, 25] },
	{ type: 'two-left-small', columns: [33, 67] },
	{ type: 'two-right-small', columns: [67, 33] },
	{ type: 'four-left-small', columns: [17, 33, 17, 33] },
	{ type: 'four-right-small', columns: [33, 17, 33, 17] },
]

const layoutMap = new Map<LayoutType, number[]>(
	layouts.map(layout => [layout.type, layout.columns])
)

const userSelectedLayout = ref<LayoutType | null>(null)

const getColumnWidths = computed(() => {
	const children = columnsConfig.value?.children
	if (!children?.length) return []
	return children.map(cellKey => cellMap.value[cellKey].width || 0)
})

// The preset that matches the current widths
const autoDetectedLayout = computed(() => {
	const widths = getColumnWidths.value
	if (!widths.length) return ''

	for (let i = 0; i < layouts.length; i++) {
		const layout = layouts[i]
		if (layout.columns.length !== widths.length) continue

		let isMatch = true
		for (let j = 0; j < widths.length; j++) {
			if (Math.abs(widths[j] - layout.columns[j]) > 3) {
				isMatch = false
				break
			}
		}

		if (isMatch) return layout.type
	}

	return ''
})

const isStandardLayout = computed((): boolean => {
	return (
		getColumnWidths.value.length > 0 &&
		layouts.some(layout => {
			if (layout.columns.length !== getColumnWidths.value.length) return false

			// 33 / 33 / 34 is still three equal columns
			return layout.columns.every((col, idx) => Math.abs(col - getColumnWidths.value[idx]) <= 1)
		})
	)
})

const selectedLayout = computed(() => {
	return isStandardLayout.value ? autoDetectedLayout.value : ''
})

const getLayoutColumns = (layoutType: LayoutType): number[] => {
	return layoutMap.get(layoutType) || [100]
}

const selectLayout = (layout: LayoutType) => {
	userSelectedLayout.value = layout

	if (!columnsConfig.value) return

	const columns = getLayoutColumns(layout)
	const currentChildren = columnsConfig.value.children || []

	const newCellsCount = Math.max(0, columns.length - currentChildren.length)
	const newCells =
		newCellsCount > 0
			? Array.from({ length: newCellsCount }, () => {
				return generateNewCell()
			})
			: []

	// Keep the existing columns and their content
	const newChildren = columns.map((width, index) => {
		if (index < currentChildren.length) {
			cellMap.value[currentChildren[index]].width = width
			return currentChildren[index]
		}
		const newCell = newCells[index - currentChildren.length]
		newCell.width = width
		return newCell.key
	})

	if (selectedBlockKey.value) {
		columnsMap.value[selectedBlockKey.value].children = newChildren
	}

	autoSaveFn()
}
</script>

<style lang="scss" scoped>
.layout-grid {
	display: grid;
	grid-template-columns: repeat(2, 1fr);
	gap: 8px;
}

.layout-option {
	display: flex;
	height: 34px;
	padding: 0;
	border: 1px solid var(--color-border-1);
	border-radius: 4px;
	background-color: var(--color-bg-3);
	color: var(--color-text-3);
	font: inherit;
	font-size: 12px;
	overflow: hidden;
	cursor: pointer;

	&:hover {
		border-color: var(--color-border-2);
	}

	&.active {
		border-color: var(--color-primary-1);
		background-color: var(--color-primary-2);
		color: var(--color-primary-1);

		.column + .column {
			border-color: var(--color-primary-3);
		}
	}

	&.custom {
		grid-column: 1 / -1;
		cursor: default;
	}
}

.column {
	display: flex;
	align-items: center;
	justify-content: center;
	height: 100%;
	min-width: 0;

	& + .column {
		border-left: 1px solid var(--color-border-1);
	}
}
</style>
