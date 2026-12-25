/**
 * Every page of the console by its path in the router: the address to open, and something it
 * shows once its data is there. A page that is missing here fails `pages.test.ts`.
 */
export const PAGES: Record<string, { address?: string; shows: string; expected?: RegExp }> = {
	'/overview': { shows: 'Mailbox providers' },
	'/market/task': { shows: 'What we shipped this month' },
	'/market/task/edit': { shows: 'New campaign' },
	'/market/task/analytics/:id': {
		address: '/market/task/analytics/1',
		shows: 'What we shipped this month',
	},
	'/series': { shows: 'Welcome new readers' },
	'/series/edit': { shows: 'No subject yet' },
	'/series/:id(\\d+)': { address: '/series/1', shows: 'Three things to try' },
	'/template': { shows: 'Order receipt' },
	'/template/ai-template/:chatId': {
		address: '/template/ai-template/none',
		shows: 'What should the mail say?',
		expected: /Chat not found/,
	},
	'/send': { shows: 'No API keys yet' },
	'/contacts/group': { shows: 'Trial users' },
	'/contacts/subscribers': { shows: 'reader1@readers.test' },
	'/contacts/suspend': { shows: 'Block failing addresses automatically' },
	'/contacts/tags': { shows: 'Berlin' },
	'/contacts/settings/:id': { address: '/contacts/settings/1', shows: 'Form for your website' },
	'/domain': { shows: 'harbour-coffee.test' },
	'/domain/edit-domain/:domain': {
		address: '/domain/edit-domain/northwind.test',
		shows: 'Mail server name',
	},
	'/mailbox': { shows: '@northwind.test' },
	'/received': { shows: 'Invoice 1042' },
	'/smtp': { shows: 'No relays yet' },
	'/logs/operation': { shows: '127.0.0.1' },
	'/logs/error': { shows: 'INFO' },
	'/settings/common': { shows: 'Two-step sign-in' },
	'/settings/users': { shows: 'Main administrator' },
	// Its containers are listed by Docker, which the trial server must not reach
	'/settings/service': { shows: 'No services found', expected: /Docker is disabled/ },
	'/settings/bcc': { shows: 'No BCC rules yet' },
	'/settings/forward': { shows: 'No forwarding yet' },
	'/settings/ai-model': { shows: 'How to get an API key' },
	'/settings/webhooks': { shows: 'Add webhook' },
	'/settings/send-queue': { shows: 'The queue is empty' },
	'/settings/rspamd': { shows: 'Rspamd' },
}
