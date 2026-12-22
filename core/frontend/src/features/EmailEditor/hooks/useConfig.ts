import { format } from 'date-fns'
import { cloneDeep } from 'lodash-es'
import { storeToRefs } from 'pinia'
import { getRandom } from '../utils'
import { useEmailEditorStore } from '../store'
import { useSetData } from './useSetData'
import { columnsConfig, cellConfig, baseConfigMap } from '../config/config'
import { BlockBaseType, BlockCellType, BlockColumnsType } from '../types/base'

export const useConfig = () => {
	const store = useEmailEditorStore()
	const {
		version,
		selectedBlockKey,
		selectedBlockType,
		columnsSource,
		columnsMap,
		columnsConfigMap,
		cellMap,
		cellConfigMap,
		blockMap,
		blockConfigMap,
		pageConfig,
	} = storeToRefs(store)

	const { autoSaveFn } = useSetData()

	const columnsMaps = computed(() => {
		return columnsSource.value.map(key => {
			return columnsMap.value[key]
		})
	})

	const selectBlock = (blockKey: string, blockType: string) => {
		selectedBlockKey.value = blockKey
		selectedBlockType.value = blockType
	}

	const getNewColumns = () => {
		const columnKey = getRandom()
		const data: BlockColumnsType = {
			key: columnKey,
			type: 'columns',
			name: 'Columns',
			children: [],
		}
		appendColumnMap(data)
		return data
	}

	const appendColumnMap = (data: BlockColumnsType) => {
		const columnsConfig = getNewColumnsConfig(data.key)
		columnsConfigMap.value[data.key] = columnsConfig
	}

	const getNewColumnsConfig = (key: string) => {
		const now = new Date()
		const data = cloneDeep(columnsConfig)
		data.key = key
		data.meta.version = version.value
		data.meta.createdAt = format(now, 'yyyy-MM-dd HH:mm:ss')
		data.meta.updatedAt = format(now, 'yyyy-MM-dd HH:mm:ss')
		return data
	}

	/**
	 * @param index
	 * @returns key of the new cell
	 */
	const insertColumnSourceAt = (index: number) => {
		const newColumn = getNewColumns()
		columnsMap.value[newColumn.key] = newColumn
		insertCellToColumn(newColumn.key)
		columnsSource.value.splice(index, 0, newColumn.key)

		autoSaveFn()
		return newColumn.children[0]
	}

	const generateNewCell = () => {
		const cellKey = getRandom()
		const data: BlockCellType = {
			key: cellKey,
			width: 100,
			name: 'Cell',
			type: 'cell',
			children: [],
		}
		cellMap.value[cellKey] = data
		cellConfigMap.value[cellKey] = getNewCellConfig(data.key)
		return data
	}

	const getNewCellConfig = (key: string) => {
		const now = new Date()
		const data = cloneDeep(cellConfig)
		data.key = key
		data.meta.version = version.value
		data.meta.createdAt = format(now, 'yyyy-MM-dd HH:mm:ss')
		data.meta.updatedAt = format(now, 'yyyy-MM-dd HH:mm:ss')
		return data
	}

	const insertCellToColumn = (columnKey: string) => {
		const column = columnsMap.value[columnKey]
		if (column) {
			const newCell = generateNewCell()
			column.children.push(newCell.key)
		}
	}

	const moveColumnSource = (fromIndex: number, toIndex: number) => {
		if (
			fromIndex < 0 ||
			fromIndex >= columnsSource.value.length ||
			toIndex < 0 ||
			toIndex > columnsSource.value.length
		) {
			return
		}

		const column = columnsSource.value[fromIndex]

		const newColumns = [...columnsSource.value]

		newColumns.splice(fromIndex, 1)

		// One less when moving down, because the row has already been taken out
		const actualToIndex = fromIndex < toIndex ? toIndex - 1 : toIndex

		newColumns.splice(actualToIndex, 0, column)

		columnsSource.value = newColumns

		autoSaveFn()
	}

	const delColumnsInCell = (columnKey: string, cellKey: string) => {
		const column = columnsMap.value[columnKey]
		if (column) {
			const cellIndex = column.children.findIndex(key => key === cellKey)
			if (cellIndex > -1) {
				column.children.splice(cellIndex, 1)
				delete cellMap.value[cellKey]
			}
		}
	}

	const applyNewWidthColumnsInCell = (columnKey: string, widths: number[]) => {
		const column = columnsMap.value[columnKey]
		if (!column) return

		const columnConfig = columnsMap.value[columnKey]
		if (!columnConfig) return

		const currentCellCount = column.children.length
		const targetCellCount = widths.length

		const countDiff = targetCellCount - currentCellCount

		if (countDiff > 0) {
			for (let i = 0; i < countDiff; i++) {
				const newCell = generateNewCell()
				column.children.push(newCell.key)
			}
		} else if (countDiff < 0) {
			const cellByDel = column.children.slice(targetCellCount)
			cellByDel.forEach(cellKey => {
				delColumnsInCell(columnKey, cellKey)
			})
		}

		widths.forEach((width, index) => {
			if (column.children[index]) {
				cellMap.value[column.children[index]].width = width
			}
		})

		autoSaveFn()
	}

	const appendBlockConfig = (block: BlockBaseType) => {
		const blockConfig = baseConfigMap.get(block.type)
		if (blockConfig) {
			const now = new Date()
			const data = cloneDeep(blockConfig)
			data.key = block.key
			data.name = block.name
			data.meta.version = version.value
			data.meta.createdAt = format(now, 'yyyy-MM-dd HH:mm:ss')
			data.meta.updatedAt = format(now, 'yyyy-MM-dd HH:mm:ss')
			blockConfigMap.value[block.key] = data
		}
	}

	const insertBlockToCell = (index: number, cellKey: string, block: BlockBaseType) => {
		const cell = cellMap.value[cellKey]
		if (cell) {
			const cellKey = getRandom()
			const newBlock = {
				key: cellKey,
				type: block.type,
				name: `${block.name}`,
			}
			appendBlockConfig(newBlock)
			blockMap.value[newBlock.key] = newBlock
			cell.children.splice(index, 0, newBlock.key)

			autoSaveFn()
		}
	}

	const moveBlockInCell = (cellKey: string, fromIndex: number, toIndex: number) => {
		const cell = cellMap.value[cellKey]
		if (!cell || !cell.children) return

		const blockId = cell.children[fromIndex]
		if (!blockId) return

		if (fromIndex === toIndex) return

		cell.children.splice(fromIndex, 1)

		// One less when moving down, because the block has already been taken out
		const targetIndex = fromIndex < toIndex ? toIndex - 1 : toIndex

		cell.children.splice(targetIndex, 0, blockId)

		autoSaveFn()
	}

	const moveBlockBetweenCells = (
		sourceCellKey: string,
		targetCellKey: string,
		fromIndex: number,
		toIndex: number,
		blockKey: string
	) => {
		if (sourceCellKey === targetCellKey) {
			return moveBlockInCell(sourceCellKey, fromIndex, toIndex)
		}

		const sourceCell = cellMap.value[sourceCellKey]
		const targetCell = cellMap.value[targetCellKey]

		if (!sourceCell || !sourceCell.children || !targetCell || !targetCell.children) return

		if (sourceCell.children[fromIndex] !== blockKey) return

		const block = sourceCell.children.splice(fromIndex, 1)

		targetCell.children.splice(toIndex, 0, block[0])

		autoSaveFn()
	}

	const duplicateBlock = (cellKey: string, blockKey: string, isAutoSave: boolean = true) => {
		const newBlock = cloneDeep(blockMap.value[blockKey])
		const newBlockConfig = cloneDeep(blockConfigMap.value[blockKey])
		const cell = cellMap.value[cellKey]
		if (cell) {
			const newBlockKey = getRandom()
			newBlock.key = newBlockKey
			newBlockConfig.key = newBlockKey
			newBlockConfig.meta = {
				version: version.value,
				createdAt: format(new Date(), 'yyyy-MM-dd HH:mm:ss'),
				updatedAt: format(new Date(), 'yyyy-MM-dd HH:mm:ss'),
			}
			const blockIndex = cell.children.findIndex(key => key === blockKey)
			blockMap.value[newBlockKey] = newBlock
			blockConfigMap.value[newBlockKey] = newBlockConfig
			if (blockIndex > -1) {
				cell.children.splice(blockIndex + 1, 0, newBlockKey)
			} else {
				cell.children.push(newBlockKey)
			}
		}

		if (isAutoSave) {
			autoSaveFn()
		}
	}

	// Copy a column with all its blocks
	const duplicateCell = (columnKey: string, cellKey: string) => {
		const newCell = cloneDeep(cellMap.value[cellKey])
		const newCellConfig = cloneDeep(cellConfigMap.value[cellKey])
		const newCellKey = getRandom()

		newCell.key = newCellKey
		newCell.children = []

		newCellConfig.key = newCellKey
		newCellConfig.meta = {
			version: version.value,
			createdAt: format(new Date(), 'yyyy-MM-dd HH:mm:ss'),
			updatedAt: format(new Date(), 'yyyy-MM-dd HH:mm:ss'),
		}

		cellMap.value[newCellKey] = newCell
		cellConfigMap.value[newCellKey] = newCellConfig

		cellMap.value[cellKey].children.forEach(blockKey => {
			duplicateBlock(newCellKey, blockKey, false)
		})

		const columnsConfig = columnsMap.value[columnKey]
		if (columnsConfig) {
			columnsConfig.children.push(newCellKey)
		}
	}

	// Copy a row with all its columns
	const duplicateColumn = (columnKey: string) => {
		const newColumns = cloneDeep(columnsMap.value[columnKey])
		const newColumnsConfig = cloneDeep(columnsConfigMap.value[columnKey])
		const newColumnKey = getRandom()

		newColumns.key = newColumnKey
		newColumns.children = []

		newColumnsConfig.key = newColumnKey
		newColumnsConfig.meta = {
			version: version.value,
			createdAt: format(new Date(), 'yyyy-MM-dd HH:mm:ss'),
			updatedAt: format(new Date(), 'yyyy-MM-dd HH:mm:ss'),
		}
		columnsMap.value[newColumnKey] = newColumns
		columnsConfigMap.value[newColumnKey] = newColumnsConfig

		const columnIndex = columnsSource.value.findIndex(key => key === columnKey)
		columnsSource.value.splice(columnIndex + 1, 0, newColumnKey)
		columnsMap.value[columnKey].children.forEach(cellKey => {
			duplicateCell(newColumnKey, cellKey)
		})

		autoSaveFn()
	}

	const removeBlock = (cellKey: string, blockKey: string, isAutoSave: boolean = true) => {
		const cell = cellMap.value[cellKey]
		if (cell) {
			const blockIndex = cell.children.findIndex(key => key === blockKey)
			if (blockIndex > -1) {
				selectBlock('', '')
				cell.children.splice(blockIndex, 1)
				delete blockMap.value[blockKey]
				delete blockConfigMap.value[blockKey]
			}
		}
		if (isAutoSave) {
			autoSaveFn()
		}
	}

	// Remove a column with all its blocks
	const removeCell = (cellKey: string, columnKey: string) => {
		const cell = cellMap.value[cellKey]
		const columns = columnsMap.value[columnKey]
		if (cell) {
			// A copy, because removing changes the list
			;[...cell.children].forEach(blockKey => {
				removeBlock(cellKey, blockKey, false)
			})
			const cellIndex = columns.children.findIndex(key => key === cellKey)
			if (cellIndex > -1) {
				delete cellMap.value[cellKey]
				delete cellConfigMap.value[cellKey]
				columns.children.splice(cellIndex, 1)
			}
		}
	}

	// Remove a row with all its columns
	const removeColumn = (columnKey: string) => {
		const columnIndex = columnsSource.value.findIndex(key => key === columnKey)
		if (columnIndex > -1) {
			selectBlock('', '')
			;[...columnsMap.value[columnKey].children].forEach(cellKey => {
				removeCell(cellKey, columnKey)
			})
			delete columnsMap.value[columnKey]
			delete columnsConfigMap.value[columnKey]
			columnsSource.value.splice(columnIndex, 1)
		}

		autoSaveFn()
	}

	return {
		columnsSource,
		columnsMap,
		columnsMaps,
		columnsConfigMap,
		cellMap,
		cellConfigMap,
		blockMap,
		blockConfigMap,
		selectedBlockKey,
		selectedBlockType,
		pageConfig,
		selectBlock,
		insertColumnSourceAt,
		moveColumnSource,
		generateNewCell,
		applyNewWidthColumnsInCell,
		delColumnsInCell,
		insertBlockToCell,
		moveBlockInCell,
		moveBlockBetweenCells,
		duplicateBlock,
		duplicateColumn,
		removeBlock,
		removeColumn,
	}
}
