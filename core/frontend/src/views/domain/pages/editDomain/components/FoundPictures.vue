<template>
	<p v-if="pictures.length === 0" class="text-desc">
		{{ $t('domain.edit.projectDetails.noPictures') }}
	</p>
	<ul v-else class="pictures">
		<li v-for="picture in pictures" :key="picture.image_id" class="picture">
			<n-image
				:src="picture.image_url"
				:alt="picture.alt_text"
				:img-props="{ referrerpolicy: 'no-referrer' }"
				lazy
				object-fit="contain">
				<template #error>
					<span class="missing">{{ $t('domain.edit.projectDetails.loadingFailed') }}</span>
				</template>
			</n-image>
			<div class="caption">
				<span class="truncate" :title="picture.alt_text || picture.image_url">
					{{ nameOf(picture) }}
				</span>
				<n-button
					quaternary
					size="tiny"
					:aria-label="$t('domain.edit.projectDetails.removePicture', { name: nameOf(picture) })"
					:title="$t('common.actions.delete')"
					@click="handleRemove(picture)">
					<i class="i-lucide-trash-2"></i>
				</n-button>
			</div>
		</li>
	</ul>
</template>

<script lang="ts" setup>
import { confirm } from '@/utils'
import { getPictures, removePicture } from '../controller/pictures.controller'
import { FoundPicture } from '../dto'

const props = defineProps<{
	domain: string
}>()

const { t } = useI18n()

const pictures = ref<FoundPicture[]>([])

const load = async () => {
	pictures.value = await getPictures(props.domain)
}

/** The text of the picture, else the name of its file */
const nameOf = ({ alt_text, image_url }: FoundPicture) =>
	alt_text || image_url.split(/[?#]/)[0].split('/').pop() || image_url

/** Uploaded here: the server deletes the file, too */
const isStored = ({ image_id, image_url }: FoundPicture) => image_url.includes(`/media/${image_id}`)

const handleRemove = (picture: FoundPicture) => {
	confirm({
		title: t('domain.edit.projectDetails.removePictureTitle'),
		content: isStored(picture)
			? t('domain.edit.projectDetails.sureDelPicture', { name: nameOf(picture) })
			: t('domain.edit.projectDetails.sureDel', { name: nameOf(picture) }),
		confirmText: t('common.actions.delete'),
		confirmType: 'error',
		onConfirm: async () => {
			await removePicture(props.domain, picture)
			await load()
		},
	})
}

load()
</script>

<style lang="scss" scoped>
.pictures {
	display: grid;
	grid-template-columns: repeat(auto-fill, minmax(128px, 1fr));
	gap: 12px;
	max-height: 480px;
	margin: 0;
	padding: 0;
	overflow: auto;
	list-style: none;
}

.picture {
	display: flex;
	flex-direction: column;
	min-width: 0;
	background: var(--color-bg-1);
	border: 1px solid var(--color-border-1);
	border-radius: 8px;

	:deep(.n-image) {
		justify-content: center;
		height: 96px;
		padding: 8px;
	}

	:deep(img) {
		max-width: 100%;
		height: 100%;
	}
}

.missing {
	align-self: center;
	font-size: 12px;
	color: var(--color-text-3);
}

.caption {
	display: flex;
	align-items: center;
	justify-content: space-between;
	gap: 4px;
	padding: 4px 4px 4px 8px;
	font-size: 12px;
	color: var(--color-text-2);
	border-top: 1px solid var(--color-border-1);
}
</style>
