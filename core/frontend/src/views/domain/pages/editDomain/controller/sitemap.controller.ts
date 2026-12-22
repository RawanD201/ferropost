import { instance } from '@/api'
import { instanceOptions } from './companyProfile.controller'
import { getEditDomainStoreData } from '../store'
import { SiteInfo } from '../dto'

/**
 * @description Get Sitemap info
 */
export async function getSitemapInfo(domain: string) {
	const { sitemap, hasGotSitemap } = getEditDomainStoreData()
	if (hasGotSitemap.value) return
	try {
		const res = (await instance.post('/askai/project/get_sitemap', { domain })) as SiteInfo[]
		sitemap.value = (res || []).map(({ title, uri_path }) => ({
			title,
			uri_path,
			savedPath: uri_path,
		}))
		hasGotSitemap.value = true
	} catch (error) {
		console.warn(error)
	}
}

/**
 * @description Save a link. Rejects when the server refuses it.
 */
export async function saveSitemapLink(domain: string, link: SiteInfo) {
	const { title, savedPath } = link
	const uri_path = link.uri_path.trim()
	await instance.post(
		'/askai/project/add_sitemap_node',
		{ domain, title, uri_path },
		instanceOptions
	)
	// Links are stored by path: with a new path the old one is a second link
	if (savedPath && savedPath !== uri_path) {
		await instance.post('/askai/project/remove_sitemap_node', { domain, uri_path: savedPath })
	}
	link.uri_path = uri_path
	link.savedPath = uri_path
}

/**
 * @description Remove a link. Rejects when the server refuses it.
 */
export async function removeSitemapLink(domain: string, uri_path: string) {
	await instance.post('/askai/project/remove_sitemap_node', { domain, uri_path }, instanceOptions)
}
