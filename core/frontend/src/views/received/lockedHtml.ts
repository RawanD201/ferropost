/**
 * Mail HTML with nothing but its own content: no scripts, and no images or
 * styles from outside, which tell the sender that the mail was opened. The
 * policy comes first, so nothing in the mail is read before it.
 */
export const lockedHtml = (html: string) =>
	[
		`<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'">`,
		'<meta name="referrer" content="no-referrer">',
		'<base target="_blank">',
		html,
	].join('')
