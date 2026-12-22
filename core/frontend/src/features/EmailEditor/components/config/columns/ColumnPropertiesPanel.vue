<template>
	<div>
		<div class="flex gap-8px">
			<n-button size="small" @click="addCell">
				{{ $t('template.editor.fields.addColumn') }}
			</n-button>
			<n-button size="small" :disabled="cells.length <= 1" @click="delCell">
				{{ $t('template.editor.fields.deleteColumn') }}
			</n-button>
		</div>
		<n-tabs
			v-if="cells.length > 1"
			ref="tabsRef"
			v-model:value="activeCellIndex"
			class="mt-8px"
			size="small"
			type="line">
			<n-tab
				v-for="(cell, index) in cells"
				:key="cell.key"
				:name="index"
				:tab="$t('template.editor.fields.columnName', { n: index + 1 })">
			</n-tab>
		</n-tabs>
		<div class="pt-16px">
			<style-form v-if="currentCellStyle" v-model:value="currentCellStyle" />
		</div>
	</div>
</template>

<script lang="ts" setup>
import { useConfig } from '../../../hooks/useConfig'
import { useSetData } from '../../../hooks/useSetData'
import { useNormalForm } from '../../style/useNormalForm'

const { t } = useI18n()

const {
	selectedBlockKey,
	columnsMap,
	cellMap,
	cellConfigMap,
	applyNewWidthColumnsInCell,
	delColumnsInCell,
} = useConfig()
const { autoSaveFn } = useSetData()

const tabsRef = useTemplateRef('tabsRef')

const columnsConfig = computed(() => {
	return columnsMap.value[selectedBlockKey.value]
})

const cells = computed(() => {
	return columnsConfig.value.children.map(key => {
		return cellMap.value[key]
	})
})

const activeCellIndex = ref(0)

const addCell = () => {
	const cellWidths: number[] = []
	cells.value.forEach(cell => {
		cellWidths.push(cell.width)
	})

	const targetTotal = 100
	const newValue = Math.floor(targetTotal / (cellWidths.length + 1))
	const currentTotal = cellWidths.reduce((sum, num) => sum + num, 0)
	const totalAfterAddition = currentTotal + newValue
	const adjustment = targetTotal - totalAfterAddition
	const factor = adjustment / currentTotal
	cellWidths.push(newValue)
	// The other columns shrink in proportion
	for (let i = 0; i < cellWidths.length - 1; i++) {
		cellWidths[i] = Math.floor(cellWidths[i] + cellWidths[i] * factor)
	}

	applyNewWidthColumnsInCell(selectedBlockKey.value, cellWidths)

	activeCellIndex.value = cellWidths.length - 1
	nextTick(() => {
		tabsRef.value?.syncBarPosition()
	})
}

const delCell = () => {
	if (cells.value.length <= 1) return

	// Widths by cell, so that the right one is removed
	const cellWidthMap: Record<string, number> = cells.value.reduce((p, v) => {
		const cellWidth = v.width
		return { ...p, [v.key]: cellWidth }
	}, {})

	const delCell = cells.value[activeCellIndex.value]
	delete cellWidthMap[delCell.key]
	let widths = Object.values(cellWidthMap)
	const targetTotal = 100
	const currentTotal = widths.reduce((sum, num) => sum + num, 0)
	const adjustment = targetTotal - currentTotal
	const factor = adjustment / currentTotal
	// The remaining columns grow in proportion
	widths = widths.map(num => Math.floor(num * (1 + factor)))
	const finalTotal = widths.reduce((sum, num) => sum + num, 0)
	const totalAdjustment = targetTotal - finalTotal
	// Rounding goes to the last column
	if (totalAdjustment !== 0) {
		widths[widths.length - 1] += totalAdjustment
	}

	delColumnsInCell(selectedBlockKey.value, delCell.key)
	applyNewWidthColumnsInCell(selectedBlockKey.value, widths)

	if (activeCellIndex.value >= widths.length) {
		activeCellIndex.value = widths.length - 1
	}
	nextTick(() => {
		tabsRef.value?.syncBarPosition()
	})
}

// A layout with fewer columns can leave the open tab without its column
watch(
	() => cells.value.length,
	length => {
		if (activeCellIndex.value >= length) activeCellIndex.value = 0
	}
)

const currentCellKey = computed(() => {
	return cells.value[activeCellIndex.value]?.key || ''
})

const currentCellStyle = computed({
	get() {
		return cellConfigMap.value[currentCellKey.value]?.style
	},
	set(newVal) {
		cellConfigMap.value[currentCellKey.value].style = newVal
	},
})

watch(
	() => [currentCellStyle.value],
	() => {
		autoSaveFn()
	},
	{
		deep: true,
	}
)

const [StyleForm] = useNormalForm([
	{
		attrKey: 'backgroundColor',
		label: t('template.editor.fields.background'),
	},
	{
		attrKey: 'padding',
	},
	{
		attrKey: 'border',
	},
])
</script>
