/** Whole days until a certificate ends (seconds since 1970); negative once it has */
export const certDaysLeft = (endtime: number, now = Date.now()) =>
	Math.floor((endtime * 1000 - now) / (24 * 60 * 60 * 1000))
