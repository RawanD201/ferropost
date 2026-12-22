import { storeToRefs } from 'pinia'
import { useEmailEditorStore } from '../store'
import { BaseConfig } from '../types/base'
import { sanitizeContent } from '../utils/sanitize'
import { useVersion } from './useVersion'

// Shared by all blocks and panels, so that a run of changes is saved once
let timer: number | null = null

export const useSetData = () => {
	const store = useEmailEditorStore()
	const {
		version,
		columnsSource,
		columnsMap,
		columnsConfigMap,
		cellMap,
		cellConfigMap,
		blockMap,
		blockConfigMap,
		pageConfig,
		selectedBlockKey,
		selectedBlockType,
		saveFn,
	} = storeToRefs(store)

	const setData = (data: string) => {
		const { parsedData } = useVersion(data)
		if (parsedData) {
			Object.values<BaseConfig>(parsedData.blockConfigMap ?? {}).forEach(({ attr }) => {
				if (attr?.content) attr.content = sanitizeContent(attr.content)
			})
			pageConfig.value = parsedData.pageConfig
			blockMap.value = parsedData.blockMap
			blockConfigMap.value = parsedData.blockConfigMap
			cellMap.value = parsedData.cellMap
			cellConfigMap.value = parsedData.cellConfigMap
			columnsConfigMap.value = parsedData.columnsConfigMap
			columnsMap.value = parsedData.columnsMap
			columnsSource.value = parsedData.columnsSource
		}
	}

	const getData = () => {
		return JSON.stringify({
			version: version.value,
			pageConfig: toRaw(pageConfig.value),
			blockMap: toRaw(blockMap.value),
			blockConfigMap: toRaw(blockConfigMap.value),
			cellMap: toRaw(cellMap.value),
			cellConfigMap: toRaw(cellConfigMap.value),
			columnsConfigMap: toRaw(columnsConfigMap.value),
			columnsMap: toRaw(columnsMap.value),
			columnsSource: toRaw(columnsSource.value),
		})
	}

	const resetData = () => {
		if (timer) clearTimeout(timer)
		timer = null
		blockMap.value = {}
		blockConfigMap.value = {}
		cellMap.value = {}
		cellConfigMap.value = {}
		columnsConfigMap.value = {}
		columnsMap.value = {}
		columnsSource.value = []
		selectedBlockKey.value = ''
		selectedBlockType.value = ''
	}

	const setSaveFn = (fn: () => unknown) => {
		saveFn.value = fn
	}

	const autoSaveFn = () => {
		if (timer) clearTimeout(timer)
		timer = window.setTimeout(() => {
			timer = null
			saveFn.value()
		}, 300)
	}

	/**
	 * @description Save a change that is still waiting, without the delay
	 */
	const flush = () => {
		if (!timer) return
		clearTimeout(timer)
		timer = null
		saveFn.value()
	}

	return {
		saveFn,
		getData,
		setData,
		resetData,
		setSaveFn,
		autoSaveFn,
		flush,
	}
}
