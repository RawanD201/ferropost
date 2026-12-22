import { instance } from '@/api'
import { instanceOptions } from './companyProfile.controller'
import { getEditDomainStoreData } from '../store'
import { Message, isUrl, isObject } from '@/utils'
import { initAiConfiguration } from '@/api/modules/domain'
import { useGlobalStore } from '@/store'
import i18n from '@/i18n'
import { MailDomain } from '@/views/domain/interface'

/**
 * @description Get domain detail
 */
export async function getDomainDetail(domain: string) {
	const {
		domainTit,
		domainIp,
		hostname,
		quota,
		mailboxes,
		catch_email,
		sendOnly,
		hasGotDomainConfiguration,
		urls,
	} = getEditDomainStoreData()
	if (hasGotDomainConfiguration.value) return
	try {
		const res = await instance.get('/domains/list', {
			// The keyword also finds longer names (example.com in my-example.com)
			params: { keyword: domain, page: 1, page_size: 100 },
		})
		if (isObject<{ list: MailDomain[] }>(res)) {
			const row = res.list?.find(item => item.domain === domain)
			if (!row) {
				Message.error(i18n.global.t('domain.edit.common.notFound', { domain }))
				return
			}
			domainTit.value = row.domain
			domainIp.value = row.multi_ip_domains?.outbound_ip || ''
			hostname.value = row.a_record
			quota.value = row.quota
			mailboxes.value = row.mailboxes
			catch_email.value = row.email
			sendOnly.value = row.receives_mail === 0
			urls.value = row.urls?.[0] ? row.urls : [`https://${domain}`]

			await configurationStatus(domain)
			hasGotDomainConfiguration.value = true
		}
	} catch (error) {
		console.warn(error)
	}
}

/**
 * @description Configuration status
 */
export async function configurationStatus(domain: string) {
	const { brandInfo, createdBrandInfo } = getEditDomainStoreData()
	try {
		const res = (await instance.post('/askai/project/get_project_status', { domain })) as {
			create_status: boolean
			status: boolean
		}
		brandInfo.value = res.status
		createdBrandInfo.value = res.create_status
	} catch (error) {
		console.warn(error)
	}
}

export async function testConnection() {
	const { domainTit, domainIp } = getEditDomainStoreData()
	if (domainIp.value == '') {
		Message.error(i18n.global.t('domain.edit.domainConfiguration.validation.setDedicatedIpFirst'))
		return
	}

	try {
		await instance.post(
			'/multi_ip_domain/test',
			{
				domain: domainTit.value,
				outbound_ip: domainIp.value,
			},
			{
				fetchOptions: {
					loading: i18n.global.t('domain.edit.domainConfiguration.api.testingConnection'),
					successMessage: true,
				},
			}
		)
	} catch (error) {
		console.warn(error)
	}
}

/**
 * @description Update domain
 */
export async function updateDomain() {
	const { domainTit, domainIp, hostname, quota, urls, mailboxes, catch_email, sendOnly } =
		getEditDomainStoreData()
	if (!quota.value || !mailboxes.value) {
		Message.error(i18n.global.t('domain.edit.domainConfiguration.validation.limits'))
		return
	}

	try {
		await instance.post(
			'/domains/update',
			{
				domain: domainTit.value,
				mailboxes: mailboxes.value,
				quota: quota.value,
				email: catch_email.value,
				urls: urls.value,
				outbound_ip: domainIp.value,
				hostname: hostname.value,
				receives_mail: Number(!sendOnly.value),
			},
			instanceOptions
		)
	} catch (error) {
		console.warn(error)
	}
}

/**
 * @description Create brand info
 * @param waitForBrand shows the progress and calls back once the website has been read
 */
export async function createBrandInfo(
	waitForBrand: (domain: string, callback: () => void) => void
) {
	const { domainTit, urls } = getEditDomainStoreData()
	const globalStore = useGlobalStore()
	const domain = domainTit.value
	if (!urls.value[0]) {
		Message.error(i18n.global.t('domain.edit.domainConfiguration.fillDomain'))
	} else if (!isUrl(urls.value[0])) {
		Message.error(i18n.global.t('domain.edit.domainConfiguration.fillValidDomain'))
	} else {
		try {
			await initAiConfiguration({ domain, urls: urls.value })
			globalStore.domainSource = domain
			waitForBrand(domain, async () => {
				await updateHasBrandInfo(domain, 1)
				await configurationStatus(domain)
			})
		} catch (error) {
			console.warn(error)
		}
	}
}

/**
 * @description Update field names hasbrandinfo
 */
export async function updateHasBrandInfo(domain: string, hasbrandinfo: number) {
	try {
		await instance.post('/domains/update', {
			domain,
			hasbrandinfo,
		})
	} catch (error) {
		console.warn(error)
	}
}

/**
 * @description Reset all api status
 */
export function resetAllApiStatus() {
	const {
		hasGotCompanyProfile,
		hasGotDomainConfiguration,
		hasGotFootersettings,
		hasGotProjectDetail,
		hasGotSitemap,
		hasGotStyling,
	} = getEditDomainStoreData()
	hasGotCompanyProfile.value = false
	hasGotDomainConfiguration.value = false
	hasGotFootersettings.value = false
	hasGotProjectDetail.value = false
	hasGotSitemap.value = false
	hasGotStyling.value = false
}

/**
 * @description Switch brand info
 */
export async function switchBrandInfo(value: boolean) {
	const { brandInfo, domainTit } = getEditDomainStoreData()
	try {
		await instance.post(
			'/askai/project/set_project_status',
			{ domain: domainTit.value, status: value },
			instanceOptions
		)
		await instance.post('/domains/update', {
			domain: domainTit.value,
			hasbrandinfo: Number(value),
		})
	} catch (error) {
		brandInfo.value = !value
		console.warn(error)
	}
}
