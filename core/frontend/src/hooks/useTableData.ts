import { isNumber } from 'lodash-es'
import { isArray, isObject } from '@/utils'
import { useLatestRequest } from './useLatestRequest'

interface TableParams {
	page: number
	page_size: number
}

interface UseTableDataOptions<K> {
	params: K
	fetchFn?: (params: K) => Promise<unknown>
	loading?: boolean
	immediate?: boolean
}

export const useTableData = <T, K extends TableParams>(options: UseTableDataOptions<K>) => {
	const { fetchFn, params, loading = false, immediate = false } = options

	const loadingRef = ref(loading)

	const tableList = ref<T[]>([])

	const tableTotal = ref(0)

	const tableParams = ref<K>(params)

	const startRequest = useLatestRequest()

	// Get table data
	const getTableData = async (resetPage = false): Promise<void> => {
		if (resetPage) {
			tableParams.value.page = 1
		}

		if (fetchFn) {
			const isLatest = startRequest()
			loadingRef.value = true
			try {
				const res = await fetchFn(tableParams.value)
				if (!isLatest()) return
				if (isObject<{ list: T[]; total: number }>(res)) {
					tableList.value = isArray(res.list) ? res.list : []
					tableTotal.value = isNumber(res.total) ? res.total : 0

					// The last row of the last page was deleted
					const { page, page_size } = tableParams.value
					const lastPage = Math.max(1, Math.ceil(tableTotal.value / page_size))
					if (tableList.value.length === 0 && page > lastPage) {
						tableParams.value.page = lastPage
						await getTableData()
					}
				}
			} finally {
				if (isLatest()) loadingRef.value = false
			}
		}
	}

	// If immediate is set, get data immediately
	if (immediate) {
		getTableData()
	}

	return {
		loading: loadingRef,
		tableList,
		tableTotal,
		tableParams,
		getTableData,
	}
}
