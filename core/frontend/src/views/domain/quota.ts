/** Units a storage limit is entered in */
export const quotaUnits = ['MB', 'GB', 'TB'] as const

export type QuotaUnit = (typeof quotaUnits)[number]

const unitSize: Record<QuotaUnit, number> = {
	MB: 1024 ** 2,
	GB: 1024 ** 3,
	TB: 1024 ** 4,
}

export const toBytes = (amount: number, unit: QuotaUnit) => Math.round(amount * unitSize[unit])

/** Bytes as a figure in the largest unit that holds at least one, with two decimals */
export const fromBytes = (bytes: number): { amount: number; unit: QuotaUnit } => {
	const unit = [...quotaUnits].reverse().find(item => bytes >= unitSize[item]) ?? 'MB'
	return { amount: Number((bytes / unitSize[unit]).toFixed(2)), unit }
}
