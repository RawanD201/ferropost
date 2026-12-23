import type { DomainDnsRecords } from './interface'

/** The records a mail domain needs. DKIM counts with either key size. */
export const dnsRecordNames = ['a', 'mx', 'spf', 'dkim', 'dmarc', 'ptr'] as const

export type DnsRecordName = (typeof dnsRecordNames)[number]

export const isRecordValid = (records: DomainDnsRecords, name: DnsRecordName | (typeof appRecordNames)[number]) => {
	if (name === 'dkim') return !!(records.dkim?.valid || records.dkim_short?.valid)
	return !!records[name]?.valid
}

/** Lead mail apps to their settings; not counted as missing */
export const appRecordNames = ['autoconfig', 'autodiscover'] as const

/** No MX record is asked for when another server receives the domain's mail */
export const neededRecords = (records: DomainDnsRecords, receivesMail: boolean) =>
	dnsRecordNames.filter(name => name !== 'mx' || receivesMail || !!records.mx)

export const countMissingRecords = (records: DomainDnsRecords, receivesMail = true) =>
	neededRecords(records, receivesMail).filter(name => !isRecordValid(records, name)).length
