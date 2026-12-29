/** A link of the website; `savedPath` is its path on the server, absent for a new row */
export type SiteInfo = { title: string; uri_path: string; savedPath?: string }

/** A picture AskAI may put into mails */
export type FoundPicture = {
	image_id: string
	image_url: string
	alt_text: string
}

export type KnowledgeBase = {
	title: string
	content: string
	kid: string
	update_time: number
}
