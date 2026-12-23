import { i18n } from '@/i18n'
import { instance } from '@/api'
import type { SpamScore, TaskParams } from '@/views/market/task/interface'

const { t } = i18n.global

/**
 * 获取任务列表
 */
export function getTaskList(params: TaskParams) {
	return instance.get('/batch_mail/task/list', { params })
}

/**
 * 获取任务统计
 */
export function getTaskOverview(params: { task_id: number; start_time: number; end_time: number }) {
	return instance.get('/batch_mail/task/stat_chart', { params })
}

/**
 * 获取任务详情
 */
export function getTaskDetails(params: { id: number }) {
	return instance.get('/batch_mail/task/find', { params })
}

interface TaskAddParams {
	track_open: number
	track_click: number
	addresser: string
	full_name: string
	subject: string
	group_id: number
	template_id: number
	is_record: number
	/** Left out: unchanged */
	warmup: number
	unsubscribe: number
	threads: number
	/** Most messages per hour; 0 for no limit */
	emails_per_hour: number
	start_time: number
	remark: string
	tag_ids: number[]
	tag_logic: string
	reply_to: string
	more_senders: string[]
	attachments: FileParams[]
}

/** The `id` of a file the server has, or a new file in base64 */
interface FileParams {
	id?: number
	filename?: string
	content?: string
}

/**
 * 获取任务列表
 */
export function addTask(params: TaskAddParams) {
	return instance.post('/batch_mail/task/create', params, {
		fetchOptions: {
			loading: t('market.task.loading.creating'),
			successMessage: true,
		},
	})
}

/**
 * 更新任务
 */
export function updateTask(params: TaskAddParams & { task_id: number }) {
	return instance.post('/batch_mail/task/update', params, {
		fetchOptions: {
			loading: t('market.task.loading.updating'),
			successMessage: true,
		},
	})
}

/**
 * 删除任务
 */
export function deleteTask(params: { id: number }) {
	return instance.post('/batch_mail/task/delete', params, {
		fetchOptions: {
			loading: t('market.task.loading.deleting'),
			successMessage: true,
		},
	})
}

/**
 * 暂停任务
 */
export function pauseTask(params: { task_id: number }) {
	return instance.post('/batch_mail/task/pause', params, {
		fetchOptions: {
			loading: t('market.task.loading.pausing'),
			successMessage: true,
		},
	})
}

/**
 * 恢复任务
 */
export function resumeTask(params: { task_id: number }) {
	return instance.post('/batch_mail/task/resume', params, {
		fetchOptions: {
			loading: t('market.task.loading.resuming'),
			successMessage: true,
		},
	})
}

/**
 * 恢复任务
 */
export function sendTestEmail(params: {
	addresser: string
	subject: string
	recipient: string
	template_id: number
	reply_to: string
	attachments: FileParams[]
}) {
	return instance.post('/batch_mail/task/send_test', params, {
		fetchOptions: {
			loading: t('market.task.loading.sendingTest'),
			successMessage: true,
		},
	})
}

/** The spam filter's opinion of a mail that is not sent */
export function checkSpamScore(params: {
	addresser: string
	subject: string
	template_id: number
	reply_to: string
	attachments: FileParams[]
}): Promise<SpamScore> {
	return instance.post('/batch_mail/task/spam_check', params, {
		fetchOptions: {
			loading: t('market.task.loading.spamCheck'),
		},
	})
}

export function getMailProvider(params: { task_id: number; status: number }) {
	return instance.get('/batch_mail/tracking/mail_provider', { params })
}

interface RecipientsParams {
	task_id: number
	/** One of the `market.task.recipients.filters` */
	result: string
	keyword: string
}

/** Who a campaign went to, and who received, opened and clicked it */
export function getTaskRecipients(params: RecipientsParams & { page: number; page_size: number }) {
	return instance.get('/batch_mail/tracking/recipients', { params })
}

/** The same list as a CSV file */
export function exportTaskRecipients(params: RecipientsParams) {
	return instance.get('/batch_mail/tracking/export_recipients', {
		params,
		responseType: 'blob',
		fetchOptions: {
			loading: t('market.task.recipients.exporting'),
		},
	})
}

export function getMailProviderLogs(params: {
	page: number
	page_size: number
	task_id: number
	domain: string
}) {
	return instance.get('/batch_mail/tracking/logs', { params })
}
