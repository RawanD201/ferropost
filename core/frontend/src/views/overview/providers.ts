const names: Record<string, string> = {
	google: 'Gmail',
	google_workspace: 'Google Workspace',
	outlook: 'Outlook',
	microsoft_365: 'Microsoft 365',
	yahoo: 'Yahoo',
	apple: 'iCloud',
	proton: 'Proton',
	zoho: 'Zoho',
	amazon: 'Amazon',
	gmx: 'GMX, Web.de',
	mail_ru: 'Mail.ru',
	yandex: 'Yandex',
	qq: 'QQ',
	netease: 'NetEase (163, 126)',
	naver: 'Naver',
	orange: 'Orange',
	t_online: 'T-Online',
}

/** A mail provider group's name; undefined for `other` and `local` */
export const providerName = (group: string): string | undefined => names[group]
