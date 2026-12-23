export interface NavGroup {
	/** Translation key of the heading; the first group has none */
	titleKey: string
	keys: string[]
}

export const navGroups: NavGroup[] = [
	{ titleKey: '', keys: ['overview'] },
	{ titleKey: 'layout.groups.campaigns', keys: ['market', 'series', 'template', 'contacts', 'api'] },
	{ titleKey: 'layout.groups.server', keys: ['domain', 'mailbox', 'received', 'smtp'] },
	{ titleKey: 'layout.groups.system', keys: ['logs', 'settings'] },
]

export const navIcons: Record<string, string> = {
	overview: 'i-lucide-layout-dashboard',
	market: 'i-lucide-send',
	series: 'i-lucide-workflow',
	template: 'i-lucide-layout-template',
	contacts: 'i-lucide-users',
	api: 'i-lucide-braces',
	domain: 'i-lucide-globe',
	mailbox: 'i-lucide-inbox',
	received: 'i-lucide-mail-open',
	smtp: 'i-lucide-route',
	logs: 'i-lucide-scroll-text',
	settings: 'i-lucide-sliders-horizontal',
}

/**
 * Sort menu entries into the groups above. An entry no group names ends up in
 * the last one, so a new page is never missing from the navigation.
 */
export const groupMenus = <T extends { key: string }>(items: T[]) => {
	const known = new Set(navGroups.flatMap(group => group.keys))
	return navGroups
		.map((group, index) => {
			const listed = group.keys.flatMap(key => items.filter(item => item.key === key))
			const rest = index === navGroups.length - 1 ? items.filter(item => !known.has(item.key)) : []
			return { titleKey: group.titleKey, items: [...listed, ...rest] }
		})
		.filter(group => group.items.length > 0)
}
