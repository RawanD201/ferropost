import { instance } from '@/api'

export interface CloudflareZone {
	name: string
	/** `pending` until the domain uses Cloudflare's name servers */
	status: string
}

export interface CloudflareAccount {
	connected: boolean
	zones: CloudflareZone[]
	/** Why Cloudflare does not accept the saved token */
	error: string
}

export interface CloudflareStep {
	record: 'a' | 'mx' | 'spf' | 'dkim' | 'dmarc' | 'autoconfig' | 'autodiscover'
	/** `manual`: left to a person, for `reason` */
	action: 'add' | 'change' | 'manual'
	type: string
	name: string
	value: string
	/** What Cloudflare has now */
	current: string[]
	reason?: 'other_zone' | 'alias' | 'several' | 'other_mail'
	/** After applying: why Cloudflare refused it */
	error?: string
}

export interface CloudflarePlan {
	connected: boolean
	/** `null` when the account does not hold the domain */
	zone: CloudflareZone | null
	steps: CloudflareStep[]
}

export const getCloudflare = () => {
	return instance.get('/settings/cloudflare')
}

export const connectCloudflare = (params: { token: string }) => {
	return instance.post('/settings/cloudflare/connect', params, {
		fetchOptions: { successMessage: true },
	})
}

export const disconnectCloudflare = () => {
	return instance.post('/settings/cloudflare/disconnect', {}, {
		fetchOptions: { successMessage: true },
	})
}

export const getCloudflarePlan = (params: { domain: string }) => {
	return instance.get('/domains/cloudflare', { params })
}

/** Answers with the steps taken */
export const applyCloudflarePlan = (params: { domain: string }) => {
	return instance.post('/domains/cloudflare/apply', params)
}
