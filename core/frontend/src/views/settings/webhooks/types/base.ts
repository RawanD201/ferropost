export interface Webhook {
	id: number
	name: string
	url: string
	/** Signs the requests */
	secret: string
	events: string[]
	active: boolean
	/** Failed tries since the last success */
	failures: number
	last_error: string
	/** Unix seconds; 0 for never */
	last_success: number
	/** Events still to be delivered */
	waiting: number
}

export interface WebhookList {
	list: Webhook[]
	/** The events a webhook can ask for */
	events: string[]
}
