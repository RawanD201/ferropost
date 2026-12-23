/** Values of `task_process` */
export enum TaskProcess {
	Waiting = 0,
	Sending = 1,
	Done = 2,
	Paused = 3,
}

export interface Task {
	id: number
	task_name: string
	addresser: string
	subject: string
	full_name: string
	recipient_count: number
	task_process: number
	pause: number
	template_id: number
	is_record: number
	unsubscribe: number
	threads: number
	/** Most messages per hour; 0 for no limit */
	emails_per_hour: number
	etypes: string
	track_open: number
	track_click: number
	start_time: number
	create_time: number
	update_time: number
	remark: string
	/** 1 when the campaign keeps to the warmup limits */
	warmup: number
	active: number
	groups: Group[]
	progress: number
	sent_count: number
	unsent_count: number
	template_name: string
	success_count: number
	error_count: number
	estimated_time_with_warmup: number
	group_id: number
	group_name: string
	tag_ids: number[]
	tag_logic: string
	tags: Array<{ id: number; name: string }>
	/** Where replies go; empty: to the sender */
	reply_to: string
	/** Mailboxes that send in turn with `addresser` */
	more_senders: string[]
	attachments: TaskFile[]
}

/** A file every mail carries: one the server has (`id`) or a new one */
export interface TaskFile {
	id?: number
	filename: string
	size: number
	/** In base64 */
	content?: string
}

export interface Group {
	id: number
	name: string
	description: string
	count: number
}

export interface TaskParams {
	page: number
	page_size: number
	keyword: string
}

export interface TaskStatus {
	count: number
	domain: string
}

export interface TaskStatusDetails {
	postfix_message_id: string
	status: string
	recipient: string
	mail_provider: string
	delay: number
	delays: string
	dsn: string
	relay: string
	description: string
	log_time: number
}

/** A recipient of a campaign and what became of their message */
export interface TaskRecipient {
	recipient: string
	status: 'waiting' | 'sent' | 'delivered' | 'bounced' | 'failed' | 'skipped'
	/** Unix seconds; 0 when it has not happened */
	sent_time: number
	reason: string
	opens: number
	opened_time: number
	clicks: number
	clicked_time: number
}

export interface SpamScore {
	score: number
	/** From this score on mail is marked as spam */
	spam_from: number
	level: 'good' | 'doubtful' | 'spam'
	findings: { name: string; score: number; description: string; found: string[] }[]
}
