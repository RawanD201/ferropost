import type { CopySecurity, MailCopy } from './interface'

/** Whether a copy of old mail has not ended yet */
export const isRunning = (copy: MailCopy | null) =>
	copy?.state === 'waiting' || copy?.state === 'running'

/** The port IMAP servers use */
export const usualPort = (security: CopySecurity) => (security === 'tls' ? 993 : 143)
