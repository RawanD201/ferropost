/** A link of the website; `savedPath` is its path on the server, absent for a new row */
export type SiteInfo = { title: string; uri_path: string; savedPath?: string }

export type KnowledgeBase = {
	title: string
	content: string
	kid: string
	update_time: number
}
