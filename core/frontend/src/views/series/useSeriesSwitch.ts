import { setSeriesActive } from '@/api/modules/market/series'
import { useModal } from '@/hooks/modal/useModal'
import { confirm } from '@/utils'
import type { Series } from './interface'

import StartSeries from './components/StartSeries.vue'

/** Starting and pausing a series, for the list and its own page */
export const useSeriesSwitch = (refresh: () => unknown) => {
	const { t } = useI18n()

	const [StartModal, startModalApi] = useModal({ component: StartSeries, state: { refresh } })

	const start = (series: Series) => {
		startModalApi.setState({ series })
		startModalApi.open()
	}

	const pause = (series: Series) => {
		confirm({
			title: t('series.pause.title', { name: series.name }),
			content: t('series.pause.text'),
			confirmText: t('market.task.actions.pause'),
			onConfirm: async () => {
				await setSeriesActive({ id: series.id, active: false })
				refresh()
			},
		})
	}

	return { StartModal, start, pause }
}
