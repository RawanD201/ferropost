import { createDiscreteApi } from 'naive-ui'

const { loadingBar } = createDiscreteApi(['loadingBar'], {
	configProviderProps: {
		themeOverrides: {
			LoadingBar: {
				colorLoading: 'var(--color-brand-1)',
				colorError: 'var(--color-error-1)',
			},
		},
	},
})

export default loadingBar
