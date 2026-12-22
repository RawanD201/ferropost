export type Provider = {
	supplierTitle: string
	supplierName: string
	baseUrl: string
	baseUrlExample: string
	isUseUrlExample: boolean
	apiKey: string
	home: string
	help: string
	status: boolean
	icon: string
	sort: number
}

export type Model = {
	modelId: string
	supplierName: string
	capability: string[]
	title: string
	status: boolean
	max_tokens: number
}

export type ProviderForm = Pick<Provider, 'supplierTitle' | 'supplierName' | 'baseUrl' | 'apiKey'>

export type ModelForm = Pick<Model, 'title' | 'modelId' | 'max_tokens' | 'capability'>
