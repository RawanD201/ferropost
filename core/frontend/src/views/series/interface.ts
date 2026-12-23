export type OnlyIf =
	| 'everyone'
	| 'opened'
	| 'not_opened'
	| 'clicked'
	| 'not_clicked'
	| 'tagged'
	| 'not_tagged'

export interface Series {
	id: number
	name: string
	/** 0 once its group was deleted */
	group_id: number
	group_name: string
	starts_on: 'joined' | 'tagged'
	tag_id: number
	tag_name: string
	addresser: string
	full_name: string
	reply_to: string
	warmup: boolean
	active: boolean
	/** Why it paused by itself */
	problem: string
	create_time: number
	step_count: number
	running: number
	done: number
	left: number
}

export interface SeriesStep {
	id: number
	wait_minutes: number
	only_if: OnlyIf
	/** The step, counted from 1, whose mail `only_if` is about; 0 for none */
	about_step: number
	about_tag: number
	/** The campaign that sends its mail */
	task_id: number
	template_id: number
	template_name: string
	subject: string
	sent: number
	bounced: number
	opened: number
	clicked: number
	/** People whose next step this is */
	waiting: number
}

export type SeriesDetails = Series & { steps: SeriesStep[] }

export interface SeriesPerson {
	email: string
	state: 'running' | 'done' | 'left'
	/** The step they passed last; 0 before the first */
	after_step: number
	due_at: number
	start_time: number
	end_time: number
}

export interface StepParams {
	id: number
	wait_minutes: number
	only_if: OnlyIf
	about_step: number
	about_tag: number
	template_id: number
	subject: string
}

export interface SeriesParams {
	id: number
	name: string
	group_id: number
	starts_on: string
	tag_id: number
	addresser: string
	full_name: string
	reply_to: string
	warmup: boolean
	steps: StepParams[]
}
