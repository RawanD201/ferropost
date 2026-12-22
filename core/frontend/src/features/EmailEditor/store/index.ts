import { defineStore } from 'pinia'
import {
	ColumnMap,
	ColumnConfigMap,
	CellMap,
	CellConfigMap,
	BlockMap,
	PageConfig,
	BlockConfigMap,
} from '../types/base'

export const useEmailEditorStore = defineStore('email-editor-store', () => {
	const version = ref('1.0')

	const pageConfig = ref<PageConfig>({
		meta: {
			version: version.value,
			createdAt: '',
			updatedAt: '',
		},
		style: {
			backgroundColor: '#ffffff',
			width: '500px',
			fontFamily: "Arial, 'Helvetica Neue', Helvetica, 'PingFang SC', 'Microsoft YaHei', sans-serif",
		},
	})

	const columnsSource = ref<string[]>([])

	const columnsMap = ref<ColumnMap>({})

	const columnsConfigMap = ref<ColumnConfigMap>({})

	const cellMap = ref<CellMap>({})

	const cellConfigMap = ref<CellConfigMap>({})

	const blockMap = ref<BlockMap>({})

	const blockConfigMap = ref<BlockConfigMap>({})

	const selectedBlockKey = ref('')

	const selectedBlockType = ref('')

	const saveFn = ref<() => unknown>(async () => false)

	return {
		version,
		pageConfig,
		columnsSource,
		columnsMap,
		columnsConfigMap,
		cellMap,
		cellConfigMap,
		blockMap,
		blockConfigMap,
		selectedBlockKey,
		selectedBlockType,
		saveFn,
	}
})
