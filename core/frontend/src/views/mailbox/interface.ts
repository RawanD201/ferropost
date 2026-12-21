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
