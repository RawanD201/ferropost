export interface MailBoxParams {
	page: number
	page_size: number
	keyword: string
	domain: string | null
}

/** A new mailbox with the password it was created with, shown once */
export interface CreatedMailbox {
	username: string
	password: string
}

export interface MailBox {
	name: string
	username: string
	full_name: string
	is_admin: number
	maildir: string
	mx: string
	quota: number
	local_part: string
	domain: string
	create_time: number
	update_time: number
	active: number
	used_quota: number
	quota_active: number
}

export type CopySecurity = 'tls' | 'starttls'

/** The last copy of old mail from another server into a mailbox */
export interface MailCopy {
	mailbox: string
	host: string
	port: number
	security: CopySecurity
	/** The user name on the other server */
	login: string
	state: 'waiting' | 'running' | 'done' | 'stopped' | 'interrupted' | 'failed'
	/** Why it failed: unreachable, certificate, login, full or other */
	problem: string
	/** What the other server said */
	detail: string
	total: number
	copied: number
	/** Messages too large to copy */
	skipped: number
	/** Size of the messages to copy */
	bytes: number
	start_time: number
	end_time: number
}
