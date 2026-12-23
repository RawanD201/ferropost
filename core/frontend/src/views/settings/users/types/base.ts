export type UserRole = 'admin' | 'marketing' | 'mail_server' | 'viewer'

export const userRoles: UserRole[] = ['admin', 'marketing', 'mail_server', 'viewer']

export interface User {
	id: number
	username: string
	/** Empty for a role of an older install */
	role: UserRole | ''
	active: boolean
	/** Unix seconds; 0 for never */
	last_login: number
	two_step: boolean
	/** Its login is changed in the general settings */
	main: boolean
}
