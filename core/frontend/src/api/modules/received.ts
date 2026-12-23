import { instance } from '@/api'
import i18n from '@/i18n'
import type { MailKey, ReceivedParams } from '@/views/received/interface'

const { t } = i18n.global

const names = ({ id, mailbox, folder }: MailKey) => ({ id, mailbox, folder })

export const getReceivedList = (params: ReceivedParams) => {
	return instance.get('/received_mail/list', { params })
}

export const getReceivedMail = (mail: MailKey) => {
	return instance.get('/received_mail/detail', { params: names(mail) })
}

export const downloadAttachment = (mail: MailKey, index: number) => {
	return instance.get('/received_mail/attachment', {
		params: { ...names(mail), index },
		responseType: 'blob',
		fetchOptions: { loading: t('received.downloading') },
	})
}

/** Every mailbox's address */
export const getAllMailboxes = () => {
	return instance.get('/mailbox/all_email')
}
