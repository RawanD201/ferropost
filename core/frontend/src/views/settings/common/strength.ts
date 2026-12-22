export type PasswordLevel = 'weak' | 'medium' | 'strong'

const kinds = [/[a-z]/, /[A-Z]/, /[0-9]/, /[^a-zA-Z0-9]/]

/** One point for 8 or more characters and one for each kind of character */
export const passwordLevel = (password: string): PasswordLevel => {
	const score = Number(password.length >= 8) + kinds.filter(kind => kind.test(password)).length
	if (score <= 2) return 'weak'
	return score <= 4 ? 'medium' : 'strong'
}
