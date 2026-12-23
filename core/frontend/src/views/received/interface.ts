/** Names one message: its place in the mail storage */
export interface MailKey {
	id: string
	mailbox: string
	folder: 'inbox' | 'junk'
}

export interface ReceivedMail extends MailKey {
	/** Unix seconds */
	time: number
	unread: boolean
	size: number
	from: string
	subject: string
}

export interface ReceivedList {
	total: number
	list: ReceivedMail[]
	/** How many of the newest messages a search looked at, when there are more */
	searched: number | null
}

export interface ReceivedParams {
	page: number
	page_size: number
	mailbox: string | null
	folder: string
	keyword: string
}

export interface MailDetail {
	time: number
	from: string
	to: string[]
	cc: string[]
	reply_to: string[]
	subject: string
	html: string
	text: string
	headers: string
	attachments: { index: number; name: string; content_type: string; size: number }[]
}
