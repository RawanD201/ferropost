import { instance } from '@/api'

export interface TwoStepStatus {
	enabled: boolean
	/** Recovery codes not used yet */
	recovery_left: number
}

export interface TwoStepSetup {
	secret: string
	/** The secret as an image, a `data:` address */
	qr: string
}

export const getTwoStepStatus = () => {
	return instance.get('/two_step/status')
}

export const setupTwoStep = (params: { password: string }) => {
	return instance.post('/two_step/setup', params)
}

/** Answers with the recovery codes, this once */
export const enableTwoStep = (params: { code: string }) => {
	return instance.post('/two_step/enable', params, { fetchOptions: { successMessage: true } })
}

export const disableTwoStep = (params: { password: string; code: string }) => {
	return instance.post('/two_step/disable', params, { fetchOptions: { successMessage: true } })
}
