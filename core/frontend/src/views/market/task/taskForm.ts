import type { Task, TaskFile } from './interface'
import { fileParams } from './files'

/** What the campaign form holds */
export interface TaskForm {
	addresser: string | null
	full_name: string
	more_senders: string[]
	reply_to: string
	subject: string
	template_id: number | null
	attachments: TaskFile[]
	group_id: number | null
	tag_ids: number[]
	tag_logic: string
	/** Sent at `start_time`, not at once */
	later: boolean
	/** Unix milliseconds */
	start_time: number | null
	/** 0: the server chooses. Empty while a number is being typed */
	threads: number | null
	/** 0: no limit */
	emails_per_hour: number | null
	remark: string
	unsubscribe: number
	track_open: number
	track_click: number
	warmup: number
	is_record: number
}

export const newTask = (): TaskForm => ({
	addresser: null,
	full_name: '',
	more_senders: [],
	reply_to: '',
	subject: '',
	template_id: null,
	attachments: [],
	group_id: null,
	tag_ids: [],
	tag_logic: 'OR',
	later: false,
	start_time: null,
	threads: 0,
	emails_per_hour: 0,
	remark: '',
	unsubscribe: 1,
	track_open: 1,
	track_click: 1,
	warmup: 0,
	is_record: 1,
})

/** A campaign as the form shows it. A copy, and one that is due, starts without a time */
export const fromTask = (task: Task, copy: boolean): TaskForm => {
	const start = task.start_time * 1000
	const later = !copy && start > Date.now()
	return {
		addresser: task.addresser,
		full_name: task.full_name,
		more_senders: task.more_senders,
		reply_to: task.reply_to,
		subject: task.subject,
		template_id: task.template_id,
		attachments: task.attachments,
		group_id: task.group_id,
		tag_ids: task.tag_ids || [],
		tag_logic: task.tag_logic || 'AND',
		later,
		start_time: later ? start : null,
		threads: task.threads,
		emails_per_hour: task.emails_per_hour,
		remark: task.remark,
		unsubscribe: task.unsubscribe,
		track_open: task.track_open,
		track_click: task.track_click,
		warmup: task.warmup,
		is_record: task.is_record,
	}
}

/** The mail on its own, as a test mail and the spam check need it */
export const mailParams = (form: TaskForm) => ({
	addresser: form.addresser || '',
	subject: form.subject,
	template_id: form.template_id || 0,
	reply_to: form.reply_to.trim(),
	attachments: fileParams(form.attachments),
})

/** What the server gets */
export const taskParams = (form: TaskForm) => {
	const start = (form.later && form.start_time) || Date.now()
	return {
		...mailParams(form),
		full_name: form.full_name,
		// The first sender does not count twice
		more_senders: form.more_senders.filter(name => name !== form.addresser),
		group_id: form.group_id || 0,
		tag_ids: form.tag_ids,
		tag_logic: form.tag_logic,
		start_time: Math.floor(start / 1000),
		threads: form.threads || 0,
		emails_per_hour: form.emails_per_hour || 0,
		remark: form.remark,
		unsubscribe: form.unsubscribe,
		track_open: form.track_open,
		track_click: form.track_click,
		warmup: form.warmup,
		is_record: form.is_record,
	}
}
