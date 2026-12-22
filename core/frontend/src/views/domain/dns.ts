import type { DomainDnsRecords } from './interface'

/** The records a mail domain needs. DKIM counts with either key size. */
export const dnsRecordNames = ['a', 'mx', 'spf', 'dkim', 'dmarc', 'ptr'] as const

export type DnsRecordName = (typeof dnsRecordNames)[number]

export const isRecordValid = (records: DomainDnsRecords, name: DnsRecordName) => {
	if (name === 'dkim') return !!(records.dkim?.valid || records.dkim_short?.valid)
	return !!records[name]?.valid
}

export const countMissingRecords = (records: DomainDnsRecords) =>
	dnsRecordNames.filter(name => !isRecordValid(records, name)).length
