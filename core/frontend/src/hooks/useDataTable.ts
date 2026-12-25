import { useDebounceFn } from '@vueuse/core'
import type { DataTableCreateRowKey, DataTableRowKey, DataTableRowData } from 'naive-ui'
import { isArray, isNumber, isObject } from '@/utils'
import { useLatestRequest } from './useLatestRequest'

type TableParams = {
	[key: string]: any
}

interface UseDataTableOptions<T, K> {
	params: K
	loading?: boolean
	immediate?: boolean
	autoRefresh?: boolean
	refreshInterval?: number
	rowKey?: DataTableCreateRowKey<T>
	fetchFn: (params: any) => Promise<unknown>
	useParams?: (params: K) => TableParams
}

export const useDataTable = <T = DataTableRowData, K = TableParams>(
	options: UseDataTableOptions<T, K>
) => {
	const {
		params,
		fetchFn,
		useParams,
		loading = true,
		immediate = true,
		rowKey = (row: any) => row.id,
	} = options

	const loadingRef = ref(loading)

	const tableData = ref<T[]>([])

	const tableTotal = ref(0)

	const tableParams = ref(params)

	const tableKeys = ref<DataTableRowKey[]>([])

	const getParams = () => {
		if (useParams) return useParams(tableParams.value)
		return tableParams.value
	}

	const startRequest = useLatestRequest()

	let left = false
	onUnmounted(() => {
		left = true
	})

	const fetchData = async (resetPage = false): Promise<void> => {
		// The page can be gone when a delayed request is due
		if (left) return
		if (resetPage) {
			tableParams.value.page = 1
		}

		const isLatest = startRequest()
		loadingRef.value = true

		try {
			const params = getParams()
			const response = await fetchFn(params)
			if (!isLatest()) return

			if (isObject<{ list: T[]; total: number }>(response)) {
				tableData.value = isArray(response.list) ? response.list : []
				tableTotal.value = isNumber(response.total) ? response.total : 0

				// The last row of the last page was deleted
				const { page, page_size } = tableParams.value
				const lastPage = Math.max(1, Math.ceil(tableTotal.value / page_size))
				if (tableData.value.length === 0 && page > lastPage) {
					tableParams.value.page = lastPage
					await fetchData()
				}
			}
		} finally {
			if (isLatest()) {
				tableKeys.value = []
				loadingRef.value = false
			}
		}
	}

	// 防抖的数据获取
	const debouncedFetch = useDebounceFn(fetchData, 300)

	// 核心方法
	const fetchTable = (resetPage = false) => debouncedFetch(resetPage)
	const resetTable = () => fetchTable(true)

	const onUpdatePage = (page: number) => {
		tableParams.value.page = page
	}

	const onUpdatePageSize = (pageSize: number) => {
		tableParams.value.page_size = pageSize
	}

	// 生命周期
	onMounted(() => {
		if (immediate) fetchTable()
	})

	return {
		// 数据状态
		tableData,
		tableTotal,
		tableKeys,
		tableParams,

		// 核心方法
		fetchTable,
		resetTable,

		// 配置对象 - 直接用于 naive-ui 表格
		tableProps: computed(() => ({
			rowKey,
			data: tableData.value,
			loading: loadingRef.value,
			checkedRowKeys: tableKeys.value,
			onUpdateCheckedRowKeys: (keys: DataTableRowKey[]) => {
				tableKeys.value = keys
			},
		})),

		batchProps: computed(() => ({
			rowKey,
			data: tableData.value,
			checkedRowKeys: tableKeys.value,
			onUpdateCheckedRowKeys: (keys: DataTableRowKey[]) => {
				tableKeys.value = keys
			},
		})),

		pageProps: computed(() => ({
			page: tableParams.value.page,
			pageSize: tableParams.value.page_size,
			itemCount: tableTotal.value,
			onUpdatePage,
			onUpdatePageSize,
		})),
	}
}
