import { instance } from '@/api'
import { isArray } from '@/utils'
import { instanceOptions } from './companyProfile.controller'
import { FoundPicture } from '../dto'

/** The pictures AskAI found on the brand's website and may put into mails */
export async function getPictures(domain: string) {
	const res = await instance.post('/askai/project/get_images', { domain })
	return isArray<FoundPicture>(res) ? res : []
}

/** Rejects when the server refuses it */
export async function removePicture(domain: string, { image_id }: FoundPicture) {
	await instance.post('/askai/project/remove_image', { domain, image_id }, instanceOptions)
}
